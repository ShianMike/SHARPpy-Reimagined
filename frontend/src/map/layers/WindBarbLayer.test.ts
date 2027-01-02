import { describe, expect, it, vi } from "vitest";
import type { Map as MapLibreMap } from "maplibre-gl";
import type { WindBarbGrid } from "../../types/map";
import { selectWindBarbs } from "./WindBarbLayer";
import { windBarbPaths, WIND_BARB_ICONS } from "./windBarbIcons";

const grid: WindBarbGrid = {
  width: 256, height: 128,
  bounds: { west: -130, east: -60, south: 20, north: 55 },
  data: new Uint16Array(256 * 128).fill((13 << 9) | 270), // 65 kt from west
};

function view(scale: number, center = [-95, 37.5], width = 1000, height = 600) {
  const west = (center[0] ?? 0) - width / scale / 2, east = west + width / scale;
  const south = (center[1] ?? 0) - height / scale / 2, north = south + height / scale;
  return {
    getBounds: () => ({ getWest: () => west, getEast: () => east, getNorth: () => north, getSouth: () => south }),
    getCanvas: () => ({ clientWidth: width, clientHeight: height }),
    project: vi.fn(([lon, lat]: number[]) => ({ x: ((lon ?? 0) - west) * scale, y: (north - (lat ?? 0)) * scale })),
  } as unknown as Pick<MapLibreMap, "getBounds" | "getCanvas" | "project">;
}

describe("zoom-aware model wind barbs", () => {
  it("draws actual 5/10 kt feathers and filled 50 kt flags, including multiple flags", () => {
    for (const [speed, flags, full, half] of [[5, 0, 0, 1], [10, 0, 1, 0], [65, 1, 1, 1], [85, 1, 3, 1], [100, 2, 0, 0], [150, 3, 0, 0], [635, 12, 3, 1]]) {
      const shape = windBarbPaths(speed ?? 0);
      expect(shape.flags.match(/Z/g) ?? []).toHaveLength(flags ?? 0);
      expect(shape.lines.match(/L\d+ 10/g) ?? []).toHaveLength(full ?? 0);
      expect(shape.lines.match(/L\d+ 5(?=M|$)/g) ?? []).toHaveLength(half ?? 0);
      expect([...shape.lines.matchAll(/M(\d+) 0L\d+ (?:5|10)/g)].every((match) => Number(match[1]) > 0)).toBe(true);
      expect(WIND_BARB_ICONS.iconMapping[String(speed)]).toBeDefined();
    }
    expect(windBarbPaths(0).lines).toContain("A4 4");
    // A lone half-feather sits behind the tip so it cannot read as a full feather.
    expect(windBarbPaths(5).lines).toBe("M0 0L24 0M20 0L20 5");
    expect(windBarbPaths(12).lines).toBe(windBarbPaths(10).lines);
    expect(windBarbPaths(13).lines).toBe(windBarbPaths(15).lines);
  });

  it("reveals finer cells when zoomed while keeping fixed screen spacing and a bounded pass", () => {
    const wideMap = view(12), zoomMap = view(50);
    const wide = selectWindBarbs(grid, wideMap), zoom = selectWindBarbs(grid, zoomMap);
    expect(wide.length).toBeGreaterThan(20);
    const colSpacing = (barbs: typeof wide) => Math.min(...barbs.filter((b) => b.position[1] === barbs[0]?.position[1])
      .slice(1).map((b, i) => b.position[0] - (barbs[i]?.position[0] ?? 0)));
    expect(colSpacing(zoom)).toBeLessThan(colSpacing(wide));
    for (const [map, barbs] of [[wideMap, wide], [zoomMap, zoom]] as const) {
      expect(barbs.length).toBeLessThan(1000 * 600 / (64 * 64));
      expect(map.project).toHaveBeenCalledTimes(barbs.length + 3);
      expect(barbs.every((b) => b.speed === 65 && b.direction === 270)).toBe(true);
    }
  });

  it("keeps overlapping cells anchored when panned and thins by each panel's viewport", () => {
    const original = selectWindBarbs(grid, view(24)), panned = selectWindBarbs(grid, view(24, [-94, 37.5]));
    const positions = new Set(original.map((b) => b.position.join()));
    expect(panned.filter((b) => positions.has(b.position.join())).length).toBeGreaterThan(original.length * 0.8);
    const quarter = selectWindBarbs(grid, view(24, [-95, 37.5], 500, 300));
    expect(quarter.length).toBeLessThan(original.length * 0.35);
  });

  it("measures spacing inside the visible grid when the western edge is behind the globe", () => {
    const map = view(24);
    const project = map.project.bind(map);
    map.project = vi.fn((position: Parameters<MapLibreMap["project"]>[0]) => {
      const point = project(position);
      return point.x < 0 ? project([NaN, NaN]) : point;
    });
    expect(selectWindBarbs(grid, map).length).toBeGreaterThan(20);
  });

  it("retains calm and unshaded winds, skips missing cells, and does no work off-domain", () => {
    const low = { ...grid, data: new Uint16Array(grid.data.length).fill((3 << 9) | 180) };
    expect(selectWindBarbs(low, view(24)).every((b) => b.speed === 15)).toBe(true);
    expect(selectWindBarbs({ ...low, data: new Uint16Array(grid.data.length) }, view(24)).every((b) => b.speed === 0)).toBe(true);
    expect(selectWindBarbs({ ...low, data: new Uint16Array(grid.data.length).fill(65535) }, view(24))).toEqual([]);
    const offDomain = view(24, [20, 40]);
    expect(selectWindBarbs(grid, offDomain)).toEqual([]);
    expect(offDomain.project).not.toHaveBeenCalled();
  });

  it("includes both sides of a viewport crossing the international date line", () => {
    const map = view(10, [180, 0], 200, 100);
    const flat = map.project;
    map.project = vi.fn((position: Parameters<MapLibreMap["project"]>[0]) => {
      const [x, y] = position as [number, number];
      return flat([x < 0 ? x + 360 : x, y]);
    });
    const world = { width: 360, height: 2, bounds: { west: -180, east: 180, south: -1, north: 1 }, data: new Uint16Array(720) };
    for (const east of [190, -170]) {
      const bounds = map.getBounds();
      bounds.getEast = () => east;
      map.getBounds = () => bounds;
      const barbs = selectWindBarbs(world, map, 10);
      expect(barbs.some((b) => b.position[0] < -170)).toBe(true);
      expect(barbs.some((b) => b.position[0] > 170)).toBe(true);
      expect(barbs).toHaveLength(40);
    }
  });

  it("aligns globe barbs with local north and rejects anchors behind the horizon", () => {
    const map = view(10);
    const rotated = {
      ...map,
      project: (position: [number, number] | { lng: number; lat: number }) => {
        const [lon, lat] = Array.isArray(position) ? position : [position.lng, position.lat];
        return { x: 400 + lat, y: 300 + lon };
      },
      unproject: (pixel: [number, number] | { x: number; y: number }) => {
        const [x, y] = Array.isArray(pixel) ? pixel : [pixel.x, pixel.y];
        return { lng: y - 300, lat: y < 205 ? 0 : Math.min(70, x - 400) };
      },
    } as unknown as MapLibreMap;
    const pair = { width: 2, height: 1, bounds: { west: -110, east: -80, south: 30, north: 40 }, data: new Uint16Array(2).fill(10 << 9) };
    const values = selectWindBarbs(pair, rotated, 5, { lng: -95, lat: 35 });
    expect(values).toHaveLength(1);
    expect(values[0]).toMatchObject({ position: [-87.5, 35], direction: 0, speed: 50 });
    expect(values[0]?.screenDirection).toBeCloseTo(90);
    // The anchor remains visible but this longer staff would cross the limb.
    pair.data.fill(250 / 5 << 9);
    expect(selectWindBarbs(pair, rotated, 5, { lng: -95, lat: 35 })).toEqual([]);
  });

  it("recovers from NaN sample projections and wrapped Mercator viewport bounds", () => {
    const wrappedBounds = view(24, [265, 37.5]);
    const wrappedProject = wrappedBounds.project;
    wrappedBounds.project = vi.fn((position: Parameters<MapLibreMap["project"]>[0]) => {
      const [lon, lat] = Array.isArray(position) ? position : "lng" in position ? [position.lng, position.lat] : [position.lon, position.lat];
      const shifted = lon + Math.round((265 - lon) / 360) * 360;
      return wrappedProject([shifted, lat]);
    });
    expect(selectWindBarbs(grid, wrappedBounds).length).toBeGreaterThan(20);
    const partialGlobe = view(24);
    const baseProject = partialGlobe.project;
    let call = 0;
    partialGlobe.project = vi.fn((position: Parameters<MapLibreMap["project"]>[0]) => {
      call += 1;
      return baseProject(call <= 3 ? [NaN, NaN] : position);
    });
    expect(selectWindBarbs(grid, partialGlobe).length).toBeGreaterThan(0);
  });
});
