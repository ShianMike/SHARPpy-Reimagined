// The parser for contour-line geometry (DESIGN-contracts C8): strict keys,
// bounded counts, and every point on the globe.

import type { ContourPath, PressureCenter, ThicknessContours } from "../../types/contours";
import type { ContourLines, WindBarbGrid } from "../../types/map";
import { decodePackedGrid } from "./packedGrid";
import { parseBounds } from "./soundings";
import {
  ContractError,
  assertArray,
  at,
  expectArray,
  expectExactKeys,
  expectFiniteNumber,
  expectInteger,
  expectNullable,
  expectObject,
  expectOneOf,
  expectString,
  expectTimestamp,
} from "./guards";

const MAX_SEGMENTS = 100_000;
const MAX_PATH_POINTS = 200_000;
const MAX_CONTOUR_LABELS = 256;
const MAX_PRESSURE_LABELS = 2_048;
/** Pressure centers are few by nature; a frame with more is not a level set. */
const MAX_CENTERS = 64;

function parseWindGrid(value: unknown, path: string): WindBarbGrid {
  const obj = expectObject(value, path);
  expectExactKeys(obj, path, ["width", "height", "bounds", "dataBase64"]);
  const width = expectInteger(obj.width, at(path, "width"), { min: 1, max: 4096 });
  const height = expectInteger(obj.height, at(path, "height"), { min: 1, max: 4096 });
  const count = width * height;
  if (count > 8_000_000) throw new ContractError(path, "wind grid is too large");
  const encoded = expectString(obj.dataBase64, at(path, "dataBase64"), { maxLength: Math.ceil(count * 2 / 3) * 4 });
  let data: ReturnType<typeof decodePackedGrid>;
  try {
    data = decodePackedGrid(encoded, count, { max: 359, mask: 511, missing: 65535 });
  } catch {
    throw new ContractError(path, "wind grid is not base64");
  }
  if (data === "size") throw new ContractError(path, "wind grid has the wrong byte count");
  if (data === "value") throw new ContractError(path, "wind direction is invalid");
  const bounds = parseBounds(obj.bounds, at(path, "bounds"));
  if (bounds.east <= bounds.west || bounds.north <= bounds.south) throw new ContractError(path, "wind bounds are empty");
  return { width, height, bounds, data };
}

const longitude = { min: -180, max: 180 };
const latitude = { min: -90, max: 90 };

function diagnosePoint(value: unknown, pointPath: string): readonly [number, number] {
  if (!Array.isArray(value) || value.length !== 2) {
    throw new ContractError(pointPath, "expected a [lon, lat] pair");
  }
  return [
    expectFiniteNumber(value[0], at(pointPath, 0), longitude),
    expectFiniteNumber(value[1], at(pointPath, 1), latitude),
  ];
}

function parsePoint(value: unknown, parent: string, key: number | "position", endpoint?: 0 | 1): readonly [number, number] {
  // Dense paths contain up to 200,000 points. Only rejected coordinates
  // need the full indexed path for a contract error.
  if (Array.isArray(value) && value.length === 2) {
    const lon: unknown = value[0];
    const lat: unknown = value[1];
    if (typeof lon === "number" && lon >= -180 && lon <= 180 &&
        typeof lat === "number" && lat >= -90 && lat <= 90) {
      return [lon, lat];
    }
  }
  const path = at(parent, key);
  return diagnosePoint(value, endpoint === undefined ? path : at(path, endpoint));
}

function parseSegments(
  value: unknown,
  path: string,
): (readonly [readonly [number, number], readonly [number, number]])[] {
  assertArray(value, path);
  const len = value.length;
  if (len > MAX_SEGMENTS) throw new ContractError(path, "has too many segments");
  const out = new Array<readonly [readonly [number, number], readonly [number, number]]>(len);
  for (let i = 0; i < len; i += 1) {
    const seg: unknown = value[i];
    if (!Array.isArray(seg) || seg.length !== 2) {
      throw new ContractError(at(path, i), "expected two endpoints");
    }
    out[i] = [parsePoint(seg[0], path, i, 0), parsePoint(seg[1], path, i, 1)];
  }
  return out;
}

/** A joined display path with at least two on-globe points, shared by every level set. */
function parsePath(value: unknown, path: string, budget: { remaining: number }): ContourPath {
  if (!Array.isArray(value) || value.length < 2) throw new ContractError(path, "expected a path with at least two points");
  const len = value.length;
  budget.remaining -= len;
  if (budget.remaining < 0) throw new ContractError(path, "has too many contour path points");
  const out = new Array<readonly [number, number]>(len);
  for (let i = 0; i < len; i += 1) {
    out[i] = parsePoint(value[i], path, i);
  }
  return out;
}

/** One labelled contour level of `interval`, at its on-globe anchor. */
function parseContourLevel(value: unknown, path: string, interval: number): { position: readonly [number, number]; value: number } {
  const label = expectObject(value, path);
  expectExactKeys(label, path, ["position", "value"]);
  const level = expectFiniteNumber(label.value, at(path, "value"));
  const multiple = level / interval;
  if (!Number.isFinite(multiple) || Math.abs(multiple - Math.round(multiple)) > 1e-8) {
    throw new ContractError(at(path, "value"), "label is not a contour level");
  }
  return {
    position: parsePoint(label.position, path, "position"),
    value: level,
  };
}

function parseCenter(value: unknown, path: string): PressureCenter {
  const center = expectObject(value, path);
  expectExactKeys(center, path, ["lon", "lat", "kind", "value"]);
  return {
    lon: expectFiniteNumber(center.lon, at(path, "lon"), { min: -180, max: 180 }),
    lat: expectFiniteNumber(center.lat, at(path, "lat"), { min: -90, max: 90 }),
    kind: expectOneOf(center.kind, at(path, "kind"), ["H", "L"] as const),
    // Whole millibars: a center pressure is reported, never a grid value.
    value: expectInteger(center.value, at(path, "value"), { min: 300, max: 1200 }),
  };
}

function parseThickness(value: unknown, path: string): ThicknessContours {
  const obj = expectObject(value, path);
  expectExactKeys(obj, path, ["unit", "interval", "paths", "labels"]);
  const interval = expectFiniteNumber(obj.interval, at(path, "interval"), { min: 0, max: 1000 });
  if (interval <= 0) {
    throw new ContractError(at(path, "interval"), "expected a positive interval");
  }
  const budget = { remaining: MAX_PATH_POINTS };
  const paths = expectArray(obj.paths, at(path, "paths"), (item, p) => {
    const contour = expectObject(item, p);
    expectExactKeys(contour, p, ["value", "points"]);
    return {
      value: expectFiniteNumber(contour.value, at(p, "value")),
      points: parsePath(contour.points, at(p, "points"), budget),
    };
  });
  const labels = expectArray(obj.labels, at(path, "labels"), (item, p) => parseContourLevel(item, p, interval));
  if (labels.length > MAX_CONTOUR_LABELS) throw new ContractError(at(path, "labels"), "has too many contour labels");
  return {
    unit: expectString(obj.unit, at(path, "unit"), { maxLength: 40 }),
    interval,
    paths,
    labels,
  };
}

export function parseContourLines(value: unknown, path = ""): ContourLines {
  const obj = expectObject(value, path);
  expectExactKeys(obj, path, ["product", "runTime", "forecastHour", "unit", "interval", "segments", "wind"], ["labels", "paths", "centers", "thickness"]);
  const segments = parseSegments(obj.segments, at(path, "segments"));
  const interval = expectFiniteNumber(obj.interval, at(path, "interval"), { min: 0, max: 1000 });
  // The same rule as the Rust validator: an interval must be positive, and a
  // level set with no spacing has no lines to draw.
  if (interval <= 0) {
    throw new ContractError(at(path, "interval"), "expected a positive interval");
  }
  const budget = { remaining: MAX_PATH_POINTS };
  const paths = obj.paths === undefined ? undefined : expectArray(obj.paths, at(path, "paths"), (value, p) => parsePath(value, p, budget));
  const unit = expectString(obj.unit, at(path, "unit"), { maxLength: 40 });
  const labels = obj.labels === undefined
    ? undefined
    : expectArray(obj.labels, at(path, "labels"), (value, p) => parseContourLevel(value, p, interval));
  const labelLimit = unit === "hPa" ? MAX_PRESSURE_LABELS : MAX_CONTOUR_LABELS;
  if (labels !== undefined && labels.length > labelLimit) throw new ContractError(at(path, "labels"), "has too many contour labels");
  const centers = obj.centers === undefined ? undefined : expectArray(obj.centers, at(path, "centers"), parseCenter);
  if (centers !== undefined && centers.length > MAX_CENTERS) throw new ContractError(at(path, "centers"), "has too many pressure centers");
  const thickness = obj.thickness === undefined ? undefined : parseThickness(obj.thickness, at(path, "thickness"));
  return {
    product: expectString(obj.product, at(path, "product"), { minLength: 1, maxLength: 40 }),
    runTime: expectTimestamp(obj.runTime, at(path, "runTime")),
    forecastHour: expectInteger(obj.forecastHour, at(path, "forecastHour"), { min: 0, max: 384 }),
    unit,
    interval,
    segments,
    wind: expectNullable(obj.wind, at(path, "wind"), parseWindGrid),
    ...(paths === undefined ? {} : { paths }),
    ...(labels === undefined ? {} : { labels }),
    ...(centers === undefined ? {} : { centers }),
    ...(thickness === undefined ? {} : { thickness }),
  };
}
