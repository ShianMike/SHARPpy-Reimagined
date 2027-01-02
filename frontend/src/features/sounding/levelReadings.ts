import { convertUnit, displayUnit, type UnitPreferences } from "../../lib/displayUnits";
import { WINTER_LAYERS, type WinterPlot } from "../../types/soundingPlot";
import type { InspectionLevel } from "../../types/soundingView";

type Rows = [label: string, value: string][];

export function levelReadings(level: InspectionLevel | undefined, units: UnitPreferences, winter?: WinterPlot | null) {
  if (!level) return { all: [], skew: [], wind: [] };
  const reading = (value: number | null, source: string): string => {
    const unit = displayUnit(source, units);
    return value === null ? "Unavailable" : `${convertUnit(value, source, unit).toFixed(1)} ${unit}`;
  };
  const location: Rows = [
    ["Pressure", `${level.pressure.toFixed(1)} hPa`],
    ["Height", level.height === null ? "Unavailable" : `${String(Math.round(level.height))} m MSL`],
  ];
  const skew: Rows = [...location, ["Temperature", reading(level.tmpc, "°C")], ["Dewpoint", reading(level.dwpc, "°C")]];
  const celsius = (value: number | null) => value === null ? "Unavailable" : `${value.toFixed(1)} °C`;
  if (level.wetbulb !== undefined) skew.push(["Wet Bulb", celsius(level.wetbulb)]);
  if (level.vtmp !== undefined) skew.push(["Virtual Temp", celsius(level.vtmp)]);
  if (level.humidity !== undefined) skew.push(["RH", level.humidity === null ? "Unavailable" : `${level.humidity.toFixed(1)}%`]);
  const windItem: Rows[number] = ["Wind", level.windSpeed === 0 ? "Calm" :
    level.windDirection === null || level.windSpeed === null ? "Unavailable" :
      `${String(Math.round(level.windDirection)).padStart(3, "0")}° / ${reading(level.windSpeed, "kt")}`];
  const extra: Rows = [];
  if (level.omega !== undefined) extra.push(["Omega", level.omega === null ? "Unavailable" : `${level.omega.toFixed(2)} µbar/s`]);
  if (winter) {
    for (const [key, label] of WINTER_LAYERS) {
      const layer = winter[key].find(([base, cap]) => level.pressure <= base && level.pressure >= cap);
      if (layer) extra.push([label, `${layer[0].toFixed(1)}–${layer[1].toFixed(1)} hPa`]);
    }
  }
  return { all: [...skew, windItem, ...extra], skew: [...skew, ...extra], wind: [...location, windItem] };
}
