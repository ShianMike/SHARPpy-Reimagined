import type { Bounds, ForecastModel } from "../types/soundings";
import type { Ring } from "./layers/outlookGeometry";
import edges from "./regionalGridEdges.json";

type GridEdge = typeof edges.reps & { fieldBounds?: Bounds };
const grids = new Map<string, GridEdge>([
  ["icon-d2-eps", edges["icon-d2-eps"]],
  ["icon-eu-eps", edges["icon-eu-eps"]],
  ["reps", edges.reps],
  ["mogreps-uk", edges["mogreps-uk"]],
  ["hrw-wrf-arw", edges.hrw],
  ["hrw-wrf-nssl", edges.hrw],
  ["hrw-fv3", edges.hrw],
]);
const uk = edges["mogreps-uk"];
const nearestUk = { ...uk, ...uk.nearest };
const paths = new Map<GridEdge, Ring>();

// regionalGridEdges.json stores the exterior of each 2048 × 1024 map mask.
// To refresh, walk exposed cell sides clockwise from the first covered pixel
// in row order. Store each straight run as a signed length, alternating x and y
// from the top-left corner of that pixel. Positive steps go east and south.
//   ICON-D2/EU: full-coverage temperature and wind remaps. The mesh validity
//   rule is icon_mesh::ensemble_indices != u32::MAX (D2 3 km, EU 14 km).
//   REPS/UK: ensembles/projection.rs at pixel centres. The UK nearest mask
//   also accepts the outer half-cell on each side.
//   HiResW: rounded HRW_GRID indices, using the map's own Lambert extent.
// The displayed product can have arbitrary gaps, so never consult its cells.
function gridPath(grid: GridEdge): Ring {
  const cached = paths.get(grid);
  if (cached) return cached;
  const { west, east, north, south } = grid.fieldBounds ?? grid.bounds;
  let { x, y } = grid;
  const point = (): [number, number] => [
    west + (east - west) * x / 2048,
    north - (north - south) * y / 1024,
  ];
  const path = [point()];
  for (const [i, step] of grid.runs.entries()) {
    if (i % 2 === 0) x += step;
    else y += step;
    path.push(point());
  }
  paths.set(grid, path);
  return path;
}

type Domain = { kind: "perimeter" | "bounds"; path: Ring } | { kind: "coverage"; grid: GridEdge } | null;
const domains = new WeakMap<ForecastModel, Domain>();

/** A supplied perimeter takes priority, even for grids spanning all longitudes. */
export function modelDomain(model: ForecastModel): Domain {
  const cached = domains.get(model);
  if (cached !== undefined) return cached;
  const { outline, bounds: { west, east, south, north } } = model;
  const first = outline[0];
  let domain: Domain = null;
  if (outline.length >= 3 && first !== undefined) {
    const last = outline.at(-1);
    const closed = last?.[0] === first[0] && last[1] === first[1];
    domain = { kind: "perimeter", path: closed ? outline : [...outline, first] };
  } else if (east - west < 359) {
    const grid = grids.get(model.key);
    // A revised grid must never inherit an older footprint stretched to fit.
    if (grid && grid.gridSpacingKm === model.gridSpacingKm && grid.bounds.west === west
      && grid.bounds.east === east && grid.bounds.south === south && grid.bounds.north === north) {
      domain = { kind: "coverage", grid };
    } else {
      domain = { kind: "bounds", path: [[west, south], [east, south], [east, north], [west, north], [west, south]] };
    }
  }
  domains.set(model, domain);
  return domain;
}

export function domainPath(model: ForecastModel, productKey?: string): Ring | null {
  const domain = modelDomain(model);
  if (domain?.kind !== "coverage") return domain?.path ?? null;
  // Mirrors native::Field::nearest for UK wind directions and the land mask.
  // Use the base product key for every member, even before the frame arrives.
  const nearest = domain.grid === uk && (productKey === "land-mask" || productKey?.startsWith("dir-"));
  return gridPath(nearest ? nearestUk : domain.grid);
}
