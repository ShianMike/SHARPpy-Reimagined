import { describe, expect, it } from "vitest";
import type { SeverePlot } from "../../../types/soundingPlot";
import { sheetHeight, skewGeometry, top, W, y, type Drawing } from "./drawing";
import { severeCharts } from "./heightCharts";
import { inspectionFor } from "./inspection";
import { drawLayers } from "./layers";
import { mapBounds } from "./locator";
import { data, layerInk, parsed } from "./plotFixture";
import { profileAxes, type Mover } from "./profileAxes";
import { renderScale } from "./render";
import { lowerTable } from "./tables";
import { windGeometry } from "./winds";

function chart(mover: Mover, severe: Partial<SeverePlot> = {}) {
  const ink = { ...layerInk(), light: true };
  const plot = { ...data, severe: { ...data.severe, ...severe } };
  lowerTable(ink as unknown as Drawing, plot, false);
  severeCharts(ink as unknown as Drawing, plot, mover);
  return ink;
}

describe("Beta height charts", () => {
  it("rejects misplaced levels, impossible percentages, and crossed reference ranges", () => {
    const change = (fields: Record<string, unknown>) => parsed({ severe: { ...data.severe, ...fields } });
    expect(() => change({ streamwise: [[0, -101, null]] })).toThrow(/streamwise/);
    expect(() => change({ relative: [[0, 1, null], [0, 2, null]] })).toThrow(/relative/);
    expect(() => change({ potential: [[12.25, 300, 360]] })).toThrow(/potential/);
    expect(() => change({ stepwise: [[0, null]] })).toThrow(/stepwise/);
    expect(() => change({ shipRanges: [["small", [0, 2, 1, 3]]] })).toThrow(/shipRanges/);
    expect(change({ streamwise: [[0, -100, null], [0.1, 0, 100]] }).severe.streamwise)
      .toEqual([[0, -100, null], [0.1, 0, 100]]);
  });

  it("sets the four height plots beside the summary without flattening the profiles", () => {
    const d = chart(1);
    const plots = d.rect.mock.calls.filter(([, , , , fill]) => fill === d.plot);
    expect(plots).toHaveLength(4);
    expect(sheetHeight(false)).toBe(1440);
    for (const [left, start, width, height] of plots) {
      expect(left).toBeGreaterThan(W / 2);
      expect(left + width).toBeLessThan(W);
      expect(start).toBeLessThan(sheetHeight(true));
      expect(height / width).toBeGreaterThan(1.7);
      expect(start + height).toBeLessThanOrEqual(sheetHeight(false) - 40);
    }
    expect(d.c.strokeRect).toHaveBeenCalledTimes(2);
    expect(d.heading.mock.calls.map(([name]) => name)).toEqual([
      "Moisture", "Lapse Rates", "Stability", "Storm Motion", "Composites & Indices", "Possible Hazard",
      "Significant Hail", "Streamwiseness", "Storm-Relative Wind", "Potential Temperature", "Stepwise CIN & CAPE",
    ]);
  });

  it("aligns all 18 indices in a continuous two-column table", () => {
    const d = chart(1);
    const indices = d.text.mock.calls.filter(([, x, y]) => (x === 34 || x === 290) && y > 1140);
    expect(indices.map(([label]) => label)).toEqual([
      "STP Effective", "STP Fixed", "SCP", "EHI 0–1 km", "EHI 0–3 km", "NSTP", "VGP", "LSCP", "Peskov Index",
      "SHIP", "LRGHAIL", "MOSHE", "SWEAT", "MCS Index", "DCP", "SigSvr", "TEI", "NCAPE",
    ]);
    const rows = indices.slice(0, 9).map(([, , y]) => y);
    expect(indices.slice(9).map(([, , y]) => y)).toEqual(rows);
    const first = Math.min(...rows), last = Math.max(...rows);
    expect(rows).toEqual(Array.from({ length: 9 }, (_, i) => first + 30 * i));
    expect(d.line.mock.calls.some(([x, y, end]) => x === 34 && end > x && y >= first && y <= last)).toBe(false);
    expect(last).toBeLessThan(sheetHeight(false) - 30);
  });

  it("pairs each new native index with its units and distinguishes missing from zero", () => {
    const readings = (nstp: number | null) => {
      const d = chart(1, { nstp, dcp: 1.76, sigSvr: 45678.4, tei: 23.8 });
      return Object.fromEntries(d.text.mock.calls
        .filter(([label]) => ["NSTP", "DCP", "SigSvr", "TEI"].includes(label))
        .map(([label, x, y]) => [label, d.mono.mock.calls.find(([, a, b]) => a > x && a < x + 256 && b === y)?.[0]]));
    };
    expect(readings(null)).toEqual({ NSTP: "—", DCP: "1.8", SigSvr: "45678 m³/s³", TEI: "24 K" });
    expect(readings(0).NSTP).toBe("0.0");
    expect(readings(2.42).NSTP).toBe("2.4");
  });

  it.each([1, 2] as const)("moves streamwise readings off the trace for mover %i", mover => {
    const d = chart(mover, { streamwise: [[0.5, 100, -38], [1, 0, -71], [3, -57, 100]] });
    const rows = d.mono.mock.calls.filter(([v, x]) => x > W / 2 && v.endsWith("%"));
    expect(rows.map(([v]) => v)).toEqual(mover === 1 ? ["100%", "0%", "57%"] : ["38%", "71%", "100%"]);
    const field = d.rect.mock.calls.find(([, , , , fill]) => fill === d.plot);
    if (!field) throw new Error("Streamwise field missing");
    for (const [, x, , , , , width] of rows) expect(x - (width ?? 0) - field[0] - field[2]).toBeGreaterThanOrEqual(10);
    expect(d.text.mock.calls.map(([value]) => value)).toContain(mover === 1 ? "RM · kt" : "LM · kt");
  });

  it("leaves unavailable profiles blank and never joins a broken curve", () => {
    const d = chart(2, { streamwise: [[0, 32, null]], relative: [], potential: [[0, null, null]], stepwise: [] });
    expect(d.text.mock.calls.filter(([v]) => v === "No Data")).toHaveLength(4);
    expect(d.c.stroke).not.toHaveBeenCalled();
    const gap = chart(1, { streamwise: [], relative: [], stepwise: [],
      potential: [[0, 280, 290], [0.25, 284, 294], [0.5, null, null], [0.75, 288, 298], [1, 290, 300]] });
    expect(gap.c.fill).toHaveBeenCalledTimes(2);
    expect(gap.c.moveTo).toHaveBeenCalledTimes(6);
  });

  it("includes later extremes, uses the chosen wind series and allows large SHIP", () => {
    const plots = [data, { ...data, metrics: { ...data.metrics, ship: 8.7 }, severe: { ...data.severe,
      relative: [[0, 112, 18] as const], stepwise: [[0, -500, 5100] as const], potential: [[0, 245, 372] as const] } }];
    const rm = profileAxes(plots, 1);
    expect(rm.hail.max).toBeGreaterThanOrEqual(8.7);
    expect(rm.stepwise.min).toBeLessThanOrEqual(-500);
    expect(rm.stepwise.max).toBeGreaterThanOrEqual(5100);
    expect(rm.potential.min).toBeLessThanOrEqual(245);
    expect(rm.potential.max).toBeGreaterThanOrEqual(372);
    expect(rm.relative.max).toBeGreaterThanOrEqual(112);
    expect(profileAxes(plots, 2).relative.max).toBeLessThan(112);
  });

  it("labels actual and zero growth-zone energy, preserving a missing value and Winter", () => {
    for (const [value, winter, expected] of [[942, false, "942 J/kg"], [0, false, "0 J/kg"],
      [null, false, null], [942, true, null]] as const) {
      const d = layerInk();
      drawLayers(d as unknown as Drawing, { ...data, severe: { ...data.severe, hgzCape: value } }, 184, winter);
      const readings = d.mono.mock.calls.map(([s]) => s).filter(s => s.endsWith(" J/kg"));
      expect(readings).toEqual(expected === null ? [] : [expected]);
    }
  });

  it.each([true, false])("keeps the locator, hit targets and animation geometry in sync, winter=%s", winter => {
    const height = sheetHeight(winter);
    const geo = windGeometry(data, {}, winter);
    const linked = inspectionFor(data, geo, true, skewGeometry(true), winter);
    expect(mapBounds(winter).top * height).toBeCloseTo(top);
    expect((linked.points.find(v => v.id === "tmpc:0")?.y ?? 0) * height).toBeCloseTo(y(985.8));
    expect(linked.beta.knotsPerY * geo.scale).toBeCloseTo(-height);
    for (const quality of ["hd", "uhd"] as const) {
      const factor = renderScale(quality, winter, true);
      expect(Number.isInteger(height * factor)).toBe(true);
      expect(W * factor * height * factor).toBeLessThanOrEqual(16 * 1024 * 1024);
      expect(W * renderScale(quality, winter, false)).toBe(quality === "hd" ? 4096 : 5120);
    }
  });
});
