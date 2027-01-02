import { convertUnit } from "../../../lib/displayUnits";
import type { PlotParcel, SoundingPlot, WinterPlot } from "../../../types/soundingPlot";
import type { RenderChoice } from "../../../types/soundings";
import { fmt, winterHeight, W, type Drawing } from "./drawing";

function lines(d: Drawing, x: number, y: number, width: number, rows: readonly (readonly [string, string])[], gap: number) {
  for (const [i, [label, value]] of rows.entries()) {
    // IBM Plex Mono at 18 px advances 10.8 px per character.
    const valueWidth = Math.min(width * 0.62, value.length * 11);
    d.text(label, x, y + i * gap, 17, d.label, 510, "left", width - valueWidth - 10);
    d.mono(value, x + width, y + i * gap, 18, d.ink, "right", valueWidth);
  }
}

export function windTable(d: Drawing, data: SoundingPlot, winter: boolean) {
  const { text, line, ink, label, temperature } = d;
  const m = data.metrics, wind = data.flow;
  const s = data.levels[0];
  const surface = s?.windSpeed === 0 ? "Calm" : s?.windDirection == null || s.windSpeed === null ? "—" :
    fmt(s.windDirection, 0, "°") + " / " + fmt(s.windSpeed, s.windSpeed < 1 ? 1 : 0, " kt");
  const unstable = winter ? data.parcels.find(row => row.key === "MU") : undefined;
  d.heading(unstable ? "Most Unstable Parcel" : "Surface", 504, 129);
  line(504, 151, 932, 151);
  lines(d, 504, 182, 428, unstable ? [
    ["CAPE", fmt(unstable.cape, 0, " J/kg")], ["CIN", fmt(unstable.cin, 0, " J/kg")],
    ["LCL", fmt(unstable.lcl, 0, " m AGL")], ["Lifted Index", fmt(unstable.li, 1, " °C")],
  ] : [
    ["Temperature", temperature.absolute(s?.tmpc)], ["Dewpoint", temperature.absolute(s?.dwpc)],
    ["Wet Bulb", fmt(s?.wetbulb, 1, " °C")], ["Relative Humidity", fmt(s?.humidity, 0, "%")],
  ], 39);
  d.mono("Sfc " + surface, 932, 340, 15, ink, "right", 159);
  line(504, 360, 932, 360);
  const cols = [
    ["Layer", "AGL"], ["Shear", "kt"], ["SRH", "m²/s²"], ["Mean", "° / kt"], ["SR Wind", "° / kt"],
  ] as const;
  const positions = [504, 659, 737, 834, 932];
  for (const [i, [key, unit]] of cols.entries()) {
    const x = positions[i] ?? 0, align = i === 0 ? "left" : "right";
    text(key, x, 388, 17, ink, 650, align);
    text(unit, x, 409, 14, label, 530, align);
  }
  const rows = [
    ["0–1 km", fmt(m.shear1), fmt(m.srh1), wind.mean1, wind.relative1],
    ["0–3 km", fmt(m.shear3), fmt(m.srh3), wind.mean3, wind.relative3],
    ["0–6 km", fmt(m.shear6), null, wind.mean6, wind.relative6],
    ["0–8 km", fmt(m.shear8), null, wind.mean8, wind.relative8],
  ] as const;
  for (const [i, row] of rows.entries()) {
    for (const [j, value] of row.entries()) {
      d.mono(value ?? "—", positions[j] ?? 0, 441 + i * 33, 17, j ? ink : label, j ? "right" : "left");
    }
  }
  line(504, 563, 932, 563);
  text("Eff. Shear", 504, 585, 15, label);
  text(fmt(m.shearEff, 0, " kt"), 640, 585, 17, ink, 650, "right");
  text("ESRH", 662, 585, 15, label);
  text(fmt(m.esrh), 759, 585, 17, ink, 650, "right");
  text("Critical Angle", 782, 585, 15, label);
  text(fmt(m.angle, 0, "°"), 932, 585, 17, ink, 650, "right");
}

export function parcelTable(d: Drawing, rows: PlotParcel[], choice: RenderChoice) {
  const { text, line, label, ink, accent } = d;
  line(28, 610, 932, 610);
  const cols = [
    ["cape", "CAPE", "J/kg"], ["cin", "CIN", "J/kg"], ["ecape", "ECAPE", "J/kg"],
    ["cape3", "3CAPE", "J/kg"], ["cape6", "6CAPE", "J/kg"], ["lcl", "LCL", "m AGL"],
    ["lfc", "LFC", "m AGL"], ["el", "EL", "m AGL"], ["mpl", "MPL", "m AGL"], ["li", "LI", "°C"],
  ] as const;
  d.heading("Parcel", 39, 646);
  if (d.light) line(28, 674, 932, 674, d.grid + "b3");
  cols.forEach(([,name,unit], i) => {
    const cx = 182 + 82 * i;
    text(name, cx, 636, 16, ink, 650, "right");
    text(unit, cx, 658, 14, label, 500, "right");
  });
  for (const [i, row] of rows.entries()) {
    const cy = 694 + i * 43;
    const selected = row.key === choice;
    if (selected && d.light) line(22, cy, 29, cy, accent, 3);
    text(row.key, 39, cy, 18, selected ? accent : label, 700);
    cols.forEach(([name], j) => {
      const value = fmt(row[name]);
      d.mono(value, 182 + 82 * j, cy, 18, selected ? accent : ink, "right", 76);
    });
  }
}

// Display the analyzed Classic watch type separately from SharpTab. Neither
// value represents an issued watch or warning.
const watchNames = new Map<string, [string, "high" | "temp" | "lift" | "water" | "ink"]>([
  ["PDS TOR", ["PDS Tornado", "high"]],
  ["TOR", ["Tornado", "temp"]],
  ["MRGL TOR", ["Marginal Tornado", "temp"]],
  ["SVR", ["Severe Thunderstorm", "lift"]],
  ["MRGL SVR", ["Marginal Severe", "lift"]],
  ["FLASH FLOOD", ["Flash Flood", "water"]],
  ["BLIZZARD", ["Blizzard", "water"]],
  ["EXCESSIVE HEAT", ["Excessive Heat", "temp"]],
  ["NONE", ["None", "ink"]],
]);

export function drawHazard(d: Drawing, data: SoundingPlot, winter: boolean) {
  const x = winter ? 1734 : 546, y = winter ? 957 : 1129;
  const width = winter ? 282 : 220;
  const right = winter ? 2016 : 1022;
  const hazard = data.hazard.replace(/\b[a-z]/g, letter => letter.toUpperCase());
  d.heading("Possible Hazard", x, y);
  d.text(data.watchType ? "Classic · RM" : "SharpTab", right, y, 15, d.label, 530, "right");
  if (data.watchType) {
    const [title, tone] = watchNames.get(data.watchType) ?? [data.watchType, "ink"];
    d.text(title, x, y + 36, 27, d[tone], 710, "left", width);
    d.text("SharpTab", x, y + 69, 17, d.label, 510);
    d.text(hazard, x + width, y + 69, 18, d.ink, 600, "right", width - 86);
  } else {
    d.text(hazard, x, y + 42, 26, d.ink, 690, "left", width);
  }
  lines(d, right - width, winter ? 1058 : y + 36, width, [
    ["Freezing", fmt(data.winter?.freezing, 0, " m")], ["Wet-Bulb Zero", fmt(data.winter?.wetZero, 0, " m")],
  ], 32);
}

function checks(values: WinterPlot["fog"] | undefined) {
  if (!values) return "—";
  const met = values.filter(Boolean).length;
  const missing = values.filter(item => item === null).length;
  if (missing === values.length) return "—";
  return missing ? `${String(met)} met · ${String(missing)} N/A` : `${String(met)}/${String(values.length)} met`;
}

function winterFooter(data: SoundingPlot, temperature: Drawing["temperature"], block: (x: number, title: string, unit: string, rows: [string, string][]) => void) {
  const w = data.winter, surface = data.levels[0];
  block(34, "Surface", "", [
    ["Temperature", temperature.absolute(surface?.tmpc)], ["Dewpoint", temperature.absolute(surface?.dwpc)],
    ["Wet Bulb", fmt(surface?.wetbulb, 1, " °C")], ["Wind Chill", fmt(w?.windChill, 1, " °C")],
  ]);
  block(374, "Boundary Layer", "", [
    ["Depth", fmt(w?.pblDepth, 0, " m")], ["Lapse Rate", fmt(w?.pblLapse, 1, " °C/km")],
    ["Peak Wind", fmt(w?.pblGust, 0, " kt")], ["Snow Squall Index", fmt(w?.squall, 2)],
  ]);
  block(714, "Ground-Relative Wind", "° / kt", [
    ["10 m · Interpolated", w?.wind10 ?? "—"], ["PBL Mean", w?.pblMean ?? "—"],
    ["DGZ Mean", w?.growthMean ?? "—"], ["0–2 km Max", fmt(w?.maxWind, 0, " kt")],
  ]);
  block(1054, "Moisture", "", [
    ["Column PW", fmt(data.metrics.pw, 2, " in")], ["DGZ Depth", fmt(w?.growthDepth, 0, " m")],
    ["DGZ RH over Ice", fmt(w?.growthRhi, 0, "%")], ["OPRH", fmt(w?.oprh, 3)],
  ]);
  block(1394, "Freezing Checks", "", [
    ["Surface RH", fmt(surface?.humidity, 0, "%")], ["Inversion", fmt(w?.inversion, 1, " °C")],
    ["Fog", checks(w?.fog)], ["Drizzle", checks(w?.drizzle)],
  ]);
}

export function lowerTable(d: Drawing, data: SoundingPlot, winter: boolean) {
  const { line, text, label, temperature } = d;
  const width = winter ? 282 : 220;
  const starts = winter ? [34, 374, 714, 1054, 1394, 1734] : [34, 290, 546, 802];
  if (d.light && winter) d.rect(0, 924, W, winterHeight - 924, d.inflow + "09");
  line(31, 924, 2016, 924, d.light ? label : d.grid);
  for (const start of starts) {
    if (d.light && start > 34) {
      const x = start - (winter ? 29 : 18);
      line(x, 949, x, winter ? 1099 : 1078, d.grid + "ad");
    }
    line(start, 920, start, 928, d.accent, 1.8);
    for (let i = 1; i <= width / 10; i++) {
      const x = start + 10 * i;
      line(x, 924, x, 924 - (i % 5 === 0 ? 5 : 2), d.grid);
    }
  }
  const block = (x: number, title: string, unit: string, rows: [string,string][]) => {
    d.heading(title, x, 957);
    text(unit, x + width, 957, 15, label, 530, "right");
    lines(d, x, winter ? 994 : 987, width, rows, winter ? 32 : 30);
  };
  if (winter) {
    winterFooter(data, temperature, block);
  } else {
    const m = data.metrics, f = data.flow;
    block(34, "Moisture", "", [
      ["PW", fmt(m.pw, 2, " in")], ["Mean Mix Ratio", fmt(m.mixing, 1, " g/kg")],
      ["Low RH", fmt(m.lowRh, 0, "%")], ["Mid RH", fmt(m.midRh, 0, "%")],
    ]);
    block(290, "Lapse Rates", "°C/km", [
      ["0–3 km", fmt(m.lapse03, 1)], ["3–6 km", fmt(m.lapse36, 1)],
      ["850–500 hPa", fmt(m.lapse85, 1)], ["700–500 hPa", fmt(m.lapse75, 1)],
    ]);
    block(546, "Stability", "", [
      ["DCAPE", fmt(m.dcape, 0, " J/kg")], ["K Index", fmt(m.k)],
      ["Total Totals", fmt(m.tt)], ["Convective T", fmt(m.convectiveF == null ? null : convertUnit(m.convectiveF, "°F", "°C"), 0, " °C")],
    ]);
    block(802, "Storm Motion", "° / kt", [
      ["Right Mover", f.right ?? "—"], ["Left Mover", f.left ?? "—"],
      ["Upshear", f.upshear ?? "—"], ["Downshear", f.downshear ?? "—"],
    ]);
    line(34, 1100, 1022, 1100);
    line(546, 1221, 1022, 1221);
    compositeTable(d, data);
  }
  drawHazard(d, data, winter);
}

function compositeTable(d: Drawing, { metrics: m, severe: s }: SoundingPlot) {
  d.heading("Composites & Indices", 34, 1129);
  d.text("RM", 510, 1129, 15, d.label, 530, "right");
  lines(d, 34, 1163, 220, [
    ["STP Effective", fmt(m.stp, 1)], ["STP Fixed", fmt(m.fixedStp, 1)], ["SCP", fmt(m.scp, 1)],
    ["EHI 0–1 km", fmt(s.ehi1, 1)], ["EHI 0–3 km", fmt(s.ehi3, 1)], ["NSTP", fmt(s.nstp, 1)],
    ["VGP", fmt(s.vgp, 2)], ["LSCP", fmt(s.lscp, 1)], ["Peskov Index", fmt(s.peskov, 1)],
  ], 30);
  lines(d, 290, 1163, 220, [
    ["SHIP", fmt(m.ship, 1)], ["LRGHAIL", fmt(s.largeHail, 1)], ["MOSHE", fmt(s.moshe, 1)],
    ["SWEAT", fmt(s.sweat)], ["MCS Index", fmt(s.mcs, 1)], ["DCP", fmt(s.dcp, 1)],
    ["SigSvr", fmt(s.sigSvr, 0, " m³/s³")], ["TEI", fmt(s.tei, 0, " K")], ["NCAPE", fmt(s.ncape, 2, " J/kg/m")],
  ], 30);
}
