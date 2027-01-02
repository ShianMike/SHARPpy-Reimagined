import { WINTER_LAYERS, type SoundingPlot, type WinterPlot } from "../../../types/soundingPlot";
import { displayFace, fmt, right, top, y, type Drawing } from "./drawing";

const tone = { clouds: "label", icing: "descent", melting: "lift", growth: "water" } as const;

/** Keep near-coincident crossings on separate columns, each tick at its own pressure. */
export function winterMarkers(d: Drawing, winter: WinterPlot, left: number, ground: number) {
  const levels = [
    ["PBL", winter.pblPressure, d.lift],
    ["FRZ", winter.freezingPressure, d.water],
    ["WB0", winter.wetZeroPressure, d.high],
  ] as const;
  for (const [i, [name, p, color]] of levels.entries()) {
    if (p === null) continue;
    const cy = y(p), x = left + 238 + i * 61;
    if (cy < top || cy > ground) continue;
    d.line(x - 20, cy, x + 20, cy, color, 1.8);
    d.line(x, cy, x, cy - 4, color, 2);
    d.text(name, x, cy - 15, 18, color, 630, "center", 44, displayFace);
  }
}

function track(d: Drawing, color: string, x: number, a: number, b: number) {
  const height = b - a;
  d.rect(x - 8, a, 16, height, color + "24");
  // Center the hatching within each layer, keeping both pressure caps clear.
  const rise = Math.min(6, height - 4);
  if (rise > 0) {
    const steps = Math.floor((height - 4 - rise) / 7);
    const first = (a + b - 7 * steps + rise) / 2;
    for (let i = 0; i <= steps; i++) {
      const h = first + 7 * i;
      d.line(x - 7, h, x + 7, h - rise, color, 1.8);
    }
  }
  for (const h of [a, b]) d.line(x - 11, h, x + 11, h, color, 2.2);
}

export function drawWinterLayers(d: Drawing, winter: WinterPlot, ground: number) {
  const tracks = WINTER_LAYERS.flatMap(([key, label], i) => {
    if (key === "growth") return []; // DGZ shares its bracket with Severe's HGZ.
    const spans = winter[key].map(([base, cap]) => ({ a: Math.max(top, y(cap)), b: Math.min(ground, y(base)) }))
      .filter(({ a, b }) => a < b);
    const highest = spans.at(-1);
    return highest ? [{ key, label, x: right - 139 + i * 55, spans, start: highest.a }] : [];
  });
  for (const { key, label, x, spans, start } of tracks) {
    const color = d[tone[key]];
    const row = Math.min(...tracks.filter(t => Math.abs(t.start - start) < 58).map(t => t.start));
    const cy = Math.max(top - 12, row - 20);
    d.text(label, x, cy, 19, color, 620, "center", 48, displayFace);
    if (start - cy > 25) d.line(x, cy + 12, x, start - 4, color + "80", 1);
    for (const { a, b } of spans) track(d, color, x, a, b);
  }
}

export function winterTable(d: Drawing, data: SoundingPlot) {
  const { text, line, ink, label, water, mono } = d;
  const w = data.winter, source = w?.source;
  line(28, 610, 932, 610);
  d.heading("Precipitation Type", 29, 645);
  const precipitation = w?.precipitation.replace(/\b[a-z]/g, letter => letter.toUpperCase());
  text(precipitation ?? "Unavailable", 932, 645, 24, water, 700, "right", 660);
  line(28, 673, 932, 673);
  text("Lowest Layer", 29, 702, 17, ink, 650);
  text("hPa", 269, 702, 15, label, 560, "right");
  text("m AGL", 422, 702, 15, label, 560, "right");
  const row = (i: number) => 741 + i * 40;
  for (const [i, [key, name]] of WINTER_LAYERS.entries()) {
    const layers = w?.[key], first = layers?.[0], cy = row(i);
    const color = first ? d[tone[key]] : label;
    text(name, 29, cy, 18, color, 650);
    if (layers && layers.length > 1) mono("+" + String(layers.length - 1), 135, cy, 15, color);
    mono(first ? fmt(first[0]) + "–" + fmt(first[1]) : "—", 269, cy, 17, ink, "right", 122);
    mono(first ? fmt(first[2]) + "–" + fmt(first[3]) : "—", 422, cy, 17, ink, "right", 140);
  }
  const column = (x: number, width: number, heading: string, values: [string, string][]) => {
    text(heading, x, 702, 17, ink, 650);
    for (const [i, [name, value]] of values.entries()) {
      text(name, x, row(i), 17, label, 510);
      mono(value, x + width, row(i), 17, ink, "right", width - 83);
    }
  };
  column(460, 202, "Precipitation Source", [
    ["Pressure", fmt(source?.[0], 0, " hPa")], ["Height", fmt(source?.[1], 0, " m AGL")],
    ["Temp", fmt(source?.[2], 1, " °C")], ["Wet Bulb", fmt(source?.[3], 1, " °C")],
  ]);
  column(700, 232, "Snow Growth", [
    ["DGZ RH", fmt(w?.growthRh, 0, "%")], ["DGZ Water", fmt(w?.growthPw, 3, " in")],
    ["DGZ Omega", fmt(w?.growthOmega, 1, " µbar/s")], ["Snow Ratio", fmt(w?.snowRatio, 1, " ∶ 1")],
  ]);
}
