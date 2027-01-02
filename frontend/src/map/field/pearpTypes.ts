import type { Palette } from "../../types/map";

// The raster retains Météo-France's type codes. Each color band starts
// half a unit early to tolerate SHRF quantization around the integer.
const types = new Map<number, string>([
  [0, "No precipitation"], [1, "Rain"], [3, "Freezing rain"], [5, "Dry snow"],
  [6, "Damp snow"], [7, "Rain and snow"], [8, "Ice pellets"], [9, "Graupel"],
  [10, "Hail"], [11, "Drizzle"], [12, "Freezing drizzle"], [193, "Wet snow"],
  [201, "Intermittent rain"], [205, "Intermittent dry snow"], [206, "Intermittent damp snow"],
  [207, "Intermittent rain and snow"], [213, "Intermittent wet snow"],
]);

export const PEARP_TYPE = "PEARP type";

export function pearpType(value: number): string {
  return types.get(Math.round(value)) ?? "Unknown type";
}

export function pearpBands(palette: Palette): { name: string; compact: string; color: string }[] {
  return palette.stops.map(([level, color]) => {
    const name = pearpType(level + 0.5);
    const compact = name.replace("Intermittent ", "Int. ").replace("Freezing ", "Frz. ").replace("rain and snow", "mix");
    return { name, compact, color };
  });
}
