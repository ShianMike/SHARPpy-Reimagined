import type { Query } from "@tanstack/react-query";
import { useMemo } from "react";
import { useHasFetchingQuery } from "../../lib/backend/useHasFetchingQuery";
import { useForecastStore, type RunComparison } from "../../stores/forecastStore";
import { useMapStore, type PanelLayout } from "../../stores/mapStore";
import type { ForecastModel } from "../../types/soundings";
import { addHours, cycleForecastHours, isNsslMpas } from "../sounding/soundingTime";
import type { ForecastContext } from "./useForecast";

export interface ComparisonTarget {
  runTime: string;
  forecastHour: number;
  scheduled: boolean;
}

export interface ComparisonPanel {
  target: ComparisonTarget | null;
  row: 0 | 1;
  product: string;
}

export function comparisonRow(comparison: RunComparison, layout: PanelLayout, panel: number): 0 | 1 {
  return layout === 4 && comparison.secondary !== null && panel >= 2 ? 1 : 0;
}

/** Archive-only models use listed runs. Scheduled cycles are candidates until inventoried. */
function comparisonRuns(model: ForecastModel, run: string, count: number): string[] {
  if (isNsslMpas(model.key)) return [run, ...model.recentRuns.filter((earlier) => earlier < run)].slice(0, count);
  const cycles = model.cycles.toSorted((a, b) => a - b);
  const lastCycle = cycles.at(-1);
  const runs = [run];
  if (lastCycle === undefined) return runs;
  let current = run;
  while (runs.length < count) {
    const cycle = new Date(current).getUTCHours();
    const previous = cycles.findLast((hour) => hour < cycle) ?? lastCycle - 24;
    const earlier = addHours(current, previous - cycle);
    if (new Date(earlier).getUTCFullYear() < 1) break;
    runs.push(earlier);
    current = earlier;
  }
  return runs;
}

export function comparisonTargets(model: ForecastModel, run: string, validTime: string, count: number): ComparisonTarget[] {
  const valid = Date.parse(validTime);
  return comparisonRuns(model, run, count).map((runTime) => {
    const forecastHour = (valid - Date.parse(runTime)) / 3_600_000;
    const cycle = new Date(runTime).getUTCHours();
    return { runTime, forecastHour, scheduled: cycleForecastHours(model, cycle).includes(forecastHour)
      && forecastHour <= (model.maxForecastHours[cycle] ?? 0) };
  });
}

export function useRunComparisonMode(): RunComparison | null {
  const comparison = useForecastStore((state) => state.runComparison);
  const multiPanelMap = useMapStore((state) => state.view === "map" && state.panelLayout > 1);
  return multiPanelMap ? comparison : null;
}

export function useComparisonPanel(context: ForecastContext | null, panel: number): ComparisonPanel | null {
  const comparison = useRunComparisonMode();
  const layout = useMapStore((state) => state.panelLayout);
  if (comparison === null) return null;
  const compareRows = layout === 4 && comparison.secondary !== null;
  const row = comparisonRow(comparison, layout, panel);
  const targets = context === null ? [] : comparisonTargets(context.model, context.run, context.validTime, compareRows ? 2 : layout);
  return { target: targets[compareRows ? panel % 2 : panel] ?? null, row,
    product: row === 1 ? comparison.secondary ?? comparison.primary : comparison.primary };
}

const COMPARISON_EVENT_KINDS = new Set([
  "reports", "outlooks", "wpc-outlook", "wpc-latest", "spc-latest", "fields", "contours", "map",
]);
const isComparisonKey = (key: readonly unknown[]): boolean =>
  COMPARISON_EVENT_KINDS.has(String(key[0]));

/** The shared timeline waits for every requested cycle at the current valid time. */
export function useComparisonFrameLoading(context: ForecastContext | null): boolean {
  const comparison = useRunComparisonMode();
  const layout = useMapStore((state) => state.panelLayout);
  const predicate = useMemo<((query: Query) => boolean) | null>(() => {
    if (context === null || comparison === null) return null;
    const model = context.model.key;
    const targets = comparisonTargets(context.model, context.run, context.validTime, layout === 4 && comparison.secondary !== null ? 2 : layout);
    if (targets.length === 0) return null;
    const validTime = context.validTime;
    return (query: Query) => {
      const [kind, category, third, fourth, fifth] = query.queryKey;
      if (kind === "reports" || kind === "outlooks" || kind === "wpc-outlook" || kind === "wpc-latest" || kind === "spc-latest") {
        // Comparison runs share a valid time. Background refreshes and disabled overlays needn't hold the frame.
        return (kind === "wpc-latest" || kind === "spc-latest" ? true : (kind === "reports" ? category : third) === validTime)
          && query.isActive() && query.state.data === undefined;
      }
      if ((kind === "fields" || kind === "contours") && fifth === model) {
        return targets.some(({ runTime, forecastHour }) => third === runTime && fourth === forecastHour);
      }
      return kind === "map" && category === "catalog" && third === model
        && targets.some(({ runTime, forecastHour }) => fourth === runTime && fifth === forecastHour);
    };
  }, [comparison, context, layout]);
  return useHasFetchingQuery(predicate, isComparisonKey);
}
