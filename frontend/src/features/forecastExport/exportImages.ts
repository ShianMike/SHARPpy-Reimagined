import type { QueryClient } from "@tanstack/react-query";
import type { BackendClient } from "../../lib/backend/client";
import { forecastLabel } from "../sounding/soundingTime";
import { exportForecast, forecastExportFilename, type ExportProgress, type ForecastExportOptions } from "./exportForecast";

const MAX_PNG_BATCH_BYTES = 128 * 1024 ** 2;

export interface ExportedImage { blob: Blob; filename: string; label: string }

/** One PNG per selected hour. Each hour runs through the single-image export engine unchanged. */
export async function exportImages(options: ForecastExportOptions, client: BackendClient, queryClient: QueryClient, signal: AbortSignal, preview: HTMLCanvasElement, progress: (value: ExportProgress) => void): Promise<ExportedImage[]> {
  const loads = options.panels?.length ?? 1;
  const images: ExportedImage[] = [];
  let bytes = 0;
  for (const [index, hour] of options.hours.entries()) {
    signal.throwIfAborted();
    const single = { ...options, hours: [hour] };
    const blob = await exportForecast(single, client, queryClient, signal, preview, (value) => {
      progress({ phase: value.phase, done: index * (loads + 1) + (value.phase === "loading" ? value.done : loads + value.done), total: options.hours.length * (loads + 1), hour: value.hour });
    });
    bytes += blob.size;
    if (bytes > MAX_PNG_BATCH_BYTES) {
      throw new Error("The PNGs exceed 128 MiB. Choose fewer hours or a smaller size.");
    }
    images.push({ blob, filename: forecastExportFilename(single), label: forecastLabel(hour) });
  }
  return images;
}
