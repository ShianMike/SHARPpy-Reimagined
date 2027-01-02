import type { HeightSample, SoundingPlot } from "../../../types/soundingPlot";
import { fmt, H, type Drawing } from "./drawing";
import { profileAxes, type Axis, type Mover } from "./profileAxes";
import { hailComparison } from "./hail";

const base = H - 50, top = 1010;
const fixedPercent = { min: 0, max: 100, ticks: [0, 25, 50, 75, 100] };

function frame(d: Drawing, x: number, title: string, axis: Axis, height: number, gutter = 0) {
  const { c, mono, label, grid, line, text } = d;
  const left = x + 30, end = x + 210, right = end - gutter;
  const px = (value: number) => left + (right - left) * (value - axis.min) / (axis.max - axis.min);
  const py = (km: number) => base - km * (base - top) / height;
  d.heading(title, x, 957);
  if (d.light) d.rect(left, top, right - left, base - top, d.plot);
  text("km", x + 6, top - 26, 14, label, 560, "center");
  for (let z = 0; z <= height; z++) {
    const y = py(z);
    const minor = height === 12 && z % 2 !== 0;
    line(left, y, right, y, z ? grid + (minor ? "52" : "b8") : label);
    if (!minor) mono(String(z), left - 10, y, 16, label);
  }
  for (const t of axis.ticks) {
    const cx = px(t);
    const zero = t === 0 && axis.min < 0;
    if (!zero) c.setLineDash([3, 6]);
    line(cx, top, cx, base, zero ? label : grid, zero ? 1.5 : 1);
    c.setLineDash([]);
    line(cx, base, cx, base + 5, label);
    const value = Math.abs(t) >= 1000 ? String(t / 1000) + "k" : String(t);
    mono(value, cx, base + 26, 16, zero ? d.ink : label, "center", 48);
  }
  const key = (name: string, color: string, align: "left" | "right" = "left") => {
    text(name, align === "left" ? left : end, top - 26, 17, color, 600, align);
  };
  const unit = (name: string, position: "title" | "right" | "center") => {
    const centered = position === "center";
    text(name, centered ? (left + end) / 2 : end, position === "title" ? 957 : top - 26,
      15, label, 550, centered ? "center" : "right");
  };
  const missing = () => {
    text("No Data", (left + right) / 2, (top + base) / 2, 17, label, 500, "center");
  };
  return { px, py, key, unit, missing, right, end };
}

type Chart = ReturnType<typeof frame>;

function trace(d: Drawing, chart: Chart, samples: HeightSample[], index: Mover, color: string, dash = false) {
  const { c } = d;
  let connected = false;
  c.beginPath();
  for (const sample of samples) {
    const v = sample[index];
    if (v === null) { connected = false; continue; }
    const x = chart.px(v), y = chart.py(sample[0]);
    if (connected) c.lineTo(x, y);
    else c.moveTo(x, y);
    connected = true;
  }
  c.strokeStyle = color; c.lineWidth = 2.8;
  if (dash) c.setLineDash([7, 4]);
  c.stroke(); c.setLineDash([]);
}

// A gap in either boundary interrupts the fill. Close each continuous
// patch once to keep the export free of seams between adjacent samples.
function band(d: Drawing, chart: Chart, rows: HeightSample[], index: Mover, color: string, between = false) {
  const { c } = d;
  const edge: [number, number][] = [];
  const close = () => {
    if (!edge.length) return;
    for (const [x, y] of edge.reverse()) c.lineTo(x, y);
    c.closePath(); c.fillStyle = color + (d.light ? "28" : "44"); c.fill();
    edge.length = 0;
  };
  for (const row of rows) {
    const a = row[index], b = between ? row[2] : 0;
    if (a === null || b === null) { close(); continue; }
    const y = chart.py(row[0]);
    if (!edge.length) { c.beginPath(); c.moveTo(chart.px(a), y); }
    else c.lineTo(chart.px(a), y);
    edge.push([chart.px(b), y]);
  }
  close();
}

function streamwise(d: Drawing, chart: Chart, rows: HeightSample[], mover: Mover) {
  chart.key("Cyclonic", d.temp); chart.key("Anticyclonic", d.water, "right");
  if (!rows.some(row => row[mover] !== null)) { chart.missing(); return; }
  const samples = rows.map(([km, right, left]) => {
    const signed = mover === 1 ? right : left;
    const value = signed === null ? null : Math.abs(signed);
    return [km, value, signed] as const;
  });
  const { px, py } = chart;
  const { c } = d;
  for (const [i, [km, v, sign]] of samples.entries()) {
    const prev = samples[i - 1];
    if (!prev || v === null || sign === null || prev[1] === null || prev[2] === null) continue;
    const ink = sign + prev[2] >= 0 ? d.temp : d.water;
    const a = py(prev[0]), b = py(km);
    c.beginPath(); c.moveTo(px(0), a); c.lineTo(px(prev[1]), a);
    c.lineTo(px(v), b); c.lineTo(px(0), b); c.closePath();
    c.fillStyle = ink + (d.light ? "2c" : "4a"); c.fill();
  }
  trace(d, chart, samples, 1, d.dew === d.water ? d.ink : d.dew);
  for (const [km, value] of samples) {
    if (value === null || ![0.5, 1, 3].includes(km)) continue;
    const x = px(value), y = py(km);
    c.setLineDash([2, 4]);
    d.line(x, y, chart.right + 7, y, d.label, 1.25);
    c.setLineDash([]);
    d.circle(x, y, 4.4, d.ink, 2, d.plot);
    d.mono(fmt(value, 0, "%"), chart.end, y, 16, d.ink, "right", 40);
  }
}

export function severeCharts(d: Drawing, data: SoundingPlot, mover: Mover, axes = profileAxes([data], mover)) {
  const { streamwise: stream, relative, potential, stepwise } = data.severe;
  const direction = mover === 1 ? "RM" : "LM";
  d.line(1040, 943, 1040, H - 30, d.grid);
  hailComparison(d, data, axes.hail);
  const rotation = frame(d, 1058, "Streamwiseness", fixedPercent, 6, 52);
  rotation.unit(direction + " · %", "title");
  streamwise(d, rotation, stream, mover);
  const wind = frame(d, 1302, "Storm-Relative Wind", axes.relative, 12);
  wind.key("Speed", d.lift); wind.unit(direction + " · kt", "right");
  if (relative.some(v => v[mover] !== null)) trace(d, wind, relative, mover, d.lift);
  else wind.missing();
  const thermal = frame(d, 1546, "Potential Temperature", axes.potential, 12);
  thermal.unit("K", "center");
  thermal.key("θ", d.lift); thermal.key("θe", d.inflow, "right");
  if (potential.some(([, a, b]) => a !== null || b !== null)) {
    band(d, thermal, potential, 1, d.inflow, true);
    trace(d, thermal, potential, 1, d.lift);
    trace(d, thermal, potential, 2, d.inflow, true);
  } else thermal.missing();
  const lift = frame(d, 1790, "Stepwise CIN & CAPE", axes.stepwise, 4);
  lift.unit("J/kg", "center");
  lift.key("CIN", d.water); lift.key("CAPE", d.lift, "right");
  if (stepwise.some(([, a, b]) => a !== null || b !== null)) {
    band(d, lift, stepwise, 1, d.water);
    band(d, lift, stepwise, 2, d.lift);
    trace(d, lift, stepwise, 1, d.water);
    trace(d, lift, stepwise, 2, d.lift);
  } else lift.missing();
}
