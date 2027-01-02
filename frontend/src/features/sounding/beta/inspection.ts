import type { PlotLevel, SoundingPlot, Wind } from "../../../types/soundingPlot";
import type { ViewField, ViewPoint, SoundingView } from "../../../types/soundingView";
import { bottom, fmt, sheetHeight, humidityLeft, humidityWidth, right, side, top, W, y, type SkewGeometry } from "./drawing";
import type { windGeometry } from "./winds";

export function inspectionFor(data: SoundingPlot, geo: ReturnType<typeof windGeometry>, matchedForecast: boolean, { left, width, x, omega }: SkewGeometry, winter = false) {
  const points: ViewPoint[] = [];
  const heightPx = sheetHeight(winter);
  const visible = new Set(geo.levels);
  const levels = data.levels.filter(l => l.pressure >= 100 && l.pressure <= 1050);
  const point = (wind: Wind) => ({ x: (side + geo.px(wind[0])) / W, y: geo.py(wind[1]) / heightPx });
  const addWind = (index: number, label: string, wind: Wind) => {
    const values = (["u", "v"] as const).map((key, i) => ({
      key, label: key.toUpperCase(), unit: "kt", min: -350, max: 350,
      value: wind[i] ?? 0, original: (index >= 0 ? data.original[key][index] : data.original.storm[-2 * (index + 1) + i]) ?? null,
    }));
    points.push({ id: (index < 0 ? "storm:" : "wind:") + String(index), label, values, ...point(wind) });
  };
  const reading = (l: PlotLevel) => {
    const { index, pressure, height, tmpc, dwpc, wind, windDirection, windSpeed } = l;
    const cy = y(pressure) / heightPx;
    const title = fmt(pressure, 1).replace(/\.0$/, "") + " hPa";
    for (const key of ["tmpc", "dwpc"] as const) {
      const value = l[key];
      if (value == null) continue;
      const cx = x(value, pressure);
      if (cx < left || cx > right) continue;
      const label = key === "tmpc" ? "Temperature" : "Dewpoint";
      const field: ViewField = { key, value, label, original: data.original[key][index] ?? null, unit: "°C", min: -150, max: 65 };
      points.push({ id: key + ":" + String(index), label: label + " · " + title, x: cx / W, y: cy, values: [field] });
    }
    const hodograph = wind && visible.has(l) ? point(wind) : null;
    if (hodograph && wind) addWind(index, "Wind · " + title, wind);
    return { index, y: cy, pressure, height, tmpc, dwpc, wetbulb: l.wetbulb, vtmp: l.vtmp, humidity: l.humidity, windDirection, windSpeed, hodograph,
      ...(omega ? { omega: l.omega } : {}) };
  };
  const inspection = {
    bounds: { left: (omega ? 16 : left) / W, right: (humidityLeft + humidityWidth) / W, top: top / heightPx, bottom: bottom / heightPx },
    levels: levels.map(reading),
  };
  for (const name of ["right", "left"] as const) {
    const wind = data.vectors[name];
    if (wind && geo.names.includes(name)) addWind(name === "right" ? -1 : -2, name === "right" ? "Right Mover" : "Left Mover", wind);
  }
  return { points, inspection, beta: { matchedForecast, degreesPerX: W * 100 / width, knotsPerX: W / geo.scale,
    knotsPerY: -heightPx / geo.scale, ...(winter ? { winter: data.winter } : {}) } } satisfies
    Pick<SoundingView, "points" | "inspection" | "beta">;
}
