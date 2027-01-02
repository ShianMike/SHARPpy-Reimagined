import type { ForecastModel } from "../../types/soundings";

const IFS_GRIDS: Readonly<Record<string, string>> = {
  "openmeteo-ecmwf-ifs025": "0.25°",
  "ecmwf-ifs-9km": "0.1°",
};

const ENSEMBLE_LABELS: Readonly<Record<string, string>> = {
  gefs: "GEFS",
  aigefs: "AIGEFS",
  "icon-eps": "ICON-EPS",
  "mogreps-g": "MOGREPS-G",
  pearp: "ARPEGE/PEARP",
  reps: "REPS",
  "icon-eu-eps": "ICON-EU-EPS",
  "icon-d2-eps": "ICON-D2-EPS",
  "mogreps-uk": "MOGREPS-UK",
  hgefs: "HGEFS",
  naefs: "NAEFS",
};

const ENSEMBLE_GRIDS: Readonly<Record<string, string>> = {
  gefs: "0.5°", aigefs: "0.25°", hgefs: "0.25°", naefs: "0.5°", pearp: "0.25°",
};

export function isEnsembleModel(key: string): boolean {
  return key === "refs" || key.startsWith("refs-m") || Object.hasOwn(ENSEMBLE_LABELS, key);
}

// The choices offered for new forecasts and soundings. Saved soundings can
// still resolve their underlying model through the complete backend catalog.
export const MODEL_LABELS: Readonly<Record<string, string>> = {
  hrrr: "HRRR",
  rap: "RAP",
  nam: "NAM",
  "nam-3km-conus": "NAM 3km CONUS",
  rdps: "RDPS",
  hrdps: "HRDPS",
  "nssl-mpas-htpo": "NSSL MPAS-HTPO",
  "nssl-mpas-rn": "NSSL MPAS-RN",
  "rrfs-a": "RRFS",
  "refs-m1": "REFSm1",
  "refs-m2": "REFSm2",
  "refs-m3": "REFSm3",
  "refs-m4": "REFSm4",
  "refs-m5": "REFSm5",
  "refs": "REFS Mean",
  ...ENSEMBLE_LABELS,
  gfs: "GFS",
  gdps: "GDPS",
  aigfs: "AIGFS",
  "openmeteo-icon-global": "ICON",
  ...Object.fromEntries(Object.entries(IFS_GRIDS).map(([key, spacing]) => [key, `ECMWF ${spacing}`])),
};

export function modelDisplay(model: ForecastModel): { name: string; grid: string | null; detail: string } {
  const angular = IFS_GRIDS[model.key];
  // Name and spacing have separate columns in the picker. The full IFS label
  // already includes its spacing everywhere else.
  if (angular !== undefined) return { name: "ECMWF", grid: angular, detail: model.domain };
  const grid = ENSEMBLE_GRIDS[model.key] ?? (model.gridSpacingKm === null ? null : `${String(model.gridSpacingKm)} km`);
  return { name: model.label, grid, detail: grid === null ? model.domain : `${model.domain} · ${grid}` };
}
