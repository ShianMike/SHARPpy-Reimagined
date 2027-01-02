import type { SoundingMapSnapshot } from "../../../map/runtime/soundingLocator";
import type { SoundingView } from "../../../types/soundingView";
import { W, sheetHeight, side, bodyFace } from "./drawing";

const left = side + 504, top = 111, width = 428, height = 208;
export function mapBounds(winter: boolean) {
  const h = sheetHeight(winter);
  return { left: left / W, top: top / h, right: (left + width) / W, bottom: (top + height) / h };
}

// OpenFreeMap's tile host credit is optional. Keep both data owners and
// preserve other basemaps (including any extra providers) verbatim.
const openTiles = /^OpenFreeMap\s+(?:·\s*)?(?:©\s*)?OpenMapTiles\s+(?:·\s*|Data from\s+)?(?:©\s*)?OpenStreetMap(?: contributors)?$/i;

/** Use the actual panel capture, including its palette. The header already identifies a matching forecast. */
export function labelMap(ctx: CanvasRenderingContext2D, snapshot: SoundingMapSnapshot, beta: NonNullable<SoundingView["beta"]>, ink: string) {
  const theme = getComputedStyle(document.documentElement);
  const { frame, product, model, basemapAttribution } = snapshot;
  const different = frame && !beta.matchedForecast;
  const title = [different && model, product?.shortLabel || product?.label || "Basemap",
    different && frame.validTime.slice(0, 10) + " " + frame.validTime.slice(11, 13) + "Z"].filter(Boolean).join(" · ");
  ctx.save();
  ctx.scale(ctx.canvas.width / W, ctx.canvas.width / W);
  ctx.textAlign = "left"; ctx.textBaseline = "middle";
  const caption = (size: number, weight: number) => `${String(weight)} ${String(size)}px ${bodyFace}`;
  ctx.fillStyle = ink; ctx.font = caption(17, 700);
  ctx.fillText(title, left, 340, 260);
  const base = openTiles.test(basemapAttribution) ? "© OpenMapTiles · © OpenStreetMap" : basemapAttribution;
  const attribution = [frame?.attribution, base].filter(Boolean).join(" · ");
  if (attribution) {
    const y = snapshot.point.y > 0.85 ? top : top + height - 22;
    ctx.fillStyle = theme.getPropertyValue("--plot-dark-paper").trim() + "dd";
    ctx.fillRect(left, y, width, 22);
    ctx.fillStyle = theme.getPropertyValue("--plot-dark-ink").trim();
    ctx.font = caption(13, 550);
    ctx.fillText(attribution, left + 7, y + 11, width - 14);
  }
  ctx.restore();
}
