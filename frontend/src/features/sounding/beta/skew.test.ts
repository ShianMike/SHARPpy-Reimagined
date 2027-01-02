import sample from "@contracts/public/soundings/plot.example.json";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_UNITS } from "../../../lib/displayUnits";
import { editAt } from "../editAt";
import { levelReadings } from "../levelReadings";
import { bottom, H, right, side, skewGeometry, top, W, y, type Drawing } from "./drawing";
import { inspectionFor } from "./inspection";
import { drawLayers, drawOmega, hasOmega } from "./layers";
import { mapBounds } from "./locator";
import { drawHazard } from "./tables";
import { drawDescent, drawHumidity, drawParcelLevels, windBarb } from "./thermal";
import { drawInflowRays, drawWinds, windColor, windGeometry } from "./winds";
import { data, layerInk, parsed } from "./plotFixture";

const noOmega = { ...data, levels: data.levels.map(l => ({ ...l, omega: null })) };

describe("Beta sounding data", () => {
  it("preserves measurements and missing values at their own pressure levels", () => {
    const columns = sample.profile.columns;
    const omega = columns.pres.map((_, i) => [null, 0, -12, 4][i] ?? null);
    const plot = parsed({ columns: { ...columns, omega } });
    expect(plot.levels.slice(0, 4).map(l => [l.pressure, l.omega])).toEqual([[985.8, null], [975, 0], [950, -12], [925, 4]]);
    expect(plot.maxLapse?.[2]).toBeCloseTo(7.145, 3);
    expect(hasOmega(noOmega)).toBe(false);
    expect(hasOmega({ ...noOmega, levels: noOmega.levels.map(l => ({ ...l, omega: 0 })) })).toBe(true);
    expect(() => parsed({ columns: { ...columns, omega: [0, null] } })).toThrow(/columns.omega/);
    expect(() => parsed({ columns: { ...columns, tmpc: [0] } })).toThrow(/columns.tmpc/);
    expect(() => parsed({ columns: { ...columns, vtmp: [0] } })).toThrow(/columns.vtmp/);
    expect(plot.levels[0]?.vtmp).toBeCloseTo(30.546, 3);
  });

  it("rejects misplaced layer bounds and invalid readings", () => {
    expect(() => parsed({ hailZone: [400, 500] })).toThrow(/hailZone/);
    expect(() => parsed({ maxLapse: [700, 0, 8] })).toThrow(/maxLapse/);
    expect(() => parsed({ maxLapse: [700, 500, Infinity] })).toThrow(/maxLapse/);
    expect(() => parsed({ maxLapse: [700, 500] })).toThrow(/maxLapse/);
    expect(() => parsed({ inflow: [900, 925, 0, 100] })).toThrow(/inflow/);
    expect(() => parsed({ inflow: [900, 850, 1200, 100] })).toThrow(/inflow/);
    expect(() => parsed({ heightMarks: [[1, 0]] })).toThrow(/heightMarks/);
    expect(parsed({ hailZone: null, maxLapse: null })).toMatchObject({ hailZone: null, maxLapse: null });
  });
});

describe("Beta Skew-T calibration", () => {
  it.each([true, false])("keeps a wide, consistently skewed plot with omega=%s", (omega) => {
    const { left, width, x } = skewGeometry(omega);
    expect(width).toBeGreaterThanOrEqual(bottom - top);
    expect(x(-48, 1050)).toBeCloseTo(left);
    expect(x(52, 1050)).toBeCloseTo(right);
    expect((x(0, 100) - x(0, 1050)) / width).toBeCloseTo(0.6577, 3);
    expect((x(20, 500) - x(10, 500)) / width).toBeCloseTo(0.1);
  });

  it("keeps the locator over the surface readout and clear of the hodograph", () => {
    const bounds = mapBounds(false);
    expect(bounds.left * W).toBeCloseTo(side + 504);
    expect(bounds.right * W).toBeCloseTo(W - 32);
    expect(bounds.top * H).toBeCloseTo(top);
    expect(bounds.bottom * H).toBeLessThan(340);
  });

  it.each([true, false])("keeps hover, direct edits and the drawn profile aligned with omega=%s", (omega) => {
    const skew = skewGeometry(omega);
    const plot = omega ? data : noOmega;
    const geo = windGeometry(plot, {}, false);
    const linked = inspectionFor(plot, geo, true, skew);
    expect(linked.points.filter(p => p.id.startsWith("storm:")).map(p => p.label)).toEqual(["Right Mover", "Left Mover"]);
    const view = { ...linked, width: W, height: H, edits: [], options: [], selection: { chart: "", panel: "" }, image: new Blob() };
    const t = linked.points.find(p => p.id === "tmpc:0");
    if (!t) throw new Error("Missing surface point");
    expect(t.x * W).toBeCloseTo(skew.x(27.166253662109398, 985.8));
    expect(t.y * H).toBeCloseTo(y(985.8));
    expect(linked.inspection.levels[0]?.omega).toBe(omega ? plot.levels[0]?.omega : undefined);
    expect(linked.inspection.levels[0]?.wetbulb).toBe(sample.profile.columns.wetbulb[0]);
    expect(linked.inspection.levels[0]?.vtmp).toBe(sample.profile.columns.vtmp[0]);
    expect(linked.inspection.bounds.left * W).toBeLessThanOrEqual(omega ? 20 : skew.left);
    const drag = { target: t.id, x: t.x + skew.width / 100 / W, y: t.y };
    expect(editAt(view, { edits: [] }, drag).edits).toEqual([{ index: 0, values: { tmpc: 28.17 } }]);
    const w = linked.points.find(p => p.id === "wind:0");
    const surfaceWind = plot.levels[0]?.wind;
    if (!w || !surfaceWind) throw new Error("Missing surface wind");
    expect(w.x * W).toBeCloseTo(side + geo.px(surfaceWind[0]));
    expect(w.y * H).toBeCloseTo(geo.py(surfaceWind[1]));
    const edit = editAt(view, { edits: [] }, { target: w.id, x: w.x + 2 * geo.scale / W, y: w.y - geo.scale / H });
    expect(edit.edits[0]?.values.u).toBeCloseTo((w.values[0]?.value ?? 0) + 2, 2);
    expect(edit.edits[0]?.values.v).toBeCloseTo((w.values[1]?.value ?? 0) + 1, 2);
  });

  it("uses the RH scale at each pressure without filling missing levels or extending below the data", () => {
    const d = layerInk();
    const ramp = { addColorStop: vi.fn<(at: number, color: string) => void>() };
    const c = { ...d.c, createLinearGradient: () => ramp, fillRect: vi.fn(), stroke: vi.fn() };
    const pen = { ...d, c, clip: vi.fn(), humidityColors: ["brown", "sand", "green"] };
    const levels = data.levels.slice(0, 6).map((l, i) => ({ ...l, humidity: [null, 105, 50, null, 0, 12][i] ?? null }));
    drawHumidity(pen as unknown as Drawing, levels);
    expect(ramp.addColorStop.mock.calls.map(([, color]) => color)).toEqual(["green", "sand", "brown", "brown"]);
    expect(c.fillRect).not.toHaveBeenCalled();
    expect(c.stroke).toHaveBeenCalledTimes(2);
    expect(c.fill).toHaveBeenCalledTimes(2);
    expect(c.lineTo.mock.calls).toEqual([
      [right + 33, y(950)], [right + 13, y(950)], [right + 13, y(975)],
      [right + 17.8, y(875)], [right + 13, y(875)], [right + 13, y(900)],
    ]);
    expect(c.moveTo.mock.calls).toEqual([[right + 53, y(975)], [right + 13, y(900)]]);
    c.fill.mockClear();
    c.stroke.mockClear();
    drawHumidity(pen as unknown as Drawing, levels.map(l => ({ ...l, humidity: null })));
    expect(c.fill).not.toHaveBeenCalled();
    expect(c.stroke).not.toHaveBeenCalled();
  });

  it.each([true, false])("inspects the RH strip without clipping the reading in Winter=%s", winter => {
    const view = inspectionFor(data, windGeometry(data, {}, winter), true, skewGeometry(true), winter);
    const level = view.inspection.levels[0];
    if (!level) throw new Error("Missing surface");
    expect(view.inspection.bounds.right * W).toBe(right + 53);
    expect(level.humidity).toBe(sample.profile.columns.relh[0]);
    const read = (humidity: number | null) => levelReadings({ ...level, humidity }, DEFAULT_UNITS, view.beta.winter);
    expect(read(102.3).skew).toContainEqual(["RH", "102.3%"]);
    expect(read(0).all).toContainEqual(["RH", "0.0%"]);
    expect(read(null).skew).toContainEqual(["RH", "Unavailable"]);
    expect(read(45).wind.map(([name]) => name)).toEqual(["Pressure", "Height", "Wind"]);
  });

  it("plots signed bars on opposite sides of zero, marks overflow and skips gaps", () => {
    const d = layerInk();
    const levels = data.levels.slice(0, 5).map((l, i) => ({ ...l, omega: [5, -5, null, 0, -50][i] ?? null }));
    drawOmega(d as unknown as Drawing, levels);
    const colored = d.line.mock.calls.filter(args => args[4] === d.water || args[4] === d.temp);
    expect(colored[0]).toEqual([69, y(985.8), 53, y(985.8), d.water, 2.5]);
    expect(colored[1]).toEqual([69, y(975), 85, y(975), d.temp, 2.5]);
    expect(colored.some(args => args[1] === y(950))).toBe(false);
    expect(colored.filter(args => args[3] === y(900))).toHaveLength(3);
    expect(d.rect.mock.calls.some(args => args[1] === y(925) - 1.6 && args[4] === d.ink)).toBe(true);
  });

  it("places the HGZ and peak lapse rate at their reported pressure bounds", () => {
    const plot = parsed({ hailZone: [565, 390], maxLapse: [688, 540, 7.64], inflow: null });
    const d = layerInk();
    drawLayers(d as unknown as Drawing, plot, 184, false);
    const bars = d.line.mock.calls.filter(([x0, , x1]) => x0 === x1);
    expect(bars.map(([, a, , b]) => [a, b])).toEqual([[y(390), y(565)], [y(540), y(688)]]);
    expect(d.text.mock.calls.map(([name]) => name)).toEqual(expect.arrayContaining(["HGZ", "LR", "°C/km"]));
    expect(d.mono.mock.calls.some(([value]) => value === "7.6")).toBe(true);
    expect(d.rect.mock.calls.map(([, , width]) => width)).toEqual([10, 10]);
    d.text.mockClear();
    drawLayers(d as unknown as Drawing, plot, 184, true);
    expect(d.text.mock.calls.map(([name]) => name)).not.toContain("HGZ");
    expect(d.text.mock.calls.map(([name]) => name)).toContain("LR");
  });

  it("leaves the label clear on an animation frame without omega", () => {
    const d = layerInk();
    drawOmega(d as unknown as Drawing, noOmega.levels);
    expect(d.text.mock.calls.map(([text]) => text)).toContain("No Data");
    expect(d.rect.mock.calls.some(([, , , , fill]) => fill === d.paper)).toBe(false);
    expect(d.line.mock.calls.some(([x0, , x1]) => x0 === 69 && x1 === 69)).toBe(false);
  });

  it("keeps close level names apart while their leaders still land at the reported pressures", () => {
    const d = layerInk();
    const row = data.parcels[0];
    if (!row) throw new Error("Missing test ascent");
    drawParcelLevels(d as unknown as Drawing, { ...row, lclPressure: 970, lfcPressure: 965, elPressure: 220, mplPressure: 207 }, y(980));
    const titles = d.text.mock.calls;
    expect(titles.map(([name]) => name)).toEqual(["MPL", "EL", "LFC", "LCL"]);
    expect((titles[3]?.[2] ?? 0) - (titles[2]?.[2] ?? 0)).toBeGreaterThanOrEqual(24);
    expect(titles.every(([, , cy]) => cy < y(980))).toBe(true);
    expect(d.line.mock.calls.filter(([, , x]) => x === right - 1).map(([, cy]) => cy)).toEqual([207, 220, 965, 970].map(y));
    expect(d.rect).not.toHaveBeenCalled();
  });

  it("draws every winter growth layer in the same narrow column as the severe growth zone", () => {
    const d = layerInk();
    const bands = [[670, 607, 2900, 3500], [512, 487, 5100, 5470]];
    const plot = parsed({ winter: { ...sample.profile.winter, growth: bands }, maxLapse: [630, 515, 7.2] });
    drawLayers(d as unknown as Drawing, plot, 184, true);
    const zones = d.rect.mock.calls.filter(([, , , , fill]) => fill === d.water + "1f");
    expect(zones).toHaveLength(2);
    expect(zones[0]?.slice(0, 4)).toEqual([245, y(607), 10, y(670) - y(607)]);
    expect(d.text.mock.calls.map(([name]) => name)).toEqual(["DGZ", "DGZ", "LR", "°C/km"]);
    expect(d.rect.mock.calls.every(([, , width]) => width === 10)).toBe(true);
  });

  it("marks an ascent above the top without putting a false tick at 100 hPa", () => {
    const d = layerInk();
    const row = data.parcels[0];
    if (!row) throw new Error("Missing test ascent");
    expect(row.mplPressure).toBe(79);
    drawParcelLevels(d as unknown as Drawing, row, y(986));
    expect(d.text.mock.calls[0]?.[0]).toBe("MPL");
    expect(d.mono.mock.calls[0]?.[0]).toBe("17858 m");
    expect(d.line.mock.calls.every(([, a, , b]) => a >= top && b >= top)).toBe(true);
    expect(d.line.mock.calls.filter(([, , x]) => x === right - 1)).toHaveLength(3);
    d.text.mockClear();
    drawParcelLevels(d as unknown as Drawing, { ...row, lfcPressure: null }, y(986));
    expect(d.text.mock.calls.map(([t]) => t)).toEqual(["LCL"]);
  });

  it.each([
    [[985.8, 700, 0, 2943], "SFC", "2943 m"],
    [[985.8, 965, 0, 184], "SFC – 184 m", null],
    [[870, 765, 950, 2000], "950 m – 2000 m", null],
  ] as const)("retains both inflow endpoints and signed ESRH for %j", (inflow, base, cap) => {
    const d = layerInk();
    drawLayers(d as unknown as Drawing, { ...data, inflow, metrics: { ...data.metrics, esrh: -19 } }, 184, false);
    const titles = d.text.mock.calls.map(([t]) => t);
    expect(titles).toContain(base);
    expect(d.line.mock.calls.some(([x1, a, x2, b]) => x1 === x2 && a === y(inflow[1]) && b === y(inflow[0]))).toBe(true);
    const readings = d.mono.mock.calls.map(([t]) => t);
    expect(readings).toContain("-19 m²/s²");
    if (cap) expect(readings).toContain(cap);
  });
});

describe("Beta wind and hazard labels", () => {
  it("breaks the descending trace at missing samples and points to its real endpoint", () => {
    const d = layerInk(), scale = skewGeometry(true);
    drawDescent(d as unknown as Drawing, [[610, -6], [700, 2], null, [805, 8], [960, 17]], scale);
    expect(d.c.moveTo.mock.calls).toEqual([[scale.x(-6, 610), y(610)], [scale.x(8, 805), y(805)]]);
    expect(d.c.lineTo.mock.calls).toEqual([[scale.x(2, 700), y(700)], [scale.x(17, 960), y(960)]]);
    expect(d.c.setLineDash.mock.lastCall).toEqual([[]]);
    expect(d.line.mock.calls[0]?.slice(0, 2)).toEqual([scale.x(17, 960), y(960)]);
  });

  it("joins the selected mover to the native bounds and the surface to the 500 m wind", () => {
    const d = layerInk(), draw = d as unknown as Drawing;
    const [base, cap, half] = data.inflowWinds;
    if (!base || !cap || !half) throw new Error("Missing near-surface wind inputs");
    for (const mover of ["right", "left"] as const) {
      const start = data.vectors[mover];
      if (!start) throw new Error("Missing mover");
      const geo = windGeometry(data, { vectors: mover }, false);
      const { px, py } = geo;
      d.line.mockClear();
      drawInflowRays(draw, data, geo);
      expect(d.line.mock.calls.map(call => call.slice(0, 5))).toEqual([
        [px(start[0]), py(start[1]), px(base[0]), py(base[1]), "inflow"],
        [px(start[0]), py(start[1]), px(cap[0]), py(cap[1]), "inflow"],
        [px(base[0]), py(base[1]), px(half[0]), py(half[1]), "descent"],
      ]);
    }
    d.line.mockClear();
    drawInflowRays(draw, data, windGeometry(data, { vectors: "none" }, false));
    drawInflowRays(draw, { ...data, inflow: null }, windGeometry(data, {}, false));
    expect(d.line).not.toHaveBeenCalled();
  });

  it("colors feathers, pennants and calm winds by height above the site", () => {
    const draw = layerInk();
    const d = draw as unknown as Drawing;
    const level = data.levels[0];
    if (!level) throw new Error("No test level");
    expect([0, 1000, 1001, 3001, 6001, 9001, 15500].map(m => windColor(d, m + 3700, 3700)))
      .toEqual(["temp", "temp", "lift", "dew", "water", "high", "high"]);
    expect(windColor(d, null, 0)).toBe("ink");
    windBarb(d, { ...level, windSpeed: 65, height: 7200 }, 3700);
    expect(draw.c.fillStyle).toBe("dew");
    expect(draw.c.fill).toHaveBeenCalledOnce();
    expect(draw.line.mock.calls.map(call => call[4])).toEqual(["dew", "dew", "dew"]);
    windBarb(d, { ...level, windSpeed: 0, windDirection: null, height: 3700 }, 3700);
    expect(draw.circle.mock.lastCall?.[3]).toBe("temp");
  });

  it("keeps the RM reading clear when the two inflow rays are nearly horizontal", () => {
    const winds = [[25, 10], [20, 30], [-20, 30], [-25, 11]] as const;
    const plot = parsed({ vectors: { ...data.vectors, right: [0, 10] },
      inflowWinds: [winds[0], winds[3], winds[1]] });
    plot.levels = plot.levels.slice(0, 4).map((level, i) => ({ ...level, wind: winds[i] ?? null }));
    const geo = windGeometry(plot, { frame: "right", vectors: "right" }, false);
    const d = { ...layerInk(), clip: vi.fn() };
    drawWinds(d as unknown as Drawing, plot, geo);
    const rm = d.text.mock.calls.find(([label]) => label.startsWith("RM "));
    if (!rm) throw new Error("Missing RM label");
    expect(Math.abs(rm[2] - geo.py(10))).toBeGreaterThan(14);
  });

  it("draws an elevated layer without a surface chord and skips a missing cap wind", () => {
    const [base, cap] = data.inflowWinds;
    const d = layerInk();
    for (const end of [cap, null]) {
      const plot = parsed({ inflow: [900, 700, 745, 2943], inflowWinds: [base, end, null] });
      d.line.mockClear();
      drawInflowRays(d as unknown as Drawing, plot, windGeometry(plot, {}, false));
      expect(d.line.mock.calls.map(ray => ray[4])).toEqual(end ? ["inflow", "inflow"] : ["inflow"]);
    }
  });

  it.each([[data.watchType, "PDS Tornado"], ["SVR", "Severe Thunderstorm"], ["MRGL TOR", "Marginal Tornado"],
    ["BLIZZARD", "Blizzard"], ["NONE", "None"], [null, "Tornado"]])("keeps %s separate from SharpTab", (watchType, title) => {
    const d = layerInk();
    drawHazard(d as unknown as Drawing, { ...data, watchType }, false);
    const titles = d.text.mock.calls.map(([t]) => t);
    expect(titles).toContain(title);
    expect(titles).toContain("SharpTab");
    expect(titles).toContain("Tornado");
  });
});
