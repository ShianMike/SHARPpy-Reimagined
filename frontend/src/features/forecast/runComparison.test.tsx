// @vitest-environment jsdom
import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import models from "@contracts/public/soundings/models.catalog.json";
import { afterEach, expect, it } from "vitest";
import { createQueryClient, mapKeys } from "../../lib/backend/queryOptions";
import { parseModelCatalog } from "../../lib/contracts/soundings";
import { useForecastStore } from "../../stores/forecastStore";
import { useMapStore } from "../../stores/mapStore";
import { comparisonTargets, useComparisonFrameLoading } from "./runComparison";
import { resolveForecast } from "./useForecast";

afterEach(() => {
  cleanup();
  useMapStore.setState(useMapStore.getInitialState(), true);
  useForecastStore.setState(useForecastStore.getInitialState(), true);
});

const time = "2026-10-04T18:00:00Z";

it("uses the ICON-EPS hour schedule for each panel's own run", () => {
  const template = parseModelCatalog(models).models.find((model) => model.key === "gfs");
  if (template === undefined) throw new Error("GFS fixture missing");
  const model = { ...template, key: "icon-eps", cycles: [0, 6, 12, 18],
    forecastHours: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 120, 123],
    maxForecastHours: Array.from({ length: 24 }, (_, cycle) => cycle % 12 === 0 ? 180 : 120),
    suggestedRun: time, recentRuns: [time] };
  const context = resolveForecast([model], undefined, { modelKey: model.key, runTime: time, forecastHour: 7 });
  expect(context?.hours).toEqual([0, 6, 12, 120]);
  expect(context?.hour).toBe(6);
  const targets = comparisonTargets(model, time, "2026-10-04T21:00:00Z", 2);
  expect(targets.map((target) => target.scheduled)).toEqual([false, true]);
});

it.each([
  [mapKeys.reports(time, 21600, "all")],
  [mapKeys.outlook("cat", time)],
  [mapKeys.wpcOutlook(time)],
  [mapKeys.wpcLatest(1, "ero")],
])("waits for enabled uncached overlays: %j", async (queryKey) => {
  useMapStore.getState().setPanelLayout(2);
  useForecastStore.getState().setRunComparison({ primary: "refd-1km", secondary: null });
  const context = resolveForecast(parseModelCatalog(models).models, undefined, {
    modelKey: "hrrr", runTime: "2026-10-04T15:00:00Z", forecastHour: 3,
  });
  expect(context?.validTime).toBe(time);

  const client = createQueryClient();
  // Start the same request before the observer is enabled, as a prefetch would.
  const queryFn = () => new Promise<string>(() => undefined);
  void client.query({ queryKey, queryFn }).catch(() => undefined);
  const hook = renderHook(({ enabled }) => {
    useQuery({ queryKey, queryFn, enabled });
    return useComparisonFrameLoading(context);
  }, { initialProps: { enabled: false }, wrapper: ({ children }) =>
    <QueryClientProvider client={client}>{children}</QueryClientProvider> });

  try {
    expect(hook.result.current).toBe(false);
    hook.rerender({ enabled: true });
    await waitFor(() => { expect(hook.result.current).toBe(true); });
    client.setQueryData(queryKey, "already rendered");
    await waitFor(() => { expect(hook.result.current).toBe(false); });
    expect(client.isFetching({ queryKey })).toBe(1);
  } finally {
    hook.unmount();
    client.clear();
  }
});
