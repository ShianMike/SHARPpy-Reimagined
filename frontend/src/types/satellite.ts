import catalog from "../../../rust/weather-core/resources/goes.json";

export type SatelliteBand = keyof typeof catalog.bands;
export type SatelliteRegion = keyof typeof catalog.regions;
export type SatelliteChannel = SatelliteBand | `${Exclude<SatelliteRegion, "conus">}:${SatelliteBand}`;

export const regions = catalog.regions;
export const bands = catalog.bands;
export const regionKeys = Object.keys(regions) as SatelliteRegion[];
const bandKeys = Object.keys(bands) as SatelliteBand[];

export function availableBands(area: SatelliteRegion): SatelliteBand[] {
  // Full-disk scans at 0.5 or 1 km exceed the backend's decode budget.
  return regions[area].sector === "CMIPC" ? bandKeys : bandKeys.filter((band) => bands[band].km === 2);
}

export function satelliteChannel(area: SatelliteRegion, band: SatelliteBand): SatelliteChannel {
  const id = availableBands(area).includes(band) ? band : "infrared";
  return area === "conus" ? id : `${area}:${id}`;
}

const selections = new Map<SatelliteChannel, { area: SatelliteRegion; band: SatelliteBand }>();
for (const area of regionKeys) {
  for (const band of availableBands(area)) selections.set(satelliteChannel(area, band), { area, band });
}

export function isSatelliteChannel(value: unknown): value is SatelliteChannel {
  return typeof value === "string" && selections.has(value as SatelliteChannel);
}

export function satelliteSelection(value: SatelliteChannel) {
  // Store hydration and the picker both admit only published area / band pairs.
  const selected = selections.get(value);
  if (selected === undefined) throw new Error(`Unsupported GOES selection: ${value}`);
  return selected;
}

export function satelliteTitle(channel: SatelliteChannel): string {
  const { area, band } = satelliteSelection(channel);
  return `${regions[area].satellite} · ${bands[band].name} · ${regions[area].name}`;
}

export function bandDescription(id: SatelliteBand): string {
  const { number } = bands[id];
  if (number <= 6) return "Brightness shows reflected sunlight. These bands need daylight.";
  if (number >= 8 && number <= 10) return "Colors show brightness temperature in the selected water vapor band.";
  return "Colors show brightness temperature. Cold cloud tops appear brighter.";
}
