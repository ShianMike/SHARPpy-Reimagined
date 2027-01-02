import type { PlotLevel, PlotParcel, SoundingPlot } from "../../../types/soundingPlot";
import { axisY, bottom, displayFace, fmt, humidityLeft, humidityWidth, right, top, y, type Drawing, type SkewGeometry } from "./drawing";
import { drawLayers, drawOmega } from "./layers";
import { windColor } from "./winds";
import { drawWinterLayers, winterMarkers } from "./winter";

const barbX = right + 90;

export function drawHumidity(d: Drawing, levels: readonly PlotLevel[]) {
  const { c, humidityColors } = d;
  type Sample = { x: number; cy: number; bin: number };
  let run: Sample[] = [];
  d.clip(humidityLeft, top, humidityWidth, bottom - top);
  const paint = () => {
    const first = run[0], last = run.at(-1);
    if (!first || !last) return;
    if (first === last) {
      const color = humidityColors[first.bin] ?? d.label;
      d.circle(first.x, first.cy, 1.7, color, 1, color);
      return;
    }
    // Color follows RH at each pressure, including intermediate shades
    // across a sharp moisture transition in a sparse profile.
    const ramp = c.createLinearGradient(0, top, 0, bottom);
    c.beginPath();
    c.moveTo(first.x, first.cy);
    for (const [i, point] of run.entries()) {
      const prev = run[i - 1] ?? point;
      const delta = point.bin - prev.bin;
      const steps = Math.max(1, Math.abs(delta));
      for (let j = 1; j <= steps; j++) {
        const cy = j === steps ? point.cy : prev.cy + (point.cy - prev.cy) * j / steps;
        const bin = prev.bin + Math.sign(delta) * j;
        ramp.addColorStop((cy - top) / (bottom - top), humidityColors[bin] ?? d.label);
      }
      if (i) c.lineTo(point.x, point.cy);
    }
    c.strokeStyle = ramp; c.lineWidth = 2.4; c.stroke();
    c.lineTo(humidityLeft, last.cy); c.lineTo(humidityLeft, first.cy);
    c.fillStyle = ramp; c.globalAlpha = d.light ? 0.22 : 0.32; c.fill(); c.globalAlpha = 1;
  };
  for (const { humidity, pressure } of levels) {
    if (humidity === null) { paint(); run = []; continue; }
    const fraction = Math.min(1, Math.max(0, humidity / 100));
    run.push({ x: humidityLeft + fraction * humidityWidth, cy: y(pressure), bin: Math.round(fraction * (humidityColors.length - 1)) });
  }
  paint();
  c.restore();
}

export function windBarb(d: Drawing, level: PlotLevel, ground: number | null | undefined) {
  const { c, line, circle } = d;
  const { windDirection, windSpeed } = level;
  if (windSpeed === null || windSpeed < 0) return;
  const color = windColor(d, level.height, ground);
  let flags = Math.round(windSpeed / 5);
  if (!flags) { circle(barbX, y(level.pressure), 4.3, color, 2); return; }
  if (windDirection === null || flags > 100) return;
  c.save(); c.translate(barbX, y(level.pressure)); c.rotate(windDirection * Math.PI / 180);
  c.lineCap = "round";
  line(0, 0, 0, -24, color, 2.2);
  circle(0, 0, 1.6, color, 1, color);
  let dy = -24;
  while (flags >= 10) {
    c.beginPath(); c.moveTo(0, dy); c.lineTo(11, dy - 4); c.lineTo(0, dy + 5);
    c.fillStyle = color; c.fill(); dy += 7; flags -= 10;
  }
  while (flags >= 2) { line(0, dy, 11, dy - 4, color, 2); dy += 4; flags -= 2; }
  if (flags) { if (dy === -24) dy += 4; line(0, dy, 6, dy - 2, color, 2); }
  c.restore();
}

function drawGrid(d: Drawing, data: SoundingPlot, { left, x }: SkewGeometry, ground: number) {
  const { c, text, line, clip, grid, label, lift, water, dew, light } = d;

  clip(left, top, right - left, ground - top);
  if (light) d.rect(left, top, right - left, ground - top, d.plot);
  for (const [family, color, opacity] of [
    [data.grid.dry, lift, light ? 0.21 : 0.28],
    [data.grid.moist, water, light ? 0.29 : 0.36],
    [data.grid.mixing, dew, light ? 0.32 : 0.36],
  ] as const) {
    c.globalAlpha = opacity;
    c.setLineDash(family === data.grid.dry ? [] : family === data.grid.moist ? [5, 5] : [2, 5]);
    for (const series of family) {
      c.beginPath();
      series.forEach((t, i) => {
        const p = data.grid.pressure[i];
        if (t != null && p !== undefined && (family !== data.grid.mixing || p >= 500)) c.lineTo(x(t, p), y(p));
      });
      c.strokeStyle = color; c.lineWidth = 1; c.stroke();
    }
  }
  c.setLineDash([]);
  for (let t = -130; t < 60; t += 10) {
    c.globalAlpha = t === 0 ? 0.88 : light ? 0.59 : 0.67;
    line(x(t, 1050), bottom, x(t, 100), top, t === 0 ? water : grid, t === 0 ? 1.7 : 1.1);
  }
  c.restore();
  // Link the temperature scale to elevated terrain, leaving room for the surface readings.
  const below = ground + 30;
  if (below < bottom) {
    clip(left, below, right - left, bottom - below);
    c.setLineDash([4, 7]);
    c.globalAlpha = 0.55;
    for (let t = -40; t <= 50; t += 10) {
      line(x(t, 1050), bottom, x(t, 100), top, t === 0 ? water : grid, 1.4);
    }
    c.restore();
  }
  for (let t = -40; t <= 50; t += 10) {
    const value = t === 0 ? "0°C" : `${String(t)}°`;
    d.mono(value, x(t, 1050), axisY, 17, t === 0 ? water : label, "center");
  }
  for (let p = 100; p <= 1050; p += 25) {
    const major = p % 100 === 0 || p === 850 || p === 250 || p === 150;
    const tick = major || p % 50 === 0;
    const yy = y(p);
    if (major) {
      const reference = light && [200, 300, 500, 700, 850, 1000].includes(p);
      if (yy < ground) line(left, yy, right, yy, reference ? label + "91" : grid, reference ? 1.25 : 1);
      line(humidityLeft, yy, humidityLeft + humidityWidth, yy, grid, 0.9);
    }
    line(left - (major ? 10 : tick ? 6 : 3), yy, left, yy, major ? label : grid, major ? 1.4 : 1);
    if (major && p !== 800 && p !== 900) d.mono(String(p), left - 17, yy, 17, label);
  }
  line(left, top, left, bottom, grid, 1.1);
  text("hPa", left - 15, axisY, 15, label, 600, "right");
  text("RH %", humidityLeft + humidityWidth / 2, axisY, 16, label, 600, "center");
  text("kt", barbX, axisY, 16, label, 600, "center");
}

export function drawParcelLevels(d: Drawing, row: PlotParcel, ground: number) {
  const equilibrium = row.lfcPressure === null ? null : row.elPressure;
  const marks = [
    { name: "MPL", pressure: equilibrium === null ? null : row.mplPressure, height: row.mpl, color: d.water },
    { name: "EL", pressure: equilibrium, height: row.el, color: d.high },
    { name: "LFC", pressure: row.lfcPressure, height: row.lfc, color: d.lift },
    { name: "LCL", pressure: row.lclPressure, height: row.lcl, color: d.dew },
  ].flatMap(({ pressure, ...mark }) => pressure !== null && pressure > 0 && pressure <= 1050 && y(pressure) <= ground + 0.5
    ? [{ ...mark, at: y(pressure) }] : []).sort((a, b) => a.at - b.at);
  // Only the labels move. Each short tick stays on its true pressure.
  let previous = top - 16;
  for (const [i, { name, height, color, at }] of marks.entries()) {
    const cy = Math.max(previous + 28, Math.min(at, ground - 14 - 28 * (marks.length - 1 - i)));
    previous = cy;
    if (at < top) {
      // A deep ascent can overshoot the 100 hPa ceiling. Do not pin it to a false pressure.
      d.line(right - 19, cy + 7, right - 19, cy - 7, color, 2);
      for (const dx of [-5, 5]) d.line(right - 19, cy - 7, right - 19 + dx, cy - 1, color, 2);
    } else {
      d.line(right - 12, at, right - 1, at, color, 3);
      d.line(right - 12, at, right - 30, cy, color, 1.8);
    }
    d.text(name, right - 37, cy, 21, color, 600, "right", 34, displayFace);
    if (height !== null) d.mono(fmt(height, 0, " m"), right - 77, cy, 16, d.label, "right", 70);
  }
}

export function drawDescent(d: Drawing, trace: SoundingPlot["downdraft"], { x }: SkewGeometry) {
  const { c, descent } = d;
  if (trace.length < 2) return;
  c.beginPath();
  let connected = false;
  for (const point of trace) {
    if (!point) { connected = false; continue; }
    const [p, t] = point;
    if (connected) c.lineTo(x(t, p), y(p));
    else c.moveTo(x(t, p), y(p));
    connected = true;
  }
  c.strokeStyle = descent; c.lineWidth = 2.7;
  c.setLineDash([12, 5, 2, 5]); c.stroke(); c.setLineDash([]);
  const source = trace[0], end = trace.at(-1);
  if (source) d.circle(x(source[1], source[0]), y(source[0]), 4.5, descent, 2);
  if (end) {
    const cx = x(end[1], end[0]), cy = y(end[0]);
    for (const dx of [-5, 5]) d.line(cx, cy, cx + dx, cy - 7, descent, 2.2);
  }
}

export function drawThermal(d: Drawing, data: SoundingPlot, row: PlotParcel, winter: boolean, skew: SkewGeometry) {
  const { left, x } = skew;
  const { c, text, line, clip, temp, dew, lift, water, high, label, paper } = d;
  const levels = data.levels.filter(l => l.pressure >= 100 && l.pressure <= 1050);
  const ground = Math.min(bottom, y(data.levels[0]?.pressure ?? 1050));
  drawGrid(d, data, skew, ground);
  if (skew.omega) drawOmega(d, levels);
  if (winter && data.winter) drawWinterLayers(d, data.winter, ground);
  clip(left, top, right - left, bottom - top);
  line(left, ground, right, ground, label, 1.4);
  if (winter && data.winter) winterMarkers(d, data.winter, left, ground);
  if (!winter) {
    const trace = row.trace;
    for (let i = 1; i < trace.length; i++) {
      const a = trace[i - 1], b = trace[i];
      if (!a || !b || a[2] == null || b[2] == null) continue;
      c.fillStyle = a[1] + b[1] > a[2] + b[2] ? temp + (d.light ? "2a" : "44") : high + (d.light ? "2e" : "42");
      c.beginPath(); c.moveTo(x(a[1], a[0]), y(a[0])); c.lineTo(x(b[1], b[0]), y(b[0]));
      c.lineTo(x(b[2], b[0]), y(b[0])); c.lineTo(x(a[2], a[0]), y(a[0])); c.fill();
    }
    c.beginPath();
    for (const [p, t] of trace) c.lineTo(x(t, p), y(p));
    c.strokeStyle = lift; c.setLineDash([9, 5]); c.lineWidth = 2.9; c.stroke(); c.setLineDash([]);
  }
  drawLayers(d, data, left, winter);
  for (const key of ["wetbulb", "vtmp", "dwpc", "tmpc"] as const) {
    c.beginPath();
    let connected = false;
    for (const l of levels) {
      const t = l[key];
      if (t === null) { connected = false; continue; }
      if (connected) c.lineTo(x(t, l.pressure), y(l.pressure));
      else c.moveTo(x(t, l.pressure), y(l.pressure));
      connected = true;
    }
    if (key === "wetbulb" || key === "vtmp") {
      c.setLineDash(key === "vtmp" ? [4, 5] : [11, 4]);
      c.strokeStyle = key === "vtmp" ? temp : dew === water ? high : water;
      c.lineWidth = 2.3; c.stroke(); c.setLineDash([]);
      continue;
    }
    const color = key === "tmpc" ? temp : dew;
    c.lineWidth = 6; c.strokeStyle = paper + "b0"; c.stroke();
    c.strokeStyle = color; c.lineWidth = 3.6; c.stroke();
    const s = levels[0];
    if (s && s[key] !== null) d.circle(x(s[key], s.pressure), y(s.pressure), 4.5, paper, 2, color);
  }
  if (!winter) drawDescent(d, data.downdraft, skew);
  c.restore();
  const sfc = levels[0];
  if (sfc && sfc === data.levels[0]) {
    for (const field of ["tmpc", "dwpc"] as const) {
      const t = sfc[field];
      if (t == null) continue;
      const isTemp = field === "tmpc";
      const color = isTemp ? temp : dew;
      const cx = Math.min(right - 75, Math.max(left + 75, x(t, sfc.pressure)));
      const labelY = ground + 15;
      const start = cx + (isTemp ? 7 : -7);
      text(d.temperature.absolute(t, 1, d.temperature.unit), start, labelY, 17, color, 730, isTemp ? "left" : "right");
    }
  }
  let last = bottom + 40;
  for (const l of levels) {
    if ((l.wind || l.windSpeed === 0) && y(l.pressure) > top + 9 && last - y(l.pressure) > 31) {
      windBarb(d, l, data.levels[0]?.height); last = y(l.pressure);
    }
  }
  drawHumidity(d, levels);
  if (!winter) drawParcelLevels(d, row, ground);
}
