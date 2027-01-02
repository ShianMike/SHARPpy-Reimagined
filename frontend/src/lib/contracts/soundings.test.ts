import analysisExample from "@contracts/public/soundings/analysis.example.json";
import modelCatalog from "@contracts/public/soundings/models.catalog.json";
import summaryExample from "@contracts/public/soundings/summary.example.json";
import summaryBox from "@contracts/public/soundings/summary.box.json";
import summaryMultiTime from "@contracts/public/soundings/summary.multi-time.json";
import { describe, expect, it } from "vitest";
import { ContractError } from "./guards";
import {
  parseModelCatalog,
  parsePng,
  parseSoundingAnalysis,
  parseSoundingSummary,
} from "./soundings";

/** A deep copy that a test may change. */
function edit(value: unknown, change: (copy: Record<string, unknown>) => void): unknown {
  const copy = structuredClone(value) as Record<string, unknown>;
  change(copy);
  return copy;
}

describe("sounding contracts", () => {
  it("parses the exported fixtures without changing them", () => {
    expect(parseModelCatalog(modelCatalog)).toEqual(modelCatalog);
    expect(parseSoundingSummary(summaryExample)).toEqual(summaryExample);
    expect(parseSoundingSummary(summaryMultiTime)).toEqual(summaryMultiTime);
    expect(parseSoundingSummary(summaryBox)).toEqual(summaryBox);
    expect(parseSoundingAnalysis(analysisExample)).toEqual(analysisExample);
  });

  it("rejects malformed box metadata at the response boundary", () => {
    for (const patch of [{ selectedColumns: 0 }, { validColumns: 100 }, { widthKm: NaN },
      { bounds: { west: -97, east: -98, south: 36, north: 35 } }, { coverage: [] },
      { timings: { totalMs: -1 } }, { extra: true }]) {
      expect(() => parseSoundingSummary({ ...summaryBox, box: { ...summaryBox.box, ...patch } })).toThrow(ContractError);
    }
  });

  it("keeps the shapes the views rely on", () => {
    const analysis = parseSoundingAnalysis(analysisExample);
    for (const table of [analysis.parcelTable, analysis.motionTable]) {
      expect(table.title.length).toBeGreaterThan(0);
      for (const row of table.rows) {
        expect(row.values).toHaveLength(table.columns.length);
      }
    }
    const multi = parseSoundingSummary(summaryMultiTime);
    expect(multi.times).toHaveLength(multi.timeCount);
    const models = parseModelCatalog(modelCatalog).models;
    expect(models.find((model) => model.key === "naefs")?.members).toHaveLength(50);
    const hrrr = models.find((model) => model.key === "hrrr");
    expect(hrrr?.outline.length).toBeGreaterThan(100);
    expect(hrrr?.recentRuns).toContain(hrrr?.suggestedRun);
  });

  it.each([
    ["an extra summary key", () => parseSoundingSummary(edit(summaryExample, (c) => (c.extra = 1)))],
    ["a latitude out of range", () => parseSoundingSummary(edit(summaryExample, (c) => (c.latitude = 91)))],
    ["an unknown kind", () => parseSoundingSummary(edit(summaryExample, (c) => (c.kind = "radar")))],
    [
      "a row with the wrong number of values",
      () =>
        parseSoundingAnalysis(
          edit(analysisExample, (c) => {
            const table = c.parcelTable as { rows: { values: unknown[] }[] };
            table.rows[0]?.values.pop();
          }),
        ),
    ],
    ["a non-finite value", () => parseSoundingAnalysis(edit(analysisExample, (c) => (c.hazard = 3)))],
    [
      "a model with too many members",
      () => parseModelCatalog(edit(modelCatalog, (c) => {
        const models = c.models as { key: string; members: string[] }[];
        models.find((model) => model.key === "naefs")?.members.push("51");
      })),
    ],
    [
      "a model with invalid cycle limits",
      () => parseModelCatalog(edit(modelCatalog, (c) => {
        const models = c.models as { maxForecastHours: unknown[] }[];
        models[0]?.maxForecastHours.splice(0, 1);
      })),
    ],
    [
      "a model with no runs",
      () =>
        parseModelCatalog(
          edit(modelCatalog, (c) => {
            const models = c.models as { recentRuns: unknown[] }[];
            if (models[0] !== undefined) {
              models[0].recentRuns = [];
            }
          }),
        ),
    ],
  ])("rejects %s", (_name, parse) => {
    expect(parse).toThrow(ContractError);
  });

  it("snapshots just the PNG view even if the source is reused", async () => {
    const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    for (const buffer of [new ArrayBuffer(20), new SharedArrayBuffer(20)]) {
      const view = new Uint8Array(buffer, 3, png.length);
      view.set(png);
      const image = parsePng(view);
      view.fill(0);
      expect(Array.from(new Uint8Array(await image.arrayBuffer()))).toEqual(png);
    }
  });

  it("accepts PNG bytes in every form Tauri may deliver, and nothing else", () => {
    const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    for (const value of [Uint8Array.from(png).buffer, Uint8Array.from(png), png]) {
      const blob = parsePng(value);
      expect(blob.type).toBe("image/png");
      expect(blob.size).toBe(png.length);
    }
    expect(() => parsePng(Uint8Array.from([1, 2, 3]))).toThrow(ContractError);
    for (const byte of [393, -119, 137.1, NaN]) {
    expect(() => parsePng([byte, ...png.slice(1)])).toThrow(ContractError);
  }
  expect(() => parsePng("iVBOR")).toThrow(ContractError);
  });
});
