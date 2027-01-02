import { describe, expect, it, vi } from "vitest";
import { DEFAULT_UNITS } from "../../../lib/displayUnits";
import { levelReadings } from "../levelReadings";
import { skewGeometry, top, y, type Drawing } from "./drawing";
import { inspectionFor } from "./inspection";
import { data, layerInk, parsed } from "./plotFixture";
import { lowerTable } from "./tables";
import { drawWinds, windGeometry } from "./winds";
import { drawWinterLayers, winterMarkers, winterTable } from "./winter";

describe("Beta winter layers", () => {
  const winter = data.winter;
  if (!winter) throw new Error("Missing fixture");
  const ground = y(985.8);

  it("draws the same hatch, fill width and end caps for Cloud, Icing and Warm", () => {
    const d = layerInk();
    const spans = [[840, 700, 1000, 2600]] as const;
    drawWinterLayers(d as unknown as Drawing, {
      ...winter, clouds: [...spans], icing: [...spans], melting: [...spans],
    }, ground);
    const strokes = [d.label, d.descent, d.lift].map(color => {
      const band = d.rect.mock.calls.find(([, , , , fill]) => fill.startsWith(color));
      if (!band) throw new Error(`Missing ${color} layer`);
      const [left, , width] = band;
      expect(width).toBe(16);
      return d.line.mock.calls.filter(([, , , , ink]) => ink === color)
        .map(([x, a, end, b, , weight]) => [x - left, a, end - left, b, weight] as const);
    });
    expect(strokes[0]?.some(([, a, , b]) => a > b)).toBe(true);
    expect(strokes[0]).toEqual(strokes[1]);
    expect(strokes[2]).toEqual(strokes[1]);
  });

  it("keeps cloud gaps and aligned icing and warm endpoints without obscuring the profile", () => {
    const d = layerInk();
    drawWinterLayers(d as unknown as Drawing, winter, ground);
    const tracks = d.rect.mock.calls;
    const bands = [...winter.clouds, ...winter.icing, ...winter.melting];
    expect(tracks.map(([, a, , h]) => [a, h])).toEqual(bands.map(([base, cap]) => [y(cap), y(base) - y(cap)]));
    expect(tracks[0]?.[0]).toBe(tracks[1]?.[0]);
    expect(new Set(tracks.map(([x]) => x)).size).toBe(3);
    expect(d.text.mock.calls.map(([name]) => name)).toEqual(["Cloud", "Icing", "Warm"]);
    expect(d.text.mock.calls.every(([, , cy]) => cy < Math.min(...tracks.map(([, a]) => a)))).toBe(true);
    expect(d.line.mock.calls.some(([, a, , b]) => a === ground && b === ground)).toBe(true);
    expect(d.line.mock.calls.every(([, a, , b]) => a <= ground && b <= ground)).toBe(true);
  });

  it("clips to terrain and the visible pressure range without inventing missing layers", () => {
    const d = layerInk();
    drawWinterLayers(d as unknown as Drawing, {
      ...winter, clouds: [[910, 82, 0, 16000]], icing: [], melting: [[990, 925, 0, 650]],
    }, y(855));
    expect(d.rect).toHaveBeenCalledOnce();
    expect(d.rect.mock.calls[0]?.slice(1, 4)).toEqual([top, 16, y(855) - top]);
    expect(d.text.mock.calls.map(([name]) => name)).toEqual(["Cloud"]);
    expect(d.text.mock.calls[0]?.[2]).toBeLessThan(top);
    expect(() => parsed({ winter: { ...winter, clouds: [[600, 700, 50, 500]] } })).toThrow(/clouds/);
    expect(() => parsed({ winter: { ...winter, source: [600, 4000] } })).toThrow(/winter.source/);
  });

  it("shows the lowest range, additional layers, source level and signed vertical motion", () => {
    const d = layerInk();
    winterTable(d as unknown as Drawing, { ...data, winter: { ...winter, growthOmega: -4.29, precipitation: "Freezing rain / ice pellets" } });
    expect(d.text.mock.calls.map(([value]) => value)).toContain("Freezing Rain / Ice Pellets");
    const values = d.mono.mock.calls.map(([value]) => value);
    expect(values).toEqual(expect.arrayContaining(["+1", "854–687", "1260–3096", "650 hPa", "3554 m AGL", "-4.3 µbar/s"]));
    expect(values).not.toContain("854–548");
    d.mono.mockClear();
    winterTable(d as unknown as Drawing, { ...data, winter: null });
    expect(d.mono.mock.calls.every(([val]) => val === "—")).toBe(true);
  });

  it("anchors coincident freezing and wet-bulb zero markers at separate horizontal positions", () => {
    const d = layerInk();
    winterMarkers(d as unknown as Drawing, { ...winter, pblPressure: 905, freezingPressure: 875, wetZeroPressure: 875 }, 184, ground);
    expect(d.text.mock.calls.map(([label]) => label)).toEqual(["PBL", "FRZ", "WB0"]);
    const bars = d.line.mock.calls.filter(([, a, , b]) => a === b);
    expect(bars.map(([, a]) => a)).toEqual([y(905), y(875), y(875)]);
    expect(bars[2]?.[0]).toBeGreaterThan(bars[1]?.[2] ?? Infinity);
    d.text.mockClear();
    winterMarkers(d as unknown as Drawing, { ...winter, pblPressure: 990, wetZeroPressure: 75, freezingPressure: null }, 184, ground);
    expect(d.text).not.toHaveBeenCalled();
    expect(() => parsed({ winter: { ...winter, pblPressure: -10 } })).toThrow(/pblPressure/);
  });

  it("keeps PBL and DGZ mean marks distinct at identical winds and excludes them in Severe", () => {
    const plot = { ...data, winter: { ...winter, pblWind: [5, 3] as const, growthWind: [5, 3] as const } };
    const geo = windGeometry(plot, {}, true);
    const d = { ...layerInk(), clip: vi.fn() };
    drawWinds(d as unknown as Drawing, plot, geo);
    expect(d.text.mock.calls.map(([value]) => value)).toEqual(expect.arrayContaining(["PBL", "DGZ"]));
    const rings = d.circle.mock.calls.filter(([x, y]) => x === geo.px(5) && y === geo.py(3));
    expect(rings).toHaveLength(2);
    expect(rings[0]?.[2]).not.toBe(rings[1]?.[2]);
    expect(windGeometry(plot, {}, false).means).toEqual([]);
    expect(windGeometry({ ...plot, winter: null }, {}, true).means).toEqual([]);
  });

  it("gives the Winter footer distinct values for missing, failed and met criteria", () => {
    const d = layerInk();
    const plot = { ...data, winter: { ...winter, fog: [true, null, false, true], drizzle: [false, false, false, false, false], windChill: -8.7 } };
    lowerTable(d as unknown as Drawing, plot, true);
    expect(d.mono.mock.calls.map(([v]) => v)).toEqual(expect.arrayContaining(["2 met · 1 N/A", "0/5 met", "-8.7 °C"]));
    expect(d.heading.mock.calls.map(([v]) => v)).toEqual([
      "Surface", "Boundary Layer", "Ground-Relative Wind", "Moisture", "Freezing Checks", "Possible Hazard",
    ]);
    d.mono.mockClear();
    lowerTable(d as unknown as Drawing, { ...data, winter: null }, true);
    expect(d.mono.mock.calls.map(([v]) => v)).not.toContain("0/5 met");
    expect(() => parsed({ winter: { ...winter, fog: [null, null] } })).toThrow(/winter.fog/);
    expect(() => parsed({ winter: { ...winter, drizzle: [0, 0, 0, 0, 1] } })).toThrow(/winter.drizzle/);
  });

  it("moves speed labels clear of Winter wind rings without moving the rings", () => {
    const plot = { ...data, levels: [], winter: { ...winter, pblWind: null, growthWind: [50, -4] as const } };
    const geo = windGeometry(plot, {}, true, 60);
    const d = { ...layerInk(), clip: vi.fn() };
    drawWinds(d as unknown as Drawing, plot, geo);
    const tick = (name: string) => d.text.mock.calls.find(([value]) => value === name);
    expect(tick("50")?.[2]).toBeLessThan(geo.py(0));
    expect(tick("40")?.[2]).toBeGreaterThan(geo.py(0));
    expect(d.circle.mock.calls.some(([x, cy, radius]) => x === geo.px(50) && cy === geo.py(-4) && radius === 9)).toBe(true);
  });

  it("keeps the Oklahoma profile clear of the 40 and 50 knot speed labels", () => {
    const geo = windGeometry(data, {}, true);
    const d = { ...layerInk(), clip: vi.fn() };
    drawWinds(d as unknown as Drawing, data, geo);
    for (const speed of [40, 50]) {
      const tick = d.text.mock.calls.find(([value]) => value === String(speed));
      if (!tick) throw new Error(`Missing speed label at ${String(speed)} kt`);
      const [, x, cy] = tick;
      expect(x).toBe(geo.px(speed));
      expect(geo.levels.some(({ wind }) => wind &&
        Math.abs(x - geo.px(wind[0])) < 14 && Math.abs(cy - geo.py(wind[1])) < 12)).toBe(false);
    }
  });

  it("inspects the upper cloud, preserves a dry gap and keeps the wind reading linked", () => {
    const geo = windGeometry(data, {}, true);
    const winterView = inspectionFor(data, geo, true, skewGeometry(true), true);
    const level = winterView.inspection.levels[0];
    if (!level) throw new Error("Missing surface level");
    const select = (pressure: number) => levelReadings({ ...level, pressure }, DEFAULT_UNITS, winterView.beta.winter);
    const upper = select(575);
    expect(upper.skew.map(([name]) => name)).toEqual(expect.arrayContaining(["Wet Bulb", "Virtual Temp"]));
    expect(upper.skew).toEqual(expect.arrayContaining([["Cloud", "640.5–548.4 hPa"], ["Icing", "592.9–557.1 hPa"]]));
    expect(upper.wind.map(([name]) => name)).toEqual(["Pressure", "Height", "Wind"]);
    expect(upper.wind.at(-1)?.[1]).toMatch(/kt$/);
    expect(select(675).skew.map(([name]) => name)).not.toContain("Cloud");
    expect(select(675).skew.map(([name]) => name)).toContain("Warm");
    expect(inspectionFor(data, geo, true, skewGeometry(true)).beta.winter).toBeUndefined();
  });
});
