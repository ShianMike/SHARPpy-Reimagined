import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { useShallow } from "zustand/react/shallow";
import { useBackendClient } from "../lib/backend/BackendProvider";
import type { BackendClient } from "../lib/backend/client";
import { BASE_QUERY_OPTIONS, mapKeys } from "../lib/backend/queryOptions";
import { useForecastStore } from "../stores/forecastStore";
import { panelLayers, panelProduct, useMapStore } from "../stores/mapStore";
import { useModelCatalog } from "../features/sounding/soundingQueries";
import { isNsslMpas, resolveModelRun } from "../features/sounding/soundingTime";
import { useRunComparisonMode, type ComparisonTarget } from "../features/forecast/runComparison";
import type { MapCatalog, Palette } from "../types/map";
import { matchesProduct, nameMapParameter } from "./mapParameters";

const paletteCache = new Map<string, Palette>();

function internPalette(palette: Palette): Palette {
  const key = JSON.stringify(palette);
  const cached = paletteCache.get(key);
  if (cached !== undefined) return cached;
  if (paletteCache.size >= 256) {
    const oldest = paletteCache.keys().next().value;
    if (oldest !== undefined) paletteCache.delete(oldest);
  }
  paletteCache.set(key, palette);
  return palette;
}

function usesRunInventory(model: string): boolean {
  return model === "hrrr" || model === "rap" || model === "rdps" || model === "hrdps" || model === "rrfs-a" || model === "refs" || model.startsWith("refs-")
    || model === "nam" || model === "nam-3km-conus" || model === "gfs" || model === "gdps" || model === "aigfs"
    || model === "openmeteo-icon-global" || model === "openmeteo-ecmwf-ifs025" || model === "ecmwf-ifs-9km" || model.startsWith("hrw-")
    || model === "icon-eps" || model === "icon-eu-eps" || isNsslMpas(model);
}

export function useSelectedForecastProducts(): readonly string[] {
  const comparison = useRunComparisonMode();
  const products = useMapStore(useShallow((state) => Array.from({ length: state.panelLayout }, (_, panel) =>
    panelLayers(state, panel)["model-field"].visible ? panelProduct(state, panel) ?? "" : "",
  )));
  return comparison === null ? products : NO_PRODUCTS;
}

const NO_PRODUCTS: readonly string[] = [];

export function minimumMapForecastHour(catalog: MapCatalog | undefined, selectedProducts: readonly string[]): number {
  if (catalog === undefined) return 0;
  const firstMapHour = isNsslMpas(catalog.fieldModel)
    ? Math.min(...catalog.products.map((product) => product.minimumForecastHour)) : 0;
  const ensemble = catalog.products.some((item) => item.key === "temp-spread");
  return Math.max(firstMapHour, ...catalog.products.flatMap((product) =>
    (ensemble || product.palette.ptypeLabels !== undefined)
      && selectedProducts.some((key) => matchesProduct(product, key))
      ? [product.minimumForecastHour] : []));
}

/** Share the visible and prepared frame's product inventory. */
export function mapCatalogQueryOptions(client: BackendClient, model: string, run?: string, hour?: number) {
  const dynamic = usesRunInventory(model);
  const runTime = dynamic ? run : undefined;
  // DWD inventories vary by cycle. A single response includes the exact
  // valid leads per product, so scrubbing need not reload the whole list.
  const byCycle = model === "icon-eps" || model === "icon-eu-eps";
  const forecastHour = byCycle && runTime !== undefined ? 0 : dynamic ? hour : undefined;
  return {
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.catalog(model, runTime, forecastHour),
    queryFn: async (): Promise<MapCatalog> => {
      const catalog = await client.getMapCatalog(model, runTime, forecastHour);
      return {
        ...catalog,
        products: catalog.products.map((product) => {
          const named = nameMapParameter(product, catalog.fieldModel);
          return { ...named, palette: internPalette(named.palette) };
        }),
      };
    },
    staleTime: runTime === undefined ? Number.POSITIVE_INFINITY : 10 * 60_000,
  } as const;
}

export function useSupportedMapCatalog(model: string, enabled = true) {
  const client = useBackendClient();
  return useQuery({
    ...mapCatalogQueryOptions(client, model),
    enabled: enabled && usesRunInventory(model),
  });
}

export function useComparisonCatalog(model: string, target: ComparisonTarget | null) {
  const client = useBackendClient();
  return useQuery({
    ...mapCatalogQueryOptions(client, model, target?.runTime, target?.forecastHour),
    enabled: target?.scheduled === true,
  });
}

export function useMapCatalogSelection() {
  const client = useBackendClient();
  const requestedModel = useForecastStore((state) => state.modelKey) ?? "hrrr";
  const models = useModelCatalog().data;
  const selected = models?.models.find((item) => item.key === requestedModel) ?? models?.models[0];
  const model = selected?.key ?? "hrrr";
  const runChoice = useForecastStore((state) => state.runTime);
  const hourChoice = useForecastStore((state) => state.forecastHour);
  const dynamic = usesRunInventory(model);
  const run = dynamic && selected !== undefined ? resolveModelRun(selected, model === requestedModel ? runChoice : null) : undefined;
  const limit = run === undefined ? 0 : selected?.maxForecastHours[new Date(run).getUTCHours()] ?? 0;
  const hours = run === undefined ? undefined : selected?.forecastHours;
  const selectedProducts = useSelectedForecastProducts();
  const needsSupportedCatalog = isNsslMpas(model) || selectedProducts.some((key) => key.endsWith("-ptype"));
  // The hour-specific inventory omits products before their first valid frame.
  const supported = useSupportedMapCatalog(model, needsSupportedCatalog && selected !== undefined);
  const minimum = minimumMapForecastHour(supported.data, selectedProducts);
  const hour = hours?.findLast((value) => value >= minimum && value <= limit && value <= (hourChoice ?? selected?.defaultForecastHour ?? 0))
    ?? hours?.find((value) => value >= minimum && value <= limit);
  const inventory = useQuery({
    ...mapCatalogQueryOptions(client, model, run, hour),
    // An hour-specific inventory must not remove the palette while it loads.
    // Never carry products across a different model or initialization.
    placeholderData: (previous, query) => query?.queryKey[2] === model && query.queryKey[3] === run ? previous : undefined,
    enabled: !dynamic || (run !== undefined && hour !== undefined && (!needsSupportedCatalog || !supported.isPending)),
  });
  return { inventory, supported: supported.data };
}

export function useMapCatalog(): UseQueryResult<MapCatalog> {
  return useMapCatalogSelection().inventory;
}
