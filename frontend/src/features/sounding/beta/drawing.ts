import { convertUnit, type UnitPreferences } from "../../../lib/displayUnits";
import type { SoundingColorStyle } from "../../../types/soundings";
import type { Reading } from "../../../types/soundingPlot";

export const W = 2048, H = 1440, winterHeight = 1120;
export const sheetHeight = (winter: boolean) => winter ? winterHeight : H;
export const side = W - 964;
export const right = side - 128, top = 111, bottom = 877;
export const humidityLeft = right + 13, humidityWidth = 40;
export const axisY = bottom + 32;
const skew = Math.tan((100 / 3) * Math.PI / 180);
export const y = (p: number) => top + (bottom - top) * Math.log(p / 100) / Math.log(10.5);
export function skewGeometry(omega: boolean) {
  const left = omega ? 184 : 76;
  const width = right - left;
  // Classic uses a 100-degree range and a 33⅓° skew. Keep this in chart
  // coordinates so resizing the sheet never changes a profile's shape.
  const x = (t: number, p: number) => left + width * ((t + 48) / 100 + skew * (bottom - y(p)) / (bottom - top));
  return { left, width, x, omega };
}
export type SkewGeometry = ReturnType<typeof skewGeometry>;
export const fmt = (v: Reading | undefined, decimals = 0, suffix = "") => v == null ? "—" : (Math.abs(v) < 0.5 * 10 ** -decimals ? 0 : v).toFixed(decimals) + suffix;

export function temperatureScale(preference: UnitPreferences["temperature"]) {
  const unit = preference === "°F" ? "°F" : "°C";
  const absolute = (celsius: Reading | undefined, digits = 1, suffix = " " + unit) =>
    fmt(celsius == null ? null : convertUnit(celsius, "°C", unit), digits, suffix);
  return { unit, absolute };
}

export const displayFace = '"Barlow Condensed", "Arial Narrow", sans-serif';
export const monoFace = '"IBM Plex Mono", Consolas, monospace';
export const bodyFace = 'Barlow, "Segoe UI", sans-serif';

export function drawing(c: CanvasRenderingContext2D, style: SoundingColorStyle, temperature: UnitPreferences["temperature"]) {
  const tokens = getComputedStyle(document.documentElement);
  const light = style === "inverted";
  const color = (name: string) => tokens.getPropertyValue(`--plot-${light ? "light" : "dark"}-${name}`).trim();
  const ink = color("ink"), label = color("label"), grid = color("grid"), paper = color("paper"), plot = color("plot");
  const temp = color("temp"), water = color("water"), lift = color("lift"), high = color("high");
  const descent = color("descent"), inflow = color("inflow");
  const humidityColors = color("rh").split(/\s+/);
  const accent = light ? color("accent") : tokens.getPropertyValue("--brand-orange").trim();
  const dew = style === "protanopia" ? water : color("dew");
  const layers = [temp, lift, style === "protanopia" ? ink : dew, water, high];
  const text = (value: string, x: number, y: number, size = 18, fill = ink, weight = 550, align: CanvasTextAlign = "left", maxWidth?: number, face = bodyFace) => {
    c.font = `${String(weight)} ${String(size)}px ${face}`;
    c.fillStyle = fill;
    c.textAlign = align;
    c.textBaseline = "middle";
    c.fillText(value, x, y, maxWidth);
  };
  const mono = (value: string, x: number, y: number, size = 18, fill = ink, align: CanvasTextAlign = "right", width?: number) => {
    text(value, x, y, size, fill, 500, align, width, monoFace);
  };
  const heading = (value: string, x: number, y: number) => { text(value, x, y, 24, ink, 600, "left", undefined, displayFace); }
  const line = (x0: number, y0: number, x1: number, y1: number, stroke = grid, width = 1) => {
    c.beginPath(); c.moveTo(x0, y0); c.lineTo(x1, y1); c.strokeStyle = stroke; c.lineWidth = width; c.stroke();
  };
  const circle = (x: number, y: number, r: number, stroke: string, width = 1, fill?: string) => {
    c.beginPath(); c.arc(x, y, r, 0, 2 * Math.PI);
    if (fill) { c.fillStyle = fill; c.fill(); }
    c.strokeStyle = stroke; c.lineWidth = width; c.stroke();
  };
  const rect = (x: number, y: number, w: number, h: number, fill: string) => {
    c.fillStyle = fill; c.fillRect(x, y, w, h);
  };
  const clip = (x: number, y: number, w: number, h: number) => {
    c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip();
  };
  return { c, light, accent, ink, label, grid, paper, plot, temp, dew, water, lift, high, descent, inflow, layers, humidityColors,
    temperature: temperatureScale(temperature), text, mono, heading, line, circle, rect, clip };
}
export type Drawing = ReturnType<typeof drawing>;
