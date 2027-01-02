import type { WinterPlot } from "./soundingPlot";

export interface ViewEdit { index: number; values: Record<string, number> }
export interface ViewField { key: string; label: string; value: number; original: number | null; unit: string; min: number; max: number }
export interface ViewPoint { id: string; label: string; x: number; y: number; values: ViewField[] }
export interface InspectionLevel {
  omega?: number | null;
  wetbulb?: number | null;
  vtmp?: number | null;
  humidity?: number | null;
  index: number; y: number; pressure: number; height: number | null;
  tmpc: number | null; dwpc: number | null; windDirection: number | null; windSpeed: number | null;
  hodograph: { x: number; y: number } | null;
}
export interface ViewOptions { chart?: string; panel?: string }
export type SoundingMode = "severe" | "winter";
export type ParcelColumns = "cape" | "levels";
export interface HodographOptions {
  readonly topPressure?: 200 | 150 | 100;
  readonly frame?: "fit" | "right" | "left" | "mean" | "origin";
  readonly vectors?: "all" | "movers" | "right" | "left" | "none";
}
export interface ViewRequest extends ViewOptions {
  mode?: SoundingMode;
  parcelColumns?: ParcelColumns;
  hodograph?: HodographOptions;
  reserveLocator?: boolean;
  timeIndex?: number;
  animationRange?: number;
  edits: ViewEdit[];
  drag?: { target: string; x: number; y: number };
}
export interface SoundingView {
  /** Slopes used to invert the Beta canvas transform for direct manipulation. */
  beta?: { matchedForecast: boolean; degreesPerX: number; knotsPerX: number; knotsPerY: number; winter?: WinterPlot | null };
  image: Blob;
  width: number;
  height: number;
  edits: ViewEdit[];
  points: ViewPoint[];
  inspection: { bounds: { left: number; top: number; right: number; bottom: number }; levels: InspectionLevel[] };
  /** Normalized native inset bounds and the resolved sounding location, when available. */
  locatorBounds?: { left: number; top: number; right: number; bottom: number; location?: string; position?: { latitude: number; longitude: number } };
  selection: Required<ViewOptions>;
  options: { key: keyof ViewOptions; label: string; choices: { key: string; label: string }[] }[];
}
