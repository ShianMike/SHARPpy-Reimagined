import { RENDER_CHOICES } from "../../types/soundings";
import { METRICS, FLOW, SEVERE_INDICES, WINTER_READINGS } from "../../types/soundingPlot";
import type { PlotParcel, PlotLevel, Reading, SoundingPlot, ThermalLayer, Wind, WinterPlot } from "../../types/soundingPlot";
import { at, ContractError, expectArray, expectBoolean, expectFiniteNumber, expectInteger, expectObject, expectOneOf, expectString, type JsonObject } from "./guards";

const number = (item: unknown, path: string) => expectFiniteNumber(item, path);
const reading = (item: unknown, path: string): Reading => item === null ? null : number(item, path);
const pressure = (item: unknown, path: string) => expectFiniteNumber(item, path, { min: Number.MIN_VALUE });
const label = (item: unknown, path: string) => expectString(item, path, { minLength: 1, maxLength: 100 });

function fields<K extends string, T>(obj: JsonObject, path: string, keys: readonly K[], parse: (item: unknown, name: string) => T): Record<K, T> {
  const result = {} as Record<K, T>;
  for (const key of keys) result[key] = parse(obj[key], at(path, key));
  return result;
}

function series(length: number) {
  return (item: unknown, path: string) => {
    const values = expectArray(item, path, reading);
    if (values.length !== length) throw new ContractError(path, `expected ${String(length)} values`);
    return values;
  };
}

function parseParcel(item: unknown, path: string): PlotParcel {
  const obj = expectObject(item, path);
  return {
    key: expectOneOf(obj.key, at(path, "key"), RENDER_CHOICES),
    ...fields(obj, path, ["cape", "cin", "lcl", "lfc", "el", "li", "ecape", "cape3", "cape6", "mpl", "lclPressure", "lfcPressure", "elPressure", "mplPressure"], reading),
    trace: expectArray(obj.trace, at(path, "trace"), (value, name) => {
      if (!Array.isArray(value) || value.length !== 3) throw new ContractError(name, "expected a parcel sample");
      return [pressure(value[0], name), number(value[1], name), reading(value[2], name)] as const;
    }),
  };
}

function layerBounds(item: unknown[], path: string) {
  const bottom = pressure(item[0], path), top = pressure(item[1], path);
  if (top >= bottom) throw new ContractError(path, "expected decreasing pressure");
  return [bottom, top] as const;
}

function hailZone(item: unknown): SoundingPlot["hailZone"] {
  if (item === null) return null;
  if (!Array.isArray(item) || item.length !== 2) throw new ContractError("hailZone", "expected both pressure bounds");
  return layerBounds(item, "hailZone");
}

function maxLapse(item: unknown): SoundingPlot["maxLapse"] {
  if (item === null) return null;
  if (!Array.isArray(item) || item.length !== 3) throw new ContractError("maxLapse", "expected bounds and rate");
  return [...layerBounds(item, "maxLapse"), number(item[2], "maxLapse.rate")];
}

function layer(value: unknown, path: string): ThermalLayer {
  if (!Array.isArray(value) || value.length !== 4) throw new ContractError(path, "expected layer pressures and heights");
  return [...layerBounds(value, path), number(value[2], path), number(value[3], path)];
}

function precipitationSource(value: unknown): WinterPlot["source"] {
  if (value === null) return null;
  if (!Array.isArray(value) || value.length !== 4) throw new ContractError("winter.source", "expected a source level");
  return [pressure(value[0], "winter.source.pressure"), number(value[1], "winter.source.height"),
    reading(value[2], "winter.source.temperature"), reading(value[3], "winter.source.wetbulb")];
}

function criteria(value: unknown, path: string, count: number) {
  const checks = expectArray(value, path, (item, key) => item === null ? null : expectBoolean(item, key));
  if (checks.length !== count) throw new ContractError(path, `expected ${String(count)} criteria`);
  return checks;
}

function inflow(value: unknown): ThermalLayer | null {
  if (value === null) return null;
  const bounds = layer(value, "inflow");
  if (bounds[2] < 0 || bounds[3] <= bounds[2]) throw new ContractError("inflow", "expected increasing heights above ground");
  return bounds;
}

function wind(value: unknown, path: string): Wind | null {
  if (value === null) return null;
  if (!Array.isArray(value) || value.length !== 2) throw new ContractError(path, "expected wind components");
  return [number(value[0], path), number(value[1], path)];
}

function parseHailRange(item: unknown, path: string) {
  if (!Array.isArray(item) || item.length !== 2 || !Array.isArray(item[1]) || item[1].length !== 4) {
    throw new ContractError(path, "expected hail category, whiskers and box edges");
  }
  const [a, b, c, d] = item[1] as unknown[];
  const edges = [number(a, path), number(b, path), number(c, path), number(d, path)] as const;
  if (edges.some((v, i) => v < (edges[i - 1] ?? 0))) throw new ContractError(path, "expected ordered edges");
  return [label(item[0], path), edges] as const;
}

function severeProfiles(input: unknown): SoundingPlot["severe"] {
  const obj = expectObject(input, "severe");
  const samples = (key: string, top: number, step: number, range: { min?: number; max?: number } = {}) => {
    const path = at("severe", key);
    let previous = -1;
    return expectArray(obj[key], path, (row, location) => {
      if (!Array.isArray(row) || row.length !== 3) throw new ContractError(location, "expected height and two readings");
      const km = expectFiniteNumber(row[0], location, { min: 0, max: top });
      if (km <= previous || (previous >= 0 && km - previous < step - 1e-6)) {
        throw new ContractError(location, "expected increasing heights");
      }
      previous = km;
      const value = (v: unknown) => v === null ? null : expectFiniteNumber(v, location, range);
      return [km, value(row[1]), value(row[2])] as const;
    });
  };
  const ranges = expectArray(obj.shipRanges, "severe.shipRanges", parseHailRange);
  if (ranges.length !== 2) throw new ContractError("severe.shipRanges", "expected two hail size groups");
  return {
    ...fields(obj, "severe", SEVERE_INDICES, reading),
    streamwise: samples("streamwise", 6, 0.1, { min: -100, max: 100 }),
    relative: samples("relative", 12, 0.25, { min: 0 }),
    potential: samples("potential", 12, 0.25, { min: 0 }),
    stepwise: samples("stepwise", 4, 0.25),
    shipRanges: ranges,
  };
}

export function parseSoundingPlot(input: unknown): SoundingPlot {
  const obj = expectObject(expectObject(input, "plot").profile, "profile");
  const columns = expectObject(obj.columns, "columns");
  const pressures = expectArray(columns.pres, "columns.pres", reading);
  const length = pressures.length;
  if (!length || length > 10001) throw new ContractError("columns.pres", "expected 1–10001 levels");
  const start = expectInteger(obj.surface, "surface", { min: 0, max: length - 1 });
  const col = fields(columns, "columns", ["hght", "tmpc", "dwpc", "u", "v", "wdir", "wspd", "wetbulb", "vtmp", "relh", "omega"], series(length));
  const levels: PlotLevel[] = [];
  for (let i = start; i < length; i++) {
    const p = pressures[i];
    if (p == null || p <= 0) continue;
    const u = col.u[i], v = col.v[i];
    levels.push({ index: i, pressure: p, height: col.hght[i] ?? null, tmpc: col.tmpc[i] ?? null, dwpc: col.dwpc[i] ?? null,
      omega: col.omega[i] ?? null, wetbulb: col.wetbulb[i] ?? null, vtmp: col.vtmp[i] ?? null,
      humidity: col.relh[i] ?? null, wind: u == null || v == null ? null : [u, v],
      windDirection: col.wdir[i] ?? null, windSpeed: col.wspd[i] ?? null });
  }
  if (levels[0]?.index !== start) throw new ContractError("surface", "missing surface pressure");
  const original = expectObject(obj.original, "original");
  const grid = expectObject(obj.grid, "grid");
  const axis = expectArray(grid.pressure, "grid.pressure", pressure);
  const station = obj.station === null ? null : expectObject(obj.station, "station");
  const winter = obj.winter === null ? null : expectObject(obj.winter, "winter");
  const parcels = expectArray(obj.parcels, "parcels", parseParcel);
  const endpoints = obj.inflowWinds;
  if (!Array.isArray(endpoints) || endpoints.length !== 3) throw new ContractError("inflowWinds", "expected three wind samples");
  if (parcels.length !== RENDER_CHOICES.length || new Set(parcels.map(row => row.key)).size !== parcels.length) {
    throw new ContractError("parcels", "expected one row per parcel");
  }
  return {
    hailZone: hailZone(obj.hailZone), maxLapse: maxLapse(obj.maxLapse),
    inflow: inflow(obj.inflow),
    inflowWinds: [wind(endpoints[0], "inflowWinds.base"), wind(endpoints[1], "inflowWinds.cap"), wind(endpoints[2], "inflowWinds.halfKm")],
    downdraft: expectArray(obj.downdraft, "downdraft", (value, path) => {
      if (value === null) return null;
      if (!Array.isArray(value) || value.length !== 2) throw new ContractError(path, "expected pressure and temperature");
      return [pressure(value[0], path), number(value[1], path)] as const;
    }),
    heightMarks: expectArray(obj.heightMarks, "heightMarks", (value, path) => {
      if (!Array.isArray(value) || value.length !== 2) throw new ContractError(path, "expected height and pressure");
      return [expectInteger(value[0], path, { min: 1 }), pressure(value[1], path)] as const;
    }),
    watchType: obj.watchType === null ? null : label(obj.watchType, "watchType"),
    levels, parcels, hazard: label(obj.hazard, "hazard"),
    severe: severeProfiles(obj.severe),
    original: { ...fields(original, "original", ["tmpc", "dwpc", "u", "v"], series(length)), storm: series(4)(original.storm, "original.storm") },
    grid: { pressure: axis, ...fields(grid, "grid", ["dry", "moist", "mixing"], (value, path) => expectArray(value, path, series(axis.length))) },
    vectors: fields(expectObject(obj.vectors, "vectors"), "vectors", ["right", "left", "mean", "upshear", "downshear"], wind),
    metrics: fields(expectObject(obj.metrics, "metrics"), "metrics", METRICS, reading),
    flow: fields(expectObject(obj.flow, "flow"), "flow", FLOW, (value, path) => value === null ? null : label(value, path)),
    station: station === null ? null : {
      name: label(station.name, "station.name"), code: label(station.code, "station.code"),
      latitude: expectFiniteNumber(station.latitude, "station.latitude", { min: -90, max: 90 }),
      longitude: expectFiniteNumber(station.longitude, "station.longitude", { min: -180, max: 180 }),
    },
    winter: winter === null ? null : {
      precipitation: label(winter.precipitation, "winter.precipitation"),
      source: precipitationSource(winter.source),
      ...fields(winter, "winter", ["growth", "clouds", "melting", "icing"], (value, path) => expectArray(value, path, layer)),
      ...fields(winter, "winter", WINTER_READINGS, reading),
      ...fields(winter, "winter", ["freezingPressure", "wetZeroPressure", "pblPressure"], (v, key) => v === null ? null : pressure(v, key)),
      ...fields(winter, "winter", ["pblWind", "growthWind"], wind),
      ...fields(winter, "winter", ["wind10", "pblMean", "growthMean"], (v, key) => v === null ? null : label(v, key)),
      fog: criteria(winter.fog, "winter.fog", 4), drizzle: criteria(winter.drizzle, "winter.drizzle", 5),
    },
  };
}
