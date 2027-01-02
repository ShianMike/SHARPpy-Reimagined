import { RENDER_CHOICES, type ImageMode, type RenderChoice } from "../types/soundings";
import type { HodographOptions, ParcelColumns, SoundingMode, ViewOptions } from "../types/soundingView";

export type SoundingSection = "charts" | "hodograph" | "view";
type Sections = Record<SoundingSection, boolean>;

export interface SoundingPreferences {
  mode: SoundingMode;
  choice: RenderChoice;
  parcelColumns: ParcelColumns;
  chartOptions: ViewOptions;
  hodograph: HodographOptions | undefined;
  quality: ImageMode;
  editing: boolean;
  /** A fit target, or a fraction of actual pixels independent of display density. */
  zoom: "width" | "all" | "plot" | number;
  controlsTab: boolean;
  sidebarOpen: boolean;
  inspectSections: Sections;
  editSections: Sections;
}

export const DEFAULT_SOUNDING_PREFERENCES: SoundingPreferences = {
  mode: "severe", choice: "MU", parcelColumns: "cape", chartOptions: {}, hodograph: undefined,
  quality: "uhd", editing: false, zoom: "width", controlsTab: false, sidebarOpen: true,
  inspectSections: { charts: true, hodograph: true, view: true },
  editSections: { charts: false, hodograph: false, view: false },
};

// Keep source inputs, profile identifiers, edits and history out of the workspace.
export function soundingPreferences({
  mode, choice, parcelColumns, chartOptions, hodograph, quality, editing, zoom,
  controlsTab, sidebarOpen, inspectSections, editSections,
}: SoundingPreferences): SoundingPreferences {
  return { mode, choice, parcelColumns, chartOptions, hodograph, quality, editing, zoom,
    controlsTab, sidebarOpen, inspectSections, editSections };
}

function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : {};
}

function sections(value: unknown, defaults: Sections): Sections {
  const saved = record(value);
  return {
    charts: typeof saved.charts === "boolean" ? saved.charts : defaults.charts,
    hodograph: typeof saved.hodograph === "boolean" ? saved.hodograph : defaults.hodograph,
    view: typeof saved.view === "boolean" ? saved.view : defaults.view,
  };
}

export function parseSoundingPreferences(value: unknown): SoundingPreferences {
  const saved = record(value);
  const defaults = DEFAULT_SOUNDING_PREFERENCES;
  const hodo = record(saved.hodograph);
  const topPressure = ([100, 150, 200] as const).find(p => p === hodo.topPressure);
  const frame = (["fit", "right", "left", "mean", "origin"] as const).find(item => item === hodo.frame);
  const vectors = (["all", "movers", "right", "left", "none"] as const).find(item => item === hodo.vectors);
  const { chart, panel } = record(saved.chartOptions);
  const { zoom } = saved;
  return {
    mode: saved.mode === "winter" ? "winter" : defaults.mode,
    choice: RENDER_CHOICES.find(item => item === saved.choice) ?? defaults.choice,
    parcelColumns: saved.parcelColumns === "levels" ? "levels" : defaults.parcelColumns,
    chartOptions: {
      ...(typeof chart === "string" && ["streamwiseness", "srw", "theta", "cape"].includes(chart) && { chart }),
      ...(typeof panel === "string" && ["STP STATS", "COND STP", "WINTER", "FIRE", "SHIP", "VROT", "HEIGHT CHARTS"].includes(panel) && { panel }),
    },
    // An omitted vector selection follows the mode (Severe or Winter).
    hodograph: topPressure || frame || vectors ? {
      ...(topPressure && { topPressure }), ...(frame && { frame }), ...(vectors && { vectors }),
    } : undefined,
    quality: saved.quality === "hd" ? "hd" : defaults.quality,
    editing: saved.editing === true,
    zoom: zoom === "all" || zoom === "plot" || (typeof zoom === "number" && zoom > 0 && zoom <= 2) ? zoom : defaults.zoom,
    controlsTab: saved.controlsTab === true,
    sidebarOpen: saved.sidebarOpen !== false,
    inspectSections: sections(saved.inspectSections, defaults.inspectSections),
    editSections: sections(saved.editSections, defaults.editSections),
  };
}
