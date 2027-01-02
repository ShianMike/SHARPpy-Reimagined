// @vitest-environment jsdom
import models from "@contracts/public/soundings/models.catalog.json";
import { describe, expect, it } from "vitest";
import { parseModelCatalog } from "../lib/contracts/soundings";
import tokensCss from "../styles/tokens.css?raw";
import { cssTokenReader } from "../test/cssTokens";
import type { Bounds, ForecastModel } from "../types/soundings";
import { readCanvasTokens } from "./canvasTokens";
import { buildDomainLayers } from "./layers/geographyLayers";
import { containsPoint, type Ring } from "./layers/outlookGeometry";
import { defaultLayerStates, NO_SCENE_DATA, type LayerBuildContext } from "./layers/registry";
import { domainPath, modelDomain } from "./modelDomain";

const catalogue = parseModelCatalog(models);
function model(key: string): ForecastModel {
  const found = catalogue.models.find((item) => item.key === key);
  if (!found) throw new Error(`Missing model ${key}`);
  return { ...found, outline: [] };
}

// Map coordinates back to the bridge raster. Pixel centres are at i + 0.5,
// so a line on the outside of a row or column must have integer coordinates.
function rasterPath(selected: ForecastModel, bounds: Bounds, product?: string): Ring {
  const path = domainPath(selected, product);
  if (!path) throw new Error(`Missing outline for ${selected.key}`);
  const { west, east, south, north } = bounds;
  return path.map(([lon, lat]) => [
    (lon - west) * 2048 / (east - west),
    (north - lat) * 1024 / (north - south),
  ]);
}

const hrwBounds = { west: -152.85299695, east: -49.39550324, south: 12.19, north: 61.2765397 };

describe("regional map coverage", () => {
  // Cell counts and scan lines from the reference 2048 x 1024 coverage masks.
  // These include the two disjoint spans under the bowed UK and REPS edges.
  it.each([
    ["icon-d2-eps", "tmp-2m", 1589445, 512, [203, 1869]],
    ["icon-eu-eps", "hgt-wind-500", 2017870, 512, [14, 2022]],
    ["mogreps-uk", "tmp-2m", 1305352, 921, [416, 651, 1587, 1679]],
    ["mogreps-uk", "dir-10m", 1308061, 921, [415, 656, 1583, 1680]],
    ["reps", "hgt-wind-850", 1502034, 944, [649, 912, 1245, 1354]],
    ["hrw-wrf-arw", "tmp-2m", 1540920, 921, [354, 933, 1358, 1751]],
  ] as const)("follows the outside cell edges of %s %s", (key, product, cells, row, edges) => {
    const selected = model(key);
    const ring = rasterPath(selected, key === "hrw-wrf-arw" ? hrwBounds : selected.bounds, product);
    expect(ring[0]).toEqual(ring.at(-1));
    const crossings: number[] = [];
    let area = 0;
    for (const [i, [x, y]] of ring.entries()) {
      const previous = ring[i - 1];
      if (!previous) continue;
      const [px, py] = previous;
      area += x * (y - py);
      if ((py > row + 0.5) !== (y > row + 0.5)) crossings.push(Math.round(x));
      const inFrame = x >= -1e-6 && x <= 2048 + 1e-6 && y >= -1e-6 && y <= 1024 + 1e-6;
      const onCorner = Math.abs(x - Math.round(x)) < 1e-6 && Math.abs(y - Math.round(y)) < 1e-6;
      const oneAxis = (x === px) !== (y === py);
      if (!inFrame || !onCorner || !oneAxis) throw new Error(`Invalid grid edge at ${String(i)}`);
    }
    expect(crossings.sort((a, b) => a - b)).toEqual(edges);
    expect(area).toBeCloseTo(cells, 5);
    expect(modelDomain(selected)?.kind).toBe("coverage");
    expect(domainPath({ ...selected }, product)).toBe(domainPath(selected, product));
  });

  it("shares paths by sampling geometry across panels, products and hours", () => {
    const selected = model("mogreps-uk");
    const nearest = domainPath(selected, "land-mask");
    for (const key of ["dir-agl-10", "dir-850", "dir-10m"]) expect(domainPath(selected, key)).toBe(nearest);
    expect(domainPath(selected, "tmp-2m")).not.toBe(nearest);
    expect(domainPath(selected, "wind-10m")).toBe(domainPath(selected));
    const icon = model("icon-d2-eps");
    expect(domainPath(icon, "tmp-2m")).toBe(domainPath(icon, "mlcin"));
  });

  it("keeps the curved ICON-D2 edges and excludes the empty corners", () => {
    const selected = model("icon-d2-eps");
    const ring = rasterPath(selected, selected.bounds);
    for (const [column, top, bottom] of [[448, 48, 1005], [1024, 31, 982], [1472, 33, 986]] as const) {
      for (const edge of [top, bottom]) {
        expect(containsPoint([ring], [column + 0.5, edge - 0.5])).toBe(edge === bottom);
        expect(containsPoint([ring], [column + 0.5, edge + 0.5])).toBe(edge === top);
      }
    }
    expect(containsPoint([ring], [100, 900])).toBe(false);
    expect(containsPoint([ring], [1950, 900])).toBe(false);
  });

  it("shares the HiResW map perimeter across all three models", () => {
    const path = domainPath(model("hrw-wrf-arw"));
    expect(domainPath(model("hrw-wrf-nssl"))).toBe(path);
    expect(domainPath(model("hrw-fv3"))).toBe(path);
  });

  it("passes one stable ICON ring to deck even when the field is hidden or has gaps", () => {
    const domain = domainPath(model("icon-d2-eps"));
    if (!domain) throw new Error("Missing ICON-D2 coverage");
    const read = cssTokenReader(tokensCss);
    const ctx: LayerBuildContext = {
      ...NO_SCENE_DATA, domain, stations: [], labels: null, selected: null, tokens: readCanvasTokens(read),
      labelFont: read("--font-mono"), placeLabels: [], span: 26, basemap: { visible: true, opacity: 1 }, weatherShown: false,
    };
    const state = defaultLayerStates()["model-domain"];
    const [first] = buildDomainLayers(ctx, state);
    const [next] = buildDomainLayers({
      ...ctx, weatherShown: true,
      get field(): never { throw new Error("Coverage must not read the active weather field"); },
    }, state);
    if (!first || !next) throw new Error("Missing deck domain layer");
    expect(first.props.positionFormat).toBe("XY");
    expect(first.props.wrapLongitude).toBe(true);
    expect(first.props.data).toBe(next.props.data);
    expect(first.props.getPath(domain, { index: 0, data: [domain], target: [] })).toBe(domain);
    expect(buildDomainLayers({ ...ctx, domain: null }, state)).toEqual([]);
  });

  it("honours supplied outlines and falls back safely for other grid definitions", () => {
    const selected = model("icon-d2-eps");
    const outline = [[2, 48], [4, 49], [3, 50]] as const;
    expect(domainPath({ ...selected, outline })).toEqual([...outline, outline[0]]);
    expect(modelDomain({ ...selected, gridSpacingKm: 5 })?.kind).toBe("bounds");
    const bounds = { west: 1, east: 4, south: 46, north: 49 };
    expect(domainPath({ ...selected, bounds })).toEqual([[1, 46], [4, 46], [4, 49], [1, 49], [1, 46]]);
    expect(domainPath(model("icon-eps"))).toBeNull();
    expect(domainPath(model("mogreps-g"))).toBeNull();
    expect(domainPath(model("rrfs-a-alaska"))).toEqual([[160, 40], [-120, 40], [-120, 80], [160, 80], [160, 40]]);
  });
});
