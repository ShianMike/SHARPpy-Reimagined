import { IconLayer } from "@deck.gl/layers";
import type { Map as MapLibreMap } from "maplibre-gl";
import type { WindBarbGrid } from "../../types/map";
import { declutterPoints, type ScreenPoint } from "../labels/declutter";
import { projectMapPoint } from "../labels/surfacePlotLayout";
import { WIND_BARB_ICONS } from "./windBarbIcons";
import type { LayerBuildContext, LayerState } from "./registry";
import { deckColour } from "./StationLayer";

export const WIND_BARBS_LAYER_ID = "model-wind-barbs";
export interface WindBarb {
  position: [number, number];
  direction: number;
  screenDirection?: number;
  speed: number;
}
type WindMap = Pick<MapLibreMap, "getBounds" | "getCanvas" | "project"> & Partial<Pick<MapLibreMap, "unproject">>;

// Project a short step toward the wind source. At the limb, local north
// can be nearly horizontal and a screen-sized staff can extend into space.
function globeDirection(map: WindMap, barb: WindBarb, anchor: ScreenPoint): number | null {
  const [lon, lat] = barb.position;
  const angle = barb.direction * Math.PI / 180;
  const step = 0.001;
  const tip = map.project([lon + step * Math.sin(angle) / Math.cos(lat * Math.PI / 180), lat + step * Math.cos(angle)]);
  const x = tip.x - anchor.x, y = tip.y - anchor.y;
  const length = Math.hypot(x, y);
  if (!(length > 0 && Number.isFinite(length))) return null;
  if (map.unproject) {
    const icon = WIND_BARB_ICONS.iconMapping[String(barb.speed)];
    if (!icon) return null;
    const size = (icon.width - (icon.anchorX ?? 0)) * WIND_BARB_ICONS.getSize / icon.height;
    const end: [number, number] = [anchor.x + x * size / length, anchor.y + y * size / length];
    const back = map.project(map.unproject(end));
    if (!(Math.hypot(back.x - end[0], back.y - end[1]) < 1)) return null;
  }
  return Math.atan2(x, -y) * 180 / Math.PI;
}

/** Visit only visible stride-aligned cells; powers of two keep barbs anchored during panning. */
export function selectWindBarbs(
  grid: WindBarbGrid, map: WindMap, spacing = 64, globeCenter: { lng: number; lat: number } | null = null,
): WindBarb[] {
  const bounds = map.getBounds();
  const { width, height, data } = grid;
  const { west, east, south, north } = grid.bounds;
  if (width <= 0 || height <= 0) return [];
  const dx = (east - west) / width, dy = (north - south) / height;
  if (!(dx > 0 && dy > 0)) return [];
  const viewWest = bounds.getWest();
  const eastEdge = bounds.getEast();
  const viewEast = eastEdge < viewWest ? eastEdge + 360 : eastEdge;
  const spans: [number, number][] = [];
  if (viewEast - viewWest >= 360) spans.push([0, width - 1]);
  else if (Number.isFinite(viewWest) && Number.isFinite(viewEast)) {
    // The visible grid can split at the date line. Visit each native column once.
    for (let wrap = Math.ceil((west - viewEast) / 360); wrap <= Math.floor((east - viewWest) / 360); wrap++) {
      const left = Math.max(0, Math.ceil((viewWest + wrap * 360 - west) / dx - 0.5));
      const right = Math.min(width - 1, Math.floor((viewEast + wrap * 360 - west) / dx - 0.5));
      if (left <= right) spans.push([left, right]);
    }
  }
  const top = Math.max(0, Math.ceil((north - bounds.getNorth()) / dy - 0.5));
  const bottom = Math.min(height - 1, Math.floor((north - bounds.getSouth()) / dy - 0.5));
  if (!spans[0] || top > bottom) return [];
  const [left, right] = spans[0];
  const canvas = map.getCanvas();
  if (!(canvas.clientWidth > 0 && canvas.clientHeight > 0)) return [];
  // Sample inside the visible grid; its western edge can be behind a globe's horizon.
  const lon = globeCenter?.lng ?? west + (left + right + 1) * dx / 2;
  const lat = globeCenter?.lat ?? north - (top + bottom + 1) * dy / 2;
  const nextLat = lat + (lat + dy <= 90 ? dy : -dy);
  const a = map.project([lon, lat]), b = map.project([lon + dx, lat]), c = map.project([lon, Math.max(-90, nextLat)]);
  const dxPxRaw = Math.hypot(b.x - a.x, b.y - a.y), dyPxRaw = Math.hypot(c.x - a.x, c.y - a.y);
  const fallbackPx = Math.max(1, Math.min(canvas.clientWidth / Math.max(1, right - left + 1), canvas.clientHeight / Math.max(1, bottom - top + 1)));
  const dxPx = Number.isFinite(dxPxRaw) && dxPxRaw > 0 ? dxPxRaw : fallbackPx;
  const dyPx = Number.isFinite(dyPxRaw) && dyPxRaw > 0 ? dyPxRaw : fallbackPx;
  const xStep = 2 ** Math.max(0, Math.ceil(Math.log2(spacing / dxPx)));
  const yStep = 2 ** Math.max(0, Math.ceil(Math.log2(spacing / dyPx)));
  const selected: WindBarb[] = [];
  const candidates: { barb: WindBarb; point: ScreenPoint }[] = [];
  for (const [start, end] of spans) {
    for (let row = Math.ceil(top / yStep) * yStep; row <= bottom; row += yStep) {
      for (let col = Math.ceil(start / xStep) * xStep; col <= end; col += xStep) {
        const cell = data[row * width + col];
        if (cell === undefined || cell === 65535) continue;
        const position: [number, number] = [west + (col + 0.5) * dx, north - (row + 0.5) * dy];
        const point = projectMapPoint(map, ...position, globeCenter !== null);
        if (!point || point.x < 0 || point.y < 0 || point.x >= canvas.clientWidth || point.y >= canvas.clientHeight) continue;
        const barb = { position, direction: cell & 511, speed: (cell >> 9) * 5 };
        if (!globeCenter) selected.push(barb);
        else candidates.push({ barb, point });
      }
    }
  }
  if (globeCenter) {
    const viewport = { width: canvas.clientWidth, height: canvas.clientHeight };
    for (const { barb, point } of declutterPoints(candidates, (item) => item.point, viewport, spacing * 0.75)) {
      const screenDirection = globeDirection(map, barb, point);
      if (screenDirection !== null) selected.push({ ...barb, screenDirection });
    }
  }
  return selected;
}

export function buildWindBarbLayers(ctx: LayerBuildContext, state: LayerState): IconLayer<WindBarb>[] {
  const barbs = ctx.windBarbs ?? [];
  if (barbs.length === 0) return [];
  return [true, false].map((halo) => new IconLayer<WindBarb>({
    ...WIND_BARB_ICONS,
    id: `${WIND_BARBS_LAYER_ID}${halo ? "-halo" : ""}`,
    data: barbs,
    getPosition: (barb) => barb.position,
    getIcon: (barb) => `${String(barb.speed)}${halo ? "-halo" : ""}`,
    getAngle: (barb) => 90 - (barb.screenDirection ?? barb.direction),
    getColor: deckColour(halo ? ctx.tokens.colours.labelHalo : ctx.tokens.colours.labelText),
    pickable: false,
    visible: state.visible,
    opacity: state.opacity,
  }));
}
