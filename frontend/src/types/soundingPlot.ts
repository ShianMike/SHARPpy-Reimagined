import type { RenderChoice } from "./soundings";

export type SoundingLayout = "classic" | "beta";
export type Reading = number | null;
export type Wind = readonly [number, number];
export type WindName = "right" | "left" | "mean" | "upshear" | "downshear";
export interface PlotLevel {
  index: number; pressure: number; height: Reading; tmpc: Reading; dwpc: Reading;
  /** Pressure velocity in µbar/s. Negative values indicate ascent. */
  omega: Reading;
  wetbulb: Reading; vtmp: Reading; humidity: Reading; wind: Wind | null; windDirection: Reading; windSpeed: Reading;
}
export interface PlotParcel {
  key: RenderChoice; cape: Reading; cin: Reading; lcl: Reading; lfc: Reading; el: Reading; li: Reading;
  ecape: Reading; cape3: Reading; cape6: Reading; mpl: Reading;
  lclPressure: Reading; lfcPressure: Reading; elPressure: Reading; mplPressure: Reading;
  /** Pressure, parcel virtual temperature, environment virtual temperature. */
  trace: readonly (readonly [number, number, Reading])[];
}
export type ThermalLayer = readonly [bottomPressure: number, topPressure: number, bottomAgl: number, topAgl: number];
export const WINTER_LAYERS = [
  ["clouds", "Cloud"], ["icing", "Icing"], ["melting", "Warm"], ["growth", "DGZ"],
] as const;
export const WINTER_READINGS = [
  "freezing", "wetZero", "growthRh", "growthRhi", "growthPw", "growthOmega", "growthDepth", "oprh", "snowRatio",
  "pblDepth", "pblLapse", "pblGust", "maxWind", "windChill", "squall", "inversion",
] as const;
export interface WinterPlot extends Record<(typeof WINTER_READINGS)[number], Reading> {
  precipitation: string;
  source: readonly [pressure: number, heightAgl: number, temperature: Reading, wetbulb: Reading] | null;
  growth: ThermalLayer[]; clouds: ThermalLayer[]; melting: ThermalLayer[]; icing: ThermalLayer[];
  freezingPressure: Reading; wetZeroPressure: Reading; pblPressure: Reading;
  pblWind: Wind | null; growthWind: Wind | null;
  pblMean: string | null; growthMean: string | null; wind10: string | null;
  /** Diagnostic criteria in Classic order. Missing inputs are unknown, not failed checks. */
  fog: (boolean | null)[]; drizzle: (boolean | null)[];
}
export const SEVERE_INDICES = [
  "hgzCape", "ncape", "ehi1", "ehi3", "vgp", "peskov", "mcs", "moshe", "largeHail", "lscp", "sweat",
  "nstp", "dcp", "sigSvr", "tei",
] as const;
export type HeightSample = readonly [kmAgl: number, first: Reading, second: Reading];
export interface SeverePlot extends Record<(typeof SEVERE_INDICES)[number], Reading> {
  /** Right and left movers, in signed percent and knots, respectively. */
  streamwise: HeightSample[];
  relative: HeightSample[];
  /** Theta and equivalent theta (K). */
  potential: HeightSample[];
  /** CIN and CAPE (J/kg) for a parcel started at each height. */
  stepwise: HeightSample[];
  shipRanges: readonly (readonly [label: string, edges: readonly [number, number, number, number]])[];
}
export const METRICS = [
  "pw", "dcape", "stp", "fixedStp", "scp", "ship", "shear1", "shear3", "shear6", "shear8", "shearEff", "srh1", "srh3",
  "esrh", "angle", "lowRh", "midRh", "mixing", "lapse03", "lapse36", "lapse85", "lapse75", "k", "tt", "convectiveF", "maximumF",
] as const;
export const FLOW = [
  "mean1", "mean3", "mean6", "mean8", "relative1", "relative3", "relative6", "relative8", "right", "left", "mean", "upshear", "downshear",
] as const;
export interface PlotStation { code: string; name: string; latitude: number; longitude: number }
export interface SoundingPlot {
  levels: PlotLevel[];
  original: Record<"tmpc" | "dwpc" | "u" | "v" | "storm", Reading[]>;
  parcels: PlotParcel[];
  severe: SeverePlot;
  hailZone: readonly [bottomPressure: number, topPressure: number] | null;
  heightMarks: readonly (readonly [kmAgl: number, pressure: number])[];
  inflow: ThermalLayer | null;
  /** Native winds in knots at the effective layer edges and 500 m AGL. */
  inflowWinds: readonly [base: Wind | null, cap: Wind | null, halfKm: Wind | null];
  downdraft: readonly (readonly [pressure: number, temperature: number] | null)[];
  maxLapse: readonly [bottomPressure: number, topPressure: number, rate: number] | null;
  grid: { pressure: number[]; dry: Reading[][]; moist: Reading[][]; mixing: Reading[][] };
  vectors: Record<WindName, Wind | null>;
  metrics: Record<(typeof METRICS)[number], Reading>;
  flow: Record<(typeof FLOW)[number], string | null>;
  station: PlotStation | null;
  hazard: string;
  watchType: string | null;
  winter: WinterPlot | null;
}
