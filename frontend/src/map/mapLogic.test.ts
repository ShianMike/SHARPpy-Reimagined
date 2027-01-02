import mapCatalogFixture from "@contracts/public/map/catalog.json";
import perModelFixtures from "@contracts/public/map/catalog.models.json";
import modelCatalogFixture from "@contracts/public/soundings/models.catalog.json";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import { resolveForecast } from "../features/forecast/useForecast";
import { parseMapCatalog } from "../lib/contracts/map";
import { parseModelCatalog } from "../lib/contracts/soundings";
import type { FieldFrame, SpcOutlook } from "../types/map";
import { ensembleMemberKey, nameMapParameter, parameterChoice } from "./mapParameters";
import { trimFieldCache } from "./mapQueries";
import { defaultProductFor, productOf, selectedVariant, variantKeyOf } from "./panelField";
import { hourAfter } from "./usePlayback";

const models = parseModelCatalog(modelCatalogFixture).models;
const catalog = parseMapCatalog(mapCatalogFixture);
const none = { modelKey: null, runTime: null, forecastHour: null };

describe("the forecast context", () => {
  it("starts on the field model's suggested run, its hours cut at the cycle's last", () => {
    const context = resolveForecast(models, catalog, none);
    expect(context?.model.key).toBe("hrrr");
    expect(context?.run).toBe("2026-10-04T16:00:00Z");
    expect(context?.fieldsAvailable).toBe(true);
    // A 16Z HRRR run stops at F018 (catalog maxForecastHours[16]).
    expect(context?.hours.at(-1)).toBe(18);
    expect(context?.validTime).toBe("2026-10-04T16:00:00Z");
  });

  it("offers 48 hours on a synoptic run, and clamps a later hour to the run's last", () => {
    const run = "2026-10-04T12:00:00Z";
    expect(resolveForecast(models, catalog, { ...none, runTime: run })?.hours.at(-1)).toBe(48);
    const clamped = resolveForecast(models, catalog, { ...none, runTime: "2026-10-04T16:00:00Z", forecastHour: 30 });
    expect(clamped?.hour).toBe(18);
    expect(clamped?.validTime).toBe("2026-10-05T10:00:00Z");
  });

  it("keeps another model's own hours, without map fields, and ignores unknown choices", () => {
    const gfs = resolveForecast(models, catalog, { ...none, modelKey: "gfs" });
    expect(gfs?.fieldsAvailable).toBe(false);
    expect(gfs?.hours.at(-1)).toBe(384);
    expect(resolveForecast(models, catalog, { modelKey: "nope", runTime: "1999-01-01T00:00:00Z", forecastHour: 7 })).toMatchObject({
      model: { key: "hrrr" },
      run: "2026-10-04T16:00:00Z",
      hour: 7,
    });
    expect(resolveForecast(models, undefined, none)?.fieldsAvailable).toBe(false);
    expect(resolveForecast([], catalog, none)).toBeNull();
  });

  it("steps through the hours, looping only when asked", () => {
    const hours = [0, 1, 2, 3];
    expect(hourAfter(hours, 1, 1, false)).toBe(2);
    expect(hourAfter(hours, 3, 1, false)).toBeNull();
    expect(hourAfter(hours, 3, 1, true)).toBe(0);
    expect(hourAfter(hours, 0, -1, true)).toBe(3);
    expect(hourAfter(hours, 9, 1, true)).toBe(0);
  });

  it("offers only complete intervals for selected guidance and keeps guidance opt-in for split maps", () => {
    const refs = parseMapCatalog({ ...perModelFixtures.refs, products: perModelFixtures.refs.products.map((product) => ({
      ...product,
      ...(product.category !== "Guidance" ? {} : { forecastHours: product.key.endsWith("-24h") ? [36, 60] : [4, 5, 36, 60] }),
    })) });
    const choice = { modelKey: "refs", runTime: "2026-10-04T12:00:00Z", forecastHour: 1 };
    expect(resolveForecast(models, refs, choice)?.hour).toBe(1);
    expect(resolveForecast(models, refs, choice, ["grefs-wind-4h"])).toMatchObject({ hours: [4, 5, 36, 60], hour: 4 });
    expect(resolveForecast(models, refs, choice, ["grefs-wind-4h", "grefs-tor-24h"])).toMatchObject({ hours: [36, 60], hour: 36 });
    expect(defaultProductFor(refs, 1)?.category).toBe("Surface");
    expect([0, 1, 2, 3].map((panel) => defaultProductFor(refs, panel)?.category)).not.toContain("Guidance");
  });
});

describe("panel products", () => {
  it("pairs ensemble means with spread and keeps an explicit member selection", () => {
    for (const fixture of [perModelFixtures.gefs, perModelFixtures.aigefs, perModelFixtures["icon-d2-eps"], perModelFixtures.naefs]) {
      const ensemble = parseMapCatalog(fixture);
      expect([0, 1, 2, 3].map((panel) => productOf(ensemble, null, panel)?.key))
        .toEqual(["tmp-2m", "temp-spread", "wind-10m", "mslp"]);
    }
    const key = "tmp-2m-member-30";
    const member = productOf(parseMapCatalog(perModelFixtures.aigefs), key, 1);
    expect(selectedVariant(member, key)?.key).toBe(key);
    const wind = productOf(parseMapCatalog(perModelFixtures.aigefs), "hgt-wind-500", 0);
    const pressure = productOf(parseMapCatalog(perModelFixtures.naefs), "mslp", 0);
    if (wind === null || pressure === null) throw new Error("Missing wind or pressure fixture");
    expect(parameterChoice(wind, key)).toBe("hgt-wind-500-member-30");
    expect(ensembleMemberKey("mslp", key)).toBe("mslp-member-30");
    expect(ensembleMemberKey("mslp", "prate-snow")).toBe("mslp");
    expect(parameterChoice(pressure, key)).toBe("mslp-member-30");
    const humidity = productOf(parseMapCatalog(perModelFixtures.naefs), "rh-2m", 0);
    if (humidity === null) throw new Error("Missing humidity fixture");
    expect(parameterChoice(humidity, "tmp-2m-member-31")).toBe("rh-2m");
  });

  it("resolves GEFS precipitation by published interval for control and perturbed members", () => {
    const gefs = parseMapCatalog(perModelFixtures.gefs);
    const choice = { ...none, modelKey: "gefs", forecastHour: 384 };
    const short = resolveForecast(models, gefs, choice, ["qpf-3h-member-30"]);
    expect(short?.hours.slice(0, 3)).toEqual([3, 9, 15]);
    expect(short?.hour).toBe(237);
    const long = resolveForecast(models, gefs, choice, ["qpf-6h-member-00"]);
    expect(long?.hours.slice(0, 3)).toEqual([6, 12, 18]);
    expect(long?.hour).toBe(384);
  });

  it("keeps a shared parameter when a new model lacks the selected member", () => {
    const selected = "hgt-wind-500-member-30";
    for (const fixture of [perModelFixtures.gfs, perModelFixtures["ecmwf-ifs-9km"],
      perModelFixtures["openmeteo-ecmwf-ifs025"], perModelFixtures["icon-d2-eps"], perModelFixtures.reps]) {
      const product = productOf(parseMapCatalog(fixture), selected, 0);
      expect(product?.key).toBe("hgt-wind-500");
      if (product === null) throw new Error("Missing 500 mb wind");
      expect(variantKeyOf(product, selected)).toBe("hgt-wind-500");
    }
    const uk = parseMapCatalog(perModelFixtures["mogreps-uk"]);
    expect(resolveForecast(models, uk, { ...none, forecastHour: 0 }, [selected])?.hour).toBe(1);
    const global = parseMapCatalog(perModelFixtures["mogreps-g"]);
    expect(resolveForecast(models, global, { ...none, forecastHour: 192 }, ["qpf-1h-member-30"])?.hour).toBe(132);
  });

  it("respects screen heights and the published precipitation intervals for members", () => {
    const uk = parseMapCatalog(perModelFixtures["mogreps-uk"]);
    const temperature = productOf(uk, "tmp-2m", 0);
    if (temperature === null) throw new Error("Missing UK temperature fixture");
    expect(nameMapParameter(temperature, uk.fieldModel).label).toContain("1.5 m");
    const global = parseMapCatalog(perModelFixtures["mogreps-g"]);
    const choice = { modelKey: global.fieldModel, runTime: "2026-12-30T00:00:00Z", forecastHour: 240 };
    const ctx = resolveForecast(models, global, choice, ["qpf-1h-member-18"]);
    expect(ctx?.hours[0]).toBe(1);
    expect(ctx?.hours.at(-1)).toBe(132);
    expect(ctx?.hour).toBe(132);
    const late = resolveForecast(models, global, { ...choice, forecastHour: 132 }, ["qpf-3h-member-18"]);
    expect(late?.hour).toBe(132);
    expect(late?.hours).toEqual([
      ...Array.from({ length: 130 }, (_, i) => 3 + i),
      ...Array.from({ length: 36 }, (_, i) => 135 + 3 * i),
    ]);
    expect(resolveForecast(models, global, choice, ["wind-10m-member-18"])?.hour).toBe(240);
  });

  it("replaces a removed product selection with each panel's default", () => {
    for (const panel of [0, 1, 2, 3]) {
      expect(productOf(catalog, "4lftx", panel)).toBe(defaultProductFor(catalog, panel));
    }
  });

  it("gives each panel the first product of a different category, and honours a listed choice", () => {
    const keys = [0, 1, 2, 3].map((panel) => defaultProductFor(catalog, panel)?.category);
    expect(keys[0]).toBe(catalog.products.find((p) => p.key === catalog.defaultProduct)?.category);
    expect(new Set(keys).size).toBe(4);
    expect(productOf(catalog, "tmp-2m", 2)?.key).toBe("tmp-2m");
    expect(productOf(catalog, "lftx", 2)?.key).toBe("lftx");
    expect(productOf(catalog, "not-listed", 0)?.key).toBe(catalog.defaultProduct);
    expect(productOf(undefined, "tmp-2m", 0)).toBeNull();
  });

  it("resolves a variant to its parent field and falls back to the default variant", () => {
    const refs = parseMapCatalog(perModelFixtures.refs);
    const field = refs.products.find((product) => product.variants !== undefined);
    const minimum = field?.variants?.find((variant) => variant.label === "Ensemble Minimum");
    const maximum = field?.variants?.find((variant) => variant.label === "Ensemble Maximum");
    if (field === undefined || minimum === undefined || maximum === undefined) {
      throw new Error("Missing REFS field variants");
    }
    expect(productOf(refs, maximum.key, 0)).toBe(field);
    expect(selectedVariant(field, maximum.key)).toEqual(maximum);
    expect(selectedVariant(field, "unknown")).toEqual({ key: field.key, label: "Ensemble Mean" });
    expect(variantKeyOf(field, minimum.key)).toBe(minimum.key);
  });
});

describe("map query helpers", () => {
  const outlook = (validFrom: string, validTo: string, covers = true): SpcOutlook => ({
    product: "cat",
    validTime: validFrom,
    outlook: { title: "", subtitle: "", validFrom, validTo, issued: null, covers, sourceUrl: "", attribution: "", areas: [] },
  });

  it("budgets raw cells and both render modes, dropping the oldest unobserved field frames", () => {
    const client = new QueryClient();
    const frame = (cells: number) => ({ cells: new Uint16Array(cells) }) as unknown as FieldFrame;
    [1, 2, 3].forEach((hour) => {
      client.setQueryData(["fields", "refc", "run", hour], frame(500), { updatedAt: hour * 1000 });
    });
    client.setQueryData(["outlooks", "cat", "t"], outlook("a", "b"));
    trimFieldCache(client, 10000);
    expect(client.getQueryData(["fields", "refc", "run", 1])).toBeUndefined();
    expect(client.getQueryData(["fields", "refc", "run", 2])).toBeDefined();
    expect(client.getQueryData(["fields", "refc", "run", 3])).toBeDefined();
    expect(client.getQueryData(["outlooks", "cat", "t"])).toBeDefined();
    client.clear();
  });

  it("reserves the incoming frame without evicting a visible panel's frame", () => {
    const client = new QueryClient();
    const frame = { cells: new Uint16Array(500) } as unknown as FieldFrame;
    [1, 2, 3].forEach((hour) => {
      client.setQueryData(["fields", "refc", "run", hour], frame, { updatedAt: hour * 1000 });
    });
    const observer = new QueryObserver(client, { queryKey: ["fields", "refc", "run", 1], enabled: false });
    const unsubscribe = observer.subscribe(() => undefined);
    try {
      trimFieldCache(client, 10000, frame);
      expect(client.getQueryData(["fields", "refc", "run", 1])).toBe(frame);
      expect(client.getQueryData(["fields", "refc", "run", 2])).toBeUndefined();
      expect(client.getQueryData(["fields", "refc", "run", 3])).toBeUndefined();
    } finally { unsubscribe(); client.clear(); }
  });

  it("budgets compact winds with fields and protects contours used by another panel", () => {
    const client = new QueryClient();
    const lines = { wind: { data: new Uint16Array(500) }, segments: [] };
    const old = ["contours", "hgt-wind-300", "run", 1], active = ["contours", "hgt-wind-300", "run", 2];
    client.setQueryData(old, lines, { updatedAt: 1000 });
    client.setQueryData(active, lines, { updatedAt: 2000 });
    const observer = new QueryObserver(client, { queryKey: active, enabled: false });
    const unsubscribe = observer.subscribe(() => undefined);
    try {
      trimFieldCache(client, 6000, { cells: new Uint16Array(500) } as unknown as FieldFrame);
      expect(client.getQueryData(old)).toBeUndefined();
      expect(client.getQueryData(active)).toBeDefined();
    } finally { unsubscribe(); client.clear(); }
  });
});
