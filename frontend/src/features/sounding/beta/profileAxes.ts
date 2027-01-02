import type { HeightSample, SoundingPlot } from "../../../types/soundingPlot";

export type Mover = 1 | 2;
export interface Axis { min: number; max: number; ticks: number[] }

/** Share one readable horizontal scale per quantity for the entire animation. */
function scale(values: number[], lo: number, hi: number, intervals = 4): Axis {
  const min = Math.min(lo, ...values), max = Math.max(hi, ...values);
  const raw = (max - min) / intervals;
  const order = 10 ** Math.floor(Math.log10(raw));
  const step = ([1, 2, 2.5, 5].find(m => m * order >= raw) ?? 10) * order;
  const start = Math.floor(min / step);
  const end = Math.ceil(max / step);
  return { min: start * step, max: end * step, ticks: Array.from({ length: end - start + 1 }, (_, i) => (start + i) * step) };
}

export function profileAxes(plots: SoundingPlot[], mover: Mover) {
  const profiles = plots.map(plot => plot.severe);
  const both = ([, a, b]: HeightSample) => [a, b].filter(v => v !== null);
  const wind = profiles.flatMap(p => p.relative.map(s => s[mover]).filter(v => v !== null));
  const thermal = profiles.flatMap(p => p.potential.flatMap(both));
  const energy = profiles.flatMap(p => p.stepwise.flatMap(both));
  const hail = plots.flatMap(p => [p.metrics.ship ?? 0, ...p.severe.shipRanges.map(([, edges]) => edges[3])]);
  return {
    relative: scale(wind, 0, 20), potential: scale(thermal, 300, 320),
    stepwise: scale(energy, 0, 100), hail: scale(hail, 0, 5, 5),
  };
}
export type ProfileAxes = ReturnType<typeof profileAxes>;
