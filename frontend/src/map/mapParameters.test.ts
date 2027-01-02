import hrrrCatalog from "@contracts/public/map/catalog.json";
import modelCatalogs from "@contracts/public/map/catalog.models.json";
import { expect, it } from "vitest";
import { parseMapCatalog } from "../lib/contracts/map";
import type { FieldProduct } from "../types/map";
import { coreMapParameters, groupMapParameters, nameMapParameter, normalizeParameterSearch, parameterChoice } from "./mapParameters";

const catalogs = [hrrrCatalog, ...Object.values(modelCatalogs)].map((catalog) => parseMapCatalog(catalog));

function parameter(model: string, key: string): FieldProduct {
  const product = catalogs.find((catalog) => catalog.fieldModel === model)?.products.find((entry) => entry.key === key);
  if (product === undefined) throw new Error(`Missing ${model} ${key} fixture`);
  return nameMapParameter(product, model);
}

const orderedKeys = (products: readonly FieldProduct[]): string[] =>
  groupMapParameters(products).flatMap((group) => group.products.map((product) => product.key));

it("starts each ensemble on its compact set, independent of catalog order", () => {
  const counts: Record<string, number> = {
    gefs: 22, aigefs: 14, hgefs: 14, naefs: 16, reps: 17, pearp: 30,
    "icon-eps": 10, "icon-eu-eps": 12, "icon-d2-eps": 20,
    "mogreps-g": 27, "mogreps-uk": 26, refs: 33, "refs-m1": 39, "refs-m5": 39,
  };
  for (const [model, count] of Object.entries(counts)) {
    const products = catalogs.find((catalog) => catalog.fieldModel === model)?.products ?? [];
    const core = coreMapParameters(model, products.toReversed());
    expect(core, model).toHaveLength(count);
    expect(core.some((p) => p.key === "tmp-2m"), model).toBe(true);
    expect(coreMapParameters(model, core)).toBe(core);
    expect(products.length).toBeGreaterThan(count);
  }
  const icon = catalogs.find((catalog) => catalog.fieldModel === "icon-d2-eps")?.products ?? [];
  expect(orderedKeys(coreMapParameters("icon-d2-eps", icon)).slice(0, 3))
    .toEqual(["hgt-wind-500", "hgt-wind-700", "hgt-wind-850"]);
  const hrrr = parseMapCatalog(hrrrCatalog);
  expect(coreMapParameters(hrrr.fieldModel, hrrr.products)).toBe(hrrr.products);
  const subset = [parameter("gefs", "tmp-500")];
  expect(coreMapParameters("gefs", subset)).toBe(subset);
});

it("gives every model the same relative order and retains all of its products", () => {
  const allProducts = new Map(catalogs.flatMap((catalog) => catalog.products.map((product) => [product.key, product] as const)));
  const sharedOrder = orderedKeys([...allProducts.values()]);
  const levels = sharedOrder.filter((key) => key.startsWith("hgt-wind-"));
  expect(levels).toContain("hgt-wind-1");
  expect(levels).toContain("hgt-wind-225");
  expect(sharedOrder.slice(0, levels.length)).toEqual(levels.toSorted((a, b) => Number(a.slice(9)) - Number(b.slice(9))));
  expect(sharedOrder.filter((key) => /^qpf-\d+h$/u.test(key))).toEqual([
    "qpf-1h", "qpf-3h", "qpf-6h", "qpf-12h", "qpf-24h", "qpf-48h", "qpf-120h",
  ]);
  for (const { fieldModel, products } of catalogs) {
    const membership = new Set(products.map(({ key }) => key));
    const reversed = products.toReversed();
    expect(orderedKeys(reversed), fieldModel).toEqual(sharedOrder.filter((key) => membership.has(key)));
    expect(reversed).toEqual(products.toReversed());
  }
});

it("uses shared labels and toolbar names for equivalent fields", () => {
  const totalNames = catalogs.flatMap(({ fieldModel, products }) => products
    .filter((product) => product.key === "apcp")
    .map((product) => nameMapParameter(product, fieldModel)));
  expect(new Set(totalNames.map((product) => product.label))).toEqual(new Set(["Total Precipitation"]));
  expect(new Set(totalNames.map((product) => product.shortLabel))).toEqual(new Set(["Total QPF"]));
  expect(parameter("hrrr", "gust").label).toBe(parameter("hrdps", "gust").label);
  expect(parameter("rap", "tmp-2m").label).toBe(parameter("gfs", "tmp-2m").label);
  expect(parameter("hrrr", "tmp-2m-wind")).toMatchObject({
    label: "2 m AGL Temperature, 10 m AGL Wind",
    shortLabel: "2 m Temp, Wind",
  });
  expect(parameter("gfs", "tmp-2m-wind").label).toBe(parameter("hrrr", "tmp-2m-wind").label);
  expect(parameter("hrrr", "dpt-2m-wind")).toMatchObject({
    label: `${parameter("hrrr", "dpt-2m").label}, 10 m AGL Wind`,
    shortLabel: "2 m Dewpt, Wind",
  });
  expect(parameter("gfs", "dpt-2m-wind").label).toBe(parameter("hrrr", "dpt-2m-wind").label);
  const hrrrKeys = orderedKeys(catalogs[0]?.products ?? []);
  expect(hrrrKeys.indexOf("tmp-2m-wind")).toBe(hrrrKeys.indexOf("tmp-2m") + 1);
  expect(hrrrKeys.indexOf("dpt-2m-wind")).toBe(hrrrKeys.indexOf("dpt-2m") + 1);
});

it("keeps averaging periods, ensemble statistics, and extra overlays explicit", () => {
  expect(parameter("gfs", "prate-ptype").label).toBe(parameter("ecmwf-ifs-9km", "prate-ptype").label);
  expect(parameter("openmeteo-icon-global", "prate-ptype").label).toContain("3 h Average Rate");
  expect(parameter("gdps", "prate-ptype").label).toBe(parameter("hrdps", "prate-ptype").label);
  expect(parameter("rdps", "prate-ptype")).toMatchObject({
    label: "Precipitation Type, 6 h Average Rate, 1000–500 mb Thickness", minimumForecastHour: 6,
  });
  expect(parameter("refs-m1", "qpf-1h-ptype")).toMatchObject({
    label: "Precipitation Type, 1 h Average Rate, 1000–500 mb Thickness", palette: { units: "in/h" },
  });
  expect(parameter("refs", "qpf-1h-ptype")).toMatchObject({
    label: "Precipitation Type, 1 h QPF (Ensemble Mean), 1000–500 mb Thickness", palette: { units: "in" },
  });
  expect(parameter("refs", "qpf-6h").shortLabel).toBe("6 h QPF Mean");
  expect(parameter("hrdps", "qpf-6h").shortLabel).toBe("6 h QPF");
  expect(parameter("rdps", "prate-snow").label).toBe("Snow Rate (1 h Average)");
  expect(parameter("gdps", "prate-snow").label).toBe("Snow Rate (3 h Average)");
  expect(parameter("ecmwf-ifs-9km", "gust").label).toBe("10 m AGL Wind Gust (Interval Max)");
  expect(parameter("refs", "tmp-2m").label).toBe("2 m AGL Temperature, MSLP, 10 m Wind");
  expect(parameter("refs", "pwat").label).toContain(", 700 mb Wind");
  expect(parameter("openmeteo-icon-global", "mslp").label).toBe("Mean Sea-Level Pressure, 10 m Wind");
  const stats = catalogs.find((catalog) => catalog.fieldModel === "refs")?.products.find((entry) => entry.variants !== undefined);
  if (stats === undefined) throw new Error("Missing ensemble variants fixture");
  expect(nameMapParameter(stats, "refs").variants).toBe(stats.variants);
});

it("keeps PEARP member keys across all available fields and respects source limits", () => {
  const pearp = parseMapCatalog(modelCatalogs.pearp).products;
  const keys = new Set(pearp.map((p) => p.key));
  for (const source of [modelCatalogs["ecmwf-ifs-9km"], modelCatalogs["openmeteo-ecmwf-ifs025"]]) {
    expect(parseMapCatalog(source).products.filter((p) => !keys.has(p.key))).toEqual([]);
  }
  expect(parseMapCatalog(modelCatalogs.gfs).products.filter((p) => !keys.has(p.key)).map((p) => p.key).sort())
    .toEqual(["refc", "refd-1km", "sbcin"]);
  const members = Array.from({ length: 35 }, (_, n) => "-member-" + String(n).padStart(2, "0"));
  expect(pearp.filter((p) => p.variants === undefined).map((p) => p.key)).toEqual(["temp-spread"]);
  for (const product of pearp.filter((p) => p.variants !== undefined)) {
    expect(product.variants?.map((v) => v.key)).toEqual([product.key, ...members.map((suffix) => product.key + suffix)]);
    expect(product.variants?.[0]?.label).toBe(product.key.startsWith("ptype-") ? "Most likely" : "Mean");
    expect(parameterChoice(product, "tmp-2m-member-34")).toBe(product.key + "-member-34");
    expect(parameterChoice(product, "tmp-2m-member-00")).toBe(product.key + "-member-00");
  }
  expect(parameterChoice(parameter("pearp", "temp-spread"), "tmp-2m-member-01")).toBe("temp-spread");
  expect(parameter("pearp", "terrain").forecastHours).toEqual([0]);
  expect(parameter("pearp", "ptype-1h").forecastHours?.at(-1)).toBe(48);
  expect(parameter("pearp", "qpf-24h").minimumForecastHour).toBe(24);
  expect(parameter("pearp", "prate-ptype").label).toContain("3 h");
});

it("only offers members and statistics supplied for each field", () => {
  for (const [model, first, last] of [
    ["gefs", 0, 30], ["aigefs", 0, 30], ["hgefs", 0, 61], ["naefs", 1, 50],
    ["reps", 0, 20], ["icon-eps", 1, 40], ["icon-eu-eps", 1, 40], ["icon-d2-eps", 1, 20],
    ["mogreps-g", 1, 18], ["mogreps-uk", 1, 3],
  ] as const) {
    const input = parameter(model, "tmp-2m");
    const products = catalogs.find((catalog) => catalog.fieldModel === model)?.products;
    if (products === undefined) throw new Error("Missing fixture for " + model);
    expect(input.variants).toHaveLength(last - first + 2);
    for (const product of products) {
      if (product.key === "temp-spread" || product.category === "Guidance") {
        expect(product.variants).toBeUndefined();
        continue;
      }
      const limit = model === "naefs" && ["dpt-2m", "rh-2m", "dpt-2m-wind", "thetae-2m", "omega-850", "cloud-total", "lw-up", "lw-up-top"].includes(product.key) ? 30 : last;
      const variants = product.variants;
      expect(variants?.length, model + " " + product.key).toBe(limit - first + 2);
      expect(variants?.[0]?.key).toBe(product.key);
      expect(variants?.[1]?.key).toBe(product.key + "-member-" + String(first).padStart(2, "0"));
      const member = "-member-" + String(limit).padStart(2, "0");
      expect(parameterChoice(product, "tmp-2m" + member)).toBe(product.key + member);
    }
  }
  expect(parameter("hgefs", "tmp-2m").variants?.[31]?.label).toBe("GEFS 30");
  expect(parameter("hgefs", "tmp-2m").variants?.[32]?.label).toBe("AIGEFS 00");
  expect(parameter("naefs", "tmp-2m").variants?.[31]?.label).toBe("GEPS 01");
  expect(parameter("naefs", "cloud-total").variants?.[0]?.label).toBe("GEFS mean");
  expect(parameter("naefs", "cloud-total").forecastHours?.slice(0, 3)).toEqual([6, 12, 18]);
  expect(parameter("mogreps-uk", "snow-1h").label).toContain("Water Equivalent");
  expect(parameter("refs-m5", "absv-975").palette.units).toBe("10⁻⁵ s⁻¹");
  expect(parameter("refs", "dpt-925").palette.units).toBe("°F");
});

it("matches equivalent ASCII height and duration spellings", () => {
  expect(normalizeParameterSearch(" 6-hr QPF ")).toBe(normalizeParameterSearch("6 h QPF"));
  expect(normalizeParameterSearch("0-3km")).toBe(normalizeParameterSearch("0–3 km"));
  expect(normalizeParameterSearch("1000-500mb")).toBe(normalizeParameterSearch("1000–500 mb"));
});
