import { WebMercatorViewport, type FilterContext } from "@deck.gl/core";
import { PolygonLayer } from "@deck.gl/layers";
import type { Bounds } from "../../types/soundings";
import type { WeatherAlert } from "../../types/weatherAlerts";
import { parseColour } from "../canvasTokens";
import type { LayerBuildContext, LayerState } from "./registry";

type Boundary = WeatherAlert["polygons"][number];
export interface AlertShape {
  // Picking resolves the latest bulletin by ID. Only geometry and colour belong in GPU buffers.
  alert: Pick<WeatherAlert, "id" | "colour">;
  polygon: (readonly [number, number])[][];
  colour: [number, number, number, number];
  bounds: Bounds;
}

interface Region { bounds: Bounds; data: AlertShape[] }
const shapes = new WeakMap<Boundary, AlertShape>();
const regions = new WeakMap<readonly WeatherAlert[], Record<WeatherAlert["kind"], Region[]>>();
const previous = new WeakMap<AlertShape, AlertShape[]>();

function shapeFor(alert: WeatherAlert, boundary: Boundary): AlertShape {
  const cached = shapes.get(boundary);
  if (cached?.alert.id === alert.id && cached.alert.colour === alert.colour) return cached;
  const bounds = { west: 180, east: -180, south: 90, north: -90 };
  for (const ring of boundary) {
    for (const [lon, lat] of ring) {
      bounds.west = Math.min(bounds.west, lon);
      bounds.east = Math.max(bounds.east, lon);
      bounds.south = Math.min(bounds.south, lat);
      bounds.north = Math.max(bounds.north, lat);
    }
  }
  const [r, g, b] = parseColour(alert.colour, "NWS alert colour");
  const shape: AlertShape = { alert: { id: alert.id, colour: alert.colour }, bounds,
    polygon: boundary.map((ring) => [...ring]), colour: [r, g, b, 255] };
  shapes.set(boundary, shape);
  return shape;
}

function overlaps(a: Bounds, b: Bounds, gap: number): boolean {
  return a.west <= b.east + gap && a.east >= b.west - gap && a.south <= b.north + gap && a.north >= b.south - gap;
}

// Merge nearby extents to keep draw calls low. Assign polygons in provider order
// after merging so overlapping warnings retain their original paint and pick order.
function groupRegions(items: AlertShape[]): Region[] {
  const boxes: Bounds[] = [];
  for (const { bounds } of items) {
    if (boxes.some((b) => b.west <= bounds.west && b.east >= bounds.east && b.south <= bounds.south && b.north >= bounds.north)) continue;
    let box = bounds;
    for (let i = 0; i < boxes.length;) {
      const other = boxes[i];
      if (!other || !overlaps(other, box, 3)) { i++; continue; }
      boxes.splice(i, 1);
      box = { west: Math.min(box.west, other.west), east: Math.max(box.east, other.east),
        south: Math.min(box.south, other.south), north: Math.max(box.north, other.north) };
      i = 0;
    }
    boxes.push(box);
  }
  return boxes.sort((a, b) => a.west - b.west).map((bounds) => {
    const data = items.filter((item) => overlaps(item.bounds, bounds, 0));
    const first = data[0];
    if (first) {
      const cached = previous.get(first);
      if (cached?.length === data.length && data.every((shape, index) => shape === cached[index])) return { bounds, data: cached };
      previous.set(first, data);
    }
    return { bounds, data };
  });
}

class AlertLayer extends PolygonLayer<AlertShape, { region: Bounds }> {
  static override layerName = "WeatherAlertLayer";

  override filterSubLayer({ viewport }: FilterContext): boolean {
    if (!(viewport instanceof WebMercatorViewport) || viewport.pitch !== 0) return true;
    const [west, south, east, north] = viewport.getBounds();
    const region = this.props.region;
    const offset = (west + east) / 2 - (region.west + region.east) / 2;
    const wrap = Math.round(offset / 360) * 360;
    // Cover the stroke and pick radius at the viewport edge, including wraparound.
    const margin = 16 * 360 / (512 * viewport.scale);
    return overlaps(region, { west: west - wrap, south, east: east - wrap, north }, margin);
  }
}

export function buildAlertLayers(kind: WeatherAlert["kind"], ctx: Pick<LayerBuildContext, "alerts">, state: LayerState) {
  const alerts = ctx.alerts;
  if (alerts === null) return [];
  let batches = regions.get(alerts);
  if (batches === undefined) {
    const items: Record<WeatherAlert["kind"], AlertShape[]> = { warning: [], watch: [] };
    for (const alert of alerts) {
      for (const boundary of alert.polygons) items[alert.kind].push(shapeFor(alert, boundary));
    }
    batches = { warning: groupRegions(items.warning), watch: groupRegions(items.watch) };
    regions.set(alerts, batches);
  }
  const id = kind === "warning" ? "warnings" : "watches";
  return batches[kind].map(({ bounds, data }, index) => new AlertLayer({
    id: index === 0 ? id : `${id}-${String(index)}`,
    data,
    region: bounds,
    visible: state.visible,
    opacity: state.opacity,
    pickable: true,
    positionFormat: "XY",
    getPolygon: (shape) => shape.polygon,
    getFillColor: ({ colour: [r, g, b] }) => [r, g, b, 35],
    getLineColor: (shape) => shape.colour,
    lineWidthUnits: "pixels",
    getLineWidth: 2,
    lineWidthMinPixels: 2,
  }));
}
