// A panel's model field (REQUEST §14): its product (chosen, or a default
// that differs per panel), whether a frame should be drawn, and the frame
// query. The map panel, its chip, the layer panel, and the timeline all read
// it, and share one query per product, run, and hour.

import type { UseQueryResult } from "@tanstack/react-query";
import { useMemo } from "react";
import { comparisonRow, useComparisonPanel, useRunComparisonMode, type ComparisonPanel } from "../features/forecast/runComparison";
import { useForecastContext, type ForecastContext } from "../features/forecast/useForecast";
import { useForecastStore } from "../stores/forecastStore";
import { panelLayers, panelProduct, useMapStore } from "../stores/mapStore";
import type { FieldFrame, FieldProduct, FieldVariant, MapCatalog } from "../types/map";
import { useComparisonCatalog, useSupportedMapCatalog } from "./catalogQuery";
import { matchesProduct } from "./mapParameters";
import { useFieldFrame, useMapCatalog, type FrameRequest } from "./mapQueries";

/**
 * The catalogue's default for panel 0; for panel n, the first product of the
 * category n places after the default's, so a new four-panel view starts on
 * four kinds of field.
 */
export function defaultProductFor(catalog: MapCatalog, panel: number): FieldProduct | undefined {
  const fallback = catalog.products.find((product) => product.key === catalog.defaultProduct);
  if (panel === 0 || fallback === undefined) {
    return fallback;
  }
  const regular = catalog.products.filter((product) => product.forecastHours === undefined);
  const spread = regular.find((product) => product.key === "temp-spread");
  if (spread !== undefined) {
    if (panel === 1) return spread;
    const alternate = panel === 2 ? "wind-10m" : "mslp";
    return regular.find((product) => product.key === alternate) ?? (panel === 2 ? fallback : spread);
  }
  const categories = catalog.categories.filter((category) => regular.some((product) => product.category === category));
  if (categories.length === 0) return fallback;
  const start = Math.max(0, categories.indexOf(fallback.category));
  const category = categories[(start + panel) % categories.length];
  return regular.find((product) => product.category === category) ?? fallback;
}

/** Why a panel draws no field, or null when it should. */
export type FieldBlock = "hidden" | "no-catalog" | "other-model" | "loading-models" | "comparison-unavailable" | "checking-run";

export interface PanelField {
  product: FieldProduct | null;
  /** The active variant for products with selectable sub-fields, else null. */
  variant: FieldVariant | null;
  /** Products in the run inventory plus precipitation type choices starting later. */
  selectableProducts: readonly FieldProduct[];
  /** The frame to draw; null when blocked. */
  request: FrameRequest | null;
  blocked: FieldBlock | null;
  comparison: ComparisonPanel | null;
  frame: UseQueryResult<FieldFrame>;
  catalog: UseQueryResult<MapCatalog>;
}

export interface DrawnField {
  product: FieldProduct;
  key: string;
}

/** The product a panel shows: its choice (or one of its variants) when listed, else its default. */
export function productOf(catalog: MapCatalog | undefined, chosen: string | null, panel: number): FieldProduct | null {
  if (catalog === undefined) return null;
  return catalog.products.find((product) => matchesProduct(product, chosen)) ?? defaultProductFor(catalog, panel) ?? null;
}

function exactProductOf(catalog: MapCatalog | undefined, chosen: string | null): FieldProduct | undefined {
  return catalog?.products.find((product) =>
    product.key === chosen || product.variants?.some((variant) => variant.key === chosen) === true,
  );
}

/** The active variant for `product`, or null when the product has no variants. */
export function selectedVariant(product: FieldProduct | null, chosen: string | null): FieldVariant | null {
  if (product?.variants === undefined || product.variants.length === 0) {
    return null;
  }
  return product.variants.find((variant) => variant.key === chosen)
    ?? product.variants.find((variant) => variant.key === product.key)
    ?? product.variants[0]
    ?? null;
}

/** The request key for `product`, resolving any chosen variant. */
export function variantKeyOf(product: FieldProduct, chosen: string | null): string {
  return selectedVariant(product, chosen)?.key ?? product.key;
}

/** Pressure lines are loaded by the independent Isobars layer. */
export function fieldAuxiliaries(product: FieldProduct): boolean {
  return product.wind || (product.key !== "mslp" && product.contour !== null);
}

function blockOf(visible: boolean, catalog: MapCatalog | undefined, context: ForecastContext | null,
  comparison: ComparisonPanel | null, availableProduct: FieldProduct | undefined): FieldBlock | null {
  if (!visible) {
    return "hidden";
  }
  if (comparison !== null) {
    if (context === null) return "loading-models";
    const target = comparison.target;
    if (target?.scheduled !== true) return "comparison-unavailable";
    if (catalog === undefined) return "no-catalog";
    return catalog.fieldModel === context.model.key && availableProduct !== undefined
      && target.forecastHour >= availableProduct.minimumForecastHour
      && (availableProduct.forecastHours?.includes(target.forecastHour) ?? true) ? null : "comparison-unavailable";
  }
  if (catalog === undefined) {
    return "no-catalog";
  }
  if (context === null) {
    return "loading-models";
  }
  return context.fieldsAvailable ? null : "other-model";
}

export function usePanelField(panel: number): PanelField {
  const selectedCatalog = useMapCatalog();
  const context = useForecastContext();
  const comparison = useComparisonPanel(context, panel);
  const runCatalog = useComparisonCatalog(context?.model.key ?? "hrrr", comparison?.target ?? null);
  const catalog = comparison === null ? selectedCatalog : runCatalog;
  const supported = useSupportedMapCatalog(context?.model.key ?? "hrrr", context !== null).data;
  const savedProduct = useMapStore((state) => panelProduct(state, panel));
  const chosen = comparison?.product ?? savedProduct;
  const visible = useMapStore((state) => panelLayers(state, panel)["model-field"].visible);
  const live = useMapStore((state) => state.view === "live");
  const awaitingProduct = catalog.isPending || catalog.isPlaceholderData;
  const selected = chosen?.endsWith("-ptype") === true
    ? catalog.data?.products.find(({ key }) => key === chosen)
      ?? (awaitingProduct ? supported?.products.find(({ key }) => key === chosen) : undefined)
    : undefined;
  const exactProduct = exactProductOf(catalog.data, chosen);
  // Use the same scale for a comparison row, even across runs with different inventories.
  const product = comparison === null ? selected ?? productOf(catalog.data, chosen, panel)
    : exactProductOf(supported, chosen) ?? exactProduct ?? exactProductOf(selectedCatalog.data, chosen) ?? null;
  const variant = selectedVariant(product, chosen);
  const available = variant === null ? exactProduct : exactProductOf(catalog.data, variant.key);
  const productBlock = blockOf(visible && !live, catalog.data, context, comparison, available);
  const selectableProducts = useMemo(() => {
    if (comparison !== null) return supported?.products ?? selectedCatalog.data?.products ?? [];
    const current = catalog.data?.products ?? [];
    if (context?.fieldsAvailable !== true || supported === undefined) return current;
    const end = context.hours.at(-1) ?? context.hour;
    const upcoming = supported.products.filter((item) =>
      item.palette.ptypeLabels !== undefined && item.minimumForecastHour > context.hour
      && item.minimumForecastHour <= end && !current.some(({ key }) => key === item.key),
    );
    return upcoming.length === 0 ? current : [...current, ...upcoming];
  }, [catalog.data, comparison, context, selectedCatalog.data, supported]);
  const runTime = comparison?.target?.runTime ?? context?.run;
  const forecastHour = comparison?.target?.forecastHour ?? context?.hour;
  const eligible =
    productBlock === null && !catalog.isPlaceholderData && product !== null && context !== null
      && runTime !== undefined && forecastHour !== undefined && forecastHour >= product.minimumForecastHour
      && (product.forecastHours?.includes(forecastHour) ?? true)
      ? { model: context.model.key, product: variant?.key ?? product.key, runTime, forecastHour }
      : null;
  // The backend can synthesize a zero accumulation at initialization without reading a forecast.
  // Require another field from that exact frame before displaying the total in a comparison.
  const checkPublication = comparison !== null && eligible?.product === "apcp" && eligible.forecastHour === 0;
  const referenceProduct = checkPublication ? catalog.data?.products.find(({ key }) => key === "tmp-2m")
    ?? catalog.data?.products.find(({ key, forecastHours, minimumForecastHour }) => key !== "apcp" && minimumForecastHour === 0
      && (forecastHours?.includes(0) ?? true)) : undefined;
  const publication = useFieldFrame(checkPublication && referenceProduct !== undefined
    ? { ...eligible, product: variantKeyOf(referenceProduct, null) } : null, true);
  const blocked = !checkPublication || publication.isSuccess ? productBlock
    : referenceProduct === undefined || publication.isError ? "comparison-unavailable" : "checking-run";
  const request = blocked === null ? eligible : null;
  return { product, variant, selectableProducts, request, blocked, comparison, frame: useFieldFrame(request, comparison !== null), catalog };
}

export function selectPanelProduct(panel: number, key: string, showField = false): void {
  const map = useMapStore.getState();
  const { runComparison, setRunComparison } = useForecastStore.getState();
  map.setActivePanel(panel);
  if (runComparison !== null && map.view === "map" && map.panelLayout > 1) {
    const row = comparisonRow(runComparison, map.panelLayout, panel);
    setRunComparison(row === 1 ? { ...runComparison, secondary: key } : { ...runComparison, primary: key });
  } else {
    map.setProduct(key);
  }
  if (showField) map.setLayerVisible("model-field", true);
}

/**
 * The products the visible panels draw now, without repeats (playback waits
 * for and prefetches them). A stable array while they do not change.
 */
export function useDrawnFields(): readonly DrawnField[] {
  const comparison = useRunComparisonMode();
  const inventory = useMapCatalog();
  const catalog = inventory.isPlaceholderData ? undefined : inventory.data;
  const fieldsAvailable = useForecastContext()?.fieldsAvailable === true;
  const layout = useMapStore((state) => state.panelLayout);
  // A string, so the selector's result compares by value.
  const chosen = useMapStore((state) =>
    Array.from({ length: layout }, (_, panel) =>
      panelLayers(state, panel)["model-field"].visible ? (panelProduct(state, panel) ?? "*") : "",
    ).join("|"),
  );
  return useMemo(() => {
    if (catalog === undefined || !fieldsAvailable || comparison !== null) {
      return [];
    }
    const entries = new Map<string, DrawnField>();
    for (const [panel, entry] of chosen.split("|").entries()) {
      if (entry === "") continue;
      const choice = entry === "*" ? null : entry;
      const product = productOf(catalog, choice, panel);
      if (product === null) continue;
      const key = variantKeyOf(product, choice);
      if (!entries.has(key)) entries.set(key, { product, key });
    }
    return [...entries.values()];
  }, [catalog, fieldsAvailable, chosen, comparison]);
}

export function useDrawnProducts(): readonly FieldProduct[] {
  const fields = useDrawnFields();
  return useMemo(() => [...new Set(fields.map((entry) => entry.product))], [fields]);
}
