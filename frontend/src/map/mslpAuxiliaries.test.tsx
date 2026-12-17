// @vitest-environment jsdom
import catalog from "@contracts/public/map/catalog.json";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { mapKeys } from "../lib/backend/queryOptions";
import { parseMapCatalog } from "../lib/contracts/map";
import { useForecastStore } from "../stores/forecastStore";
import { useMapStore } from "../stores/mapStore";
import { useFrameDownload } from "./useFrameDownload";
import { frame, setupFrameDownload as setup } from "./useFrameDownloadFixture";

const savedMap = useMapStore.getState();
const savedForecast = useForecastStore.getState();
afterEach(() => { cleanup(); useMapStore.setState(savedMap); useForecastStore.setState(savedForecast); });

it("counts cached mslp frames as ready without waiting on contour queries", async () => {
  const { queryClient, fields, winds, saved, storedFields, wrapper } = setup();
  const run = "2026-10-04T12:00:00Z";
  const parsed = parseMapCatalog(catalog);
  const template = parsed.products[0];
  if (template === undefined) throw new Error("Missing catalogue template");
  const mslp = { ...template, key: "mslp", label: "Mean Sea-Level Pressure", shortLabel: "MSLP",
    wind: false, contour: { interval: 4, label: "hPa", windInterval: null } };
  queryClient.setQueryData(mapKeys.catalog("hrrr", run, 1), { ...parsed, products: [...parsed.products.filter((p) => p.key !== "mslp"), mslp] });
  useMapStore.setState({ panelLayout: 1, productKey: "mslp",
    panels: useMapStore.getInitialState().panels.map((p) => ({ ...p, productKey: "mslp" })) });
  saved.mockImplementation((_model, _products, _run, hours) => Promise.resolve(hours.filter((h) => storedFields.has(h))));

  const hook = renderHook(() => useFrameDownload(true), { wrapper });
  try {
    await waitFor(() => { expect(hook.result.current.disabled).toBe(false); });
    act(() => { queryClient.setQueryData(mapKeys.field("mslp", run, 0, "hrrr"), { ...frame, product: "mslp", forecastHour: 0 }); });
    await waitFor(() => {
      expect(hook.result.current.ready).toBe(1);
      expect(hook.result.current.hourStates.find((row) => row.hour === 0)?.state).toBe("cached");
    });
    winds.mockClear();
    fields.mockClear();
    act(() => { hook.result.current.toggle(); });
    await waitFor(() => { expect(fields).toHaveBeenCalled(); });
    expect(winds).not.toHaveBeenCalled();
  } finally {
    hook.unmount();
    queryClient.clear();
  }
});
