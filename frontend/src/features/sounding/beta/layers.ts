import type { PlotLevel, SoundingPlot } from "../../../types/soundingPlot";
import { axisY, bottom, displayFace, fmt, top, y, type Drawing } from "./drawing";
import { windColor } from "./winds";

// Leave the narrow area above 111 hPa for the signed scale.
const visibleOmega = (level: PlotLevel) => level.omega !== null && level.pressure >= 111 && level.pressure <= 1050;
export const hasOmega = (data: SoundingPlot) => data.levels.some(visibleOmega);

const spine = 69, step = 3.2, limit = 15;

export function drawOmega(d: Drawing, levels: PlotLevel[]) {
  const { c, line, mono, text, rect, label, ink, water, temp, grid } = d;
  const start = y(111);
  text("OMEGA", spine, 109, 20, ink, 600, "center", undefined, displayFace);
  text("µbar/s", spine, axisY, 16, label, 600, "center");
  for (const direction of [1, -1]) {
    const x = spine - direction * 10 * step;
    const color = direction === 1 ? water : temp;
    mono(direction === 1 ? "+10" : "−10", x, 131, 15, color, "center");
    rect(Math.min(x, x - direction * 16), start, 16, bottom - start, color + "0b");
    c.setLineDash([2, 6]);
    line(x, start, x, bottom, color + "9e", 1.2);
    c.setLineDash([]);
  }
  mono("0", spine, 131, 14, label, "center");
  if (!levels.some(visibleOmega)) {
    text("No Data", spine, (start + bottom) / 2, 16, label, 500, "center");
    return;
  }
  line(spine, start, spine, bottom, label, 1.1);
  for (let p = 150; p <= 1050; p += 50) {
    const yy = y(p), major = p % 100 === 0 || p === 850;
    const extent = major ? limit * step : 6;
    line(spine - extent, yy, spine + extent, yy, grid + "93", 1);
  }
  for (const { pressure, omega } of levels) {
    if (pressure < 111 || omega === null) continue;
    const yy = y(pressure);
    if (omega === 0) { rect(spine - 1.6, yy - 1.6, 3.2, 3.2, ink); continue; }
    // Positive pressure velocity (sinking) goes left. Keep a common scale
    // across profiles, with an open arrow for values beyond the strip.
    const dir = omega > 0 ? -1 : 1, color = omega > 0 ? water : temp;
    const end = spine + dir * Math.min(limit, Math.abs(omega)) * step;
    const strong = Math.abs(omega) >= 10;
    line(spine, yy, end, yy, color, strong ? 4 : 2.5);
    if (Math.abs(omega) > limit) {
      for (const sign of [-1, 1]) line(end - dir * 4, yy + sign * 4, end + dir, yy, color, 2.4);
    } else {
      const size = strong ? 6 : 4;
      rect(end - size / 2, yy - size / 2, size, size, strong ? ink : color);
    }
  }
}

function drawInflow(d: Drawing, data: SoundingPlot, x: number) {
  if (!data.inflow) return;
  const [base, cap, low, height] = data.inflow;
  const a = Math.max(top, y(cap)), b = Math.min(bottom, y(base));
  if (b <= a) return;
  const color = d.inflow;
  const from = base === data.levels[0]?.pressure ? "SFC" : fmt(low, 0, " m");
  const to = fmt(height, 0, " m");
  // The two crossbars stay at the reported bounds, even in a shallow layer.
  d.line(x, a, x, b, color, 2.4);
  d.line(x - 4, a, x + 10, a, color, 2.2);
  d.line(x - 8, b, x + 10, b, color, 2.8);
  for (const [, p] of data.heightMarks) {
    const tick = y(p);
    if (tick > a + 7 && tick < b - 7) d.line(x - 5, tick, x, tick, color, 1.6);
  }
  const shallow = b - a < 62;
  const middle = shallow ? Math.max(top + 34, b - 12) : (a + b) / 2;
  if (shallow) {
    if (b - a < 19) d.line(x, a, x + 10, middle - 1, color, 1.4);
    d.text(from + " – " + to, x + 16, middle, 18, color, 660, "left", 131);
  } else {
    d.mono(to, x + 16, a + 2, 17, color, "left");
    d.text(from, x + 16, b - 9, 19, color, 660, "left", undefined, displayFace);
  }
  const row = shallow ? middle - 23 : middle - 2;
  d.text("ESRH", x + 16, row, 18, color, 600, "left", undefined, displayFace);
  if (data.metrics.esrh !== null) {
    d.mono(fmt(data.metrics.esrh, 0, " m²/s²"), x + 55, row, 16, d.ink, "left", 99);
  } else d.mono("—", x + 55, row, 16, d.label, "left");
}

export function drawLayers(d: Drawing, data: SoundingPlot, left: number, winter: boolean) {
  const { line, rect, text, ink, water, lift, temp, high } = d;
  const bracket = (x: number, base: number, cap: number, color: string) => {
    const a = Math.max(top, y(cap)), b = Math.min(bottom, y(base));
    if (a >= b) return null;
    rect(x, a, 10, b - a, color + "1f");
    for (let v = a + 8; v < b - 1; v += 7) line(x + 1, v, x + 9, v - 6, color + "95", 1.2);
    line(x, a, x, b, color, 2);
    for (const v of [a, b]) line(x, v, x + 14, v, color, 2);
    return { a, b, mid: Math.max(top + 17, Math.min(bottom - 17, (a + b) / 2)) };
  };

  const growth = winter ? data.winter?.growth ?? [] : data.hailZone ? [data.hailZone] : [];
  for (const [km, pressure] of data.heightMarks) {
    const at = y(pressure);
    if (at < top + 9 || at > bottom - 9) continue;
    const color = windColor(d, km * 1000, 0);
    line(left, at, left + 7, at, color, 1.8);
    d.mono(fmt(km, 0, " km"), left + 11, at, 14, color, "left", 41);
  }
  const first = left + 61;
  const hgzCape = winter ? null : data.severe.hgzCape;
  let last = Infinity;
  for (const [base, cap] of growth) {
    const zone = bracket(first, base, cap, water);
    if (!zone || Math.abs(zone.mid - last) < 24) continue;
    const titleY = hgzCape === null ? zone.mid : Math.max(top + 11, Math.min(bottom - 32, zone.mid - 10));
    text(winter ? "DGZ" : "HGZ", first + 16, titleY, 20, water, 600, "left", 36, displayFace);
    if (hgzCape !== null) {
      text("CAPE", first + 52, titleY, 17, water, 600, "left", 39, displayFace);
      d.mono(fmt(hgzCape, 0, " J/kg"), first + 16, titleY + 21, 16, ink, "left", 88);
    }
    last = zone.mid;
    if (zone.b - zone.a > 82) {
      // A winter layer can start at the ground or end in an inversion.
      d.mono(winter ? fmt(cap) : "-30°", first + 18, zone.a, 14, d.label, "left");
      d.mono(winter ? fmt(base) : "-10°", first + 18, zone.b, 14, d.label, "left");
    }
  }
  const rateX = first + (growth.length ? hgzCape === null ? 67 : 114 : 0);
  if (data.maxLapse) {
    const [base, cap, rate] = data.maxLapse;
    const x = rateX;
    const color = rate >= 8 ? high : rate >= 7 ? temp : lift;
    const zone = bracket(x, base, cap, color);
    if (zone) {
      text("LR", x + 17, zone.mid - 10, 19, color, 600, "left", undefined, displayFace);
      d.mono(fmt(rate, 1), x + 42, zone.mid - 10, 18, ink, "left", 44);
      text("°C/km", x + 17, zone.mid + 10, 16, d.label);
    }
  }
  if (!winter) drawInflow(d, data, rateX + (data.maxLapse ? 98 : 9));
}
