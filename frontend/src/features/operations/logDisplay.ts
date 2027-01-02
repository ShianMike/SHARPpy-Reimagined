import type { LogEntry } from "../../stores/logStore";
import { MODEL_LABELS } from "../sounding/modelDisplay";
import { forecastLabel, formatUtc } from "../sounding/soundingTime";

export function sourceLabel(source: string): string {
  return source.replace(/^get_/, "").replaceAll("_", " ")
    .replace(/\b(spc|wpc|wrf|csv)\b/g, (word) => word.toUpperCase()).replace(/\bwebp\b/g, "WebP");
}

export function eventSummary(entry: LogEntry): string {
  if (!entry.request) return entry.message;
  return entry.request.parameters.map(({ key, value }) => {
    switch (key) {
      case "product": return value.replaceAll(/[-_]/g, " ");
      case "model": return MODEL_LABELS[value] ?? value.toUpperCase();
      case "runTime": return `Run ${formatUtc(value, { includeYear: false })}`;
      case "validTime": return `Valid ${formatUtc(value, { includeYear: false })}`;
      case "forecastHour": return forecastLabel(Number(value));
    }
  }).join(" · ") || "Request completed";
}
