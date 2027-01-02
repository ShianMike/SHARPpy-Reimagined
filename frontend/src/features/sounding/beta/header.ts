import { formatCoordinates } from "../../../stations/stationFormat";
import type { SoundingPlot } from "../../../types/soundingPlot";
import { displayFace, fmt, W, type Drawing } from "./drawing";
import type { SheetOptions } from "./sheet";

/** The landing page's halftone and sweep stay in the masthead, outside both plots. */
function masthead(d: Drawing) {
  const { c, ink, line, clip } = d;
  clip(0, 0, W, 86);
  const dots = new Path2D();
  for (let x = 1364; x < W; x += 5) {
    const offset = x - 1594;
    const middle = 64 - offset * 0.36 + Math.sin(offset / 37) * 16;
    for (let y = 0; y < 86; y += 5) {
      const spread = (y - middle) / 41;
      const radius = 1.95 * Math.exp(-spread * spread - (offset / 108) ** 2);
      if (radius < 0.22) continue;
      dots.moveTo(x + radius, y); dots.arc(x, y, radius, 0, 2 * Math.PI);
    }
  }
  c.fillStyle = d.light ? d.water + "55" : ink + "66"; c.fill(dots);
  c.globalAlpha = d.light ? 0.1 : 0.13;
  for (let radius = 92; radius < 545; radius += 51) d.circle(1854, 146, radius, ink);
  c.globalAlpha = 1;
  const sweep = c.createLinearGradient(1654, 0, 1622, 67);
  const beam = d.light ? d.accent : ink;
  sweep.addColorStop(0, beam + "29"); sweep.addColorStop(1, beam + "00");
  c.beginPath(); c.moveTo(1757, 86); c.lineTo(1617, 0); c.lineTo(1446, 0); c.closePath();
  c.fillStyle = sweep; c.fill();
  line(1617, 0, 1757, 86, beam + "46");
  c.restore();
}

function wordmark(d: Drawing) {
  const { c, ink, accent, text, label, mono } = d;
  c.save(); c.translate(1767, 17); c.scale(1.3, 1.3);
  c.save(); c.translate(20, 20); c.rotate(-34 * Math.PI / 180); c.setLineDash([35, 8, 33, 14.48]);
  d.circle(0, 0, 14.4, ink, 2.2); c.restore();
  c.strokeStyle = accent; c.lineWidth = 2.6;
  c.stroke(new Path2D("M10.7 29.6c4.5-2.4 5.8-5 3.9-7.3-1.8-2.2-.4-4.4 3.3-5.3 4.3-1.1 5.2-3.5 3.7-5.9-.8-1.4 1.4-2.6 7-3.8"));
  c.restore();
  text("SHARPpy", 1830, 33, 25, ink, 700);
  text("Reimagined", 1830, 57, 17, label, 600);
  mono("Beta", 2016, 44, 16, d.accent);
}

export function header(d: Drawing, data: SoundingPlot, { summary, view }: SheetOptions) {
  const { c, text, line, mono, label, ink, accent } = d;
  const when = summary.times?.[view.timeIndex ?? 0] ?? summary.validTime;
  const s = data.levels[0];
  if (!s) throw new Error("This profile has no surface reading.");
  const site = summary.kind === "file" ? data.station : null;
  const point = summary.kind === "file" && summary.model && summary.latitude != null && summary.longitude != null
    ? formatCoordinates({ latitude: summary.latitude, longitude: summary.longitude }) : null;
  const station = summary.stationName || point || site?.name || summary.location || summary.title;
  const date = when ? new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }).format(new Date(when)) : "Undated";
  const code = summary.model ?? summary.stationId ?? site?.code;
  masthead(d);
  let start = 31;
  if (code && code !== station) {
    text(code, start, 42, 49, ink, 600, "left", 236, displayFace);
    const end = start + Math.min(236, c.measureText(code).width);
    d.circle(end + 8, 57, 4.1, accent, 1, accent);
    start = end + 36;
  }
  text(station, start, 31, 27, ink, 700, "left", 645 - start);
  const source = summary.providerName !== code ? summary.providerName : null;
  text([source, fmt(s.pressure, 0, " hPa"), fmt(s.height, 0, " m MSL")].filter(Boolean).join("    "), start, 61, 17, label, 500, "left", 645 - start);
  if (summary.runTime) {
    text("Run", 689, 42, 18, label);
    mono(summary.runTime.slice(5, 10) + " " + summary.runTime.slice(11, 13) + "Z", 743, 42, 21, ink, "left");
    if (summary.forecastHour != null) mono("F" + String(summary.forecastHour).padStart(3, "0"), 881, 42, 21, accent, "left");
  }
  text("Valid", 1045, 42, 18, label);
  text(date, 1111, 42, 22, label, 500);
  mono(when ? when.slice(11, 16) + " UTC" : "Profile " + String((view.timeIndex ?? 0) + 1), 1251, 42, 22, ink, "left");
  if (view.edits.length) text("Edited", 1416, 42, 19, accent, 700);
  wordmark(d);
  line(31, 86, W - 31, 86, d.light ? label : d.grid);
  if (d.light && start > 31) line(31, 86, start - 24, 86, accent, 3);
}
