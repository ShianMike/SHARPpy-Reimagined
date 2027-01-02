import type { ImageMode } from "../../../types/soundings";
import type { SoundingView } from "../../../types/soundingView";
import type { SoundingPlot } from "../../../types/soundingPlot";
import { hasOmega } from "./layers";
import { W, sheetHeight, skewGeometry } from "./drawing";
import { inspectionFor } from "./inspection";
import { mapBounds } from "./locator";
import { drawSheet, type SheetOptions } from "./sheet";

export { hasOmega };
export { windGeometry } from "./winds";
export { profileAxes } from "./profileAxes";

type RenderOptions = SheetOptions & { quality: ImageMode; reserveOmega?: boolean };

// The shared lossless encoder accepts 16 Mi pixels. Draw the taller Severe
// animation at 4864 × 3420 directly, without resampling a finished chart.
export function renderScale(quality: ImageMode, winter: boolean, animated: boolean) {
  if (quality === "hd") return 2;
  return animated && !winter ? 4864 / W : 2.5;
}

export async function renderBeta(data: SoundingPlot, options: RenderOptions, signal?: AbortSignal): Promise<SoundingView> {
  const { view, quality, summary } = options;
  await Promise.all(["600 1rem 'Barlow Condensed'", "500 1rem Barlow", "700 1rem Barlow", "500 1rem 'IBM Plex Mono'"]
    .map(font => document.fonts.load(font)));
  signal?.throwIfAborted();
  const canvas = document.createElement("canvas");
  const winter = view.mode === "winter";
  const scale = renderScale(quality, winter, view.animationRange !== undefined);
  canvas.width = W * scale;
  canvas.height = sheetHeight(winter) * scale;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("The Beta sounding could not be drawn.");
  try {
    ctx.scale(scale, scale);
    const skew = skewGeometry(options.reserveOmega ?? hasOmega(data));
    const geo = drawSheet(ctx, data, options, skew);
    const image = await new Promise<Blob>((resolve, reject) => {
      canvas.toBlob(blob => {
        if (blob) resolve(blob);
        else reject(new Error("The Beta sounding could not be saved."));
      }, "image/png");
    });
    signal?.throwIfAborted();
    return {
      image, width: canvas.width, height: canvas.height, edits: view.edits,
      ...inspectionFor(data, geo, summary.kind === "model", skew, winter),
      ...((summary.latitude != null && summary.longitude != null) || (summary.kind === "file" && data.station)
        ? { locatorBounds: { ...mapBounds(winter), ...(summary.kind === "file" && data.station ? { position: data.station } : {}) } } : {}),
      options: [], selection: { chart: "", panel: "" },
    };
  } finally {
    canvas.width = canvas.height = 0;
  }
}
