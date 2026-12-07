// @vitest-environment jsdom
import mapCatalog from "@contracts/public/map/catalog.json";
import { act, cleanup, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { createTransport } from "../lib/backend/fixtureTransport";
import { renderWithBackend } from "../test/backendHarness";
import { useForecastStore } from "../stores/forecastStore";
import { useMapStore } from "../stores/mapStore";
import { selectPanelProduct, usePanelField } from "./panelField";

const run = "2026-10-04T15:00:00Z";
const earlier = "2026-10-04T14:00:00Z";

function FieldProbe({ panel }: { panel: number }) {
  const field = usePanelField(panel);
  return <output data-testid={`request-${String(panel)}`}>{field.request === null
    ? field.blocked
    : `${field.request.product} ${field.request.runTime} F${String(field.request.forecastHour)}`}</output>;
}

afterEach(() => {
  cleanup();
  useForecastStore.setState(useForecastStore.getInitialState(), true);
  useMapStore.setState(useMapStore.getInitialState(), true);
});

it("uses the same valid time and field across both runs, then restores the panel choices", async () => {
  const map = useMapStore.getState();
  map.setPanelLayout(2);
  map.setProduct("tmp-2m");
  map.setLayerVisible("model-field", true);
  map.setActivePanel(1);
  map.setProduct("dpt-2m");
  useForecastStore.setState({ modelKey: "hrrr", runTime: run, forecastHour: 3 });
  useForecastStore.getState().setRunComparison({ primary: "refd-1km", secondary: null });
  const { queryClient } = renderWithBackend(<><FieldProbe panel={0} /><FieldProbe panel={1} /></>, createTransport("field-error"));
  await waitFor(() => {
    expect(screen.getByTestId("request-0").textContent).toBe(`refd-1km ${run} F3`);
    expect(screen.getByTestId("request-1").textContent).toBe(`refd-1km ${earlier} F4`);
  });
  act(() => { useForecastStore.setState({ forecastHour: 4 }); });
  await waitFor(() => { expect(screen.getByTestId("request-1").textContent).toBe(`refd-1km ${earlier} F5`); });
  act(() => { selectPanelProduct(1, "mslp"); });
  await waitFor(() => {
    expect(screen.getByTestId("request-0").textContent).toBe(`mslp ${run} F4`);
    expect(screen.getByTestId("request-1").textContent).toBe(`mslp ${earlier} F5`);
  });
  act(() => { useForecastStore.getState().setRunComparison(null); });
  await waitFor(() => {
    expect(screen.getByTestId("request-0").textContent).toBe(`tmp-2m ${run} F4`);
    expect(screen.getByTestId("request-1").textContent).toBe(`dpt-2m ${run} F4`);
  });
  queryClient.clear();
});

it("compares two fields by row and keeps an unavailable field blank at its exact time", async () => {
  useMapStore.getState().setPanelLayout(4);
  useForecastStore.setState({ modelKey: "hrrr", runTime: run, forecastHour: 3 });
  useForecastStore.getState().setRunComparison({ primary: "refd-1km", secondary: "tmp-2m" });
  const fixture = createTransport("field-error");
  const { queryClient } = renderWithBackend(<>{[0, 1, 2, 3].map((panel) => <FieldProbe key={panel} panel={panel} />)}</>, {
    ...fixture, call: (command, args) => command === "get_map_catalog" && args?.runTime === earlier && args.forecastHour === 4
      ? Promise.resolve({ ...mapCatalog, products: mapCatalog.products.filter(({ key }) => key !== "tmp-2m") })
      : fixture.call(command, args),
  });
  await waitFor(() => {
    expect(screen.getByTestId("request-0").textContent).toBe(`refd-1km ${run} F3`);
    expect(screen.getByTestId("request-1").textContent).toBe(`refd-1km ${earlier} F4`);
    expect(screen.getByTestId("request-2").textContent).toBe(`tmp-2m ${run} F3`);
    expect(screen.getByTestId("request-3").textContent).toBe("comparison-unavailable");
  });
  act(() => { selectPanelProduct(3, "dpt-2m"); });
  await waitFor(() => {
    expect(screen.getByTestId("request-1").textContent).toBe(`refd-1km ${earlier} F4`);
    expect(screen.getByTestId("request-2").textContent).toBe(`dpt-2m ${run} F3`);
    expect(screen.getByTestId("request-3").textContent).toBe(`dpt-2m ${earlier} F4`);
  });
  queryClient.clear();
});

it("leaves an older run blank across midnight when its forecast ends before the target time", async () => {
  const anchor = "2026-10-04T00:00:00Z";
  useMapStore.getState().setPanelLayout(2);
  useForecastStore.setState({ modelKey: "hrrr", runTime: anchor, forecastHour: 18 });
  useForecastStore.getState().setRunComparison({ primary: "refd-1km", secondary: null });
  const transport = createTransport("field-error");
  const requestedRuns: string[] = [];
  const { queryClient } = renderWithBackend(<><FieldProbe panel={0} /><FieldProbe panel={1} /></>, {
    ...transport, call: (command, args) => {
      if (command === "get_weather_field") requestedRuns.push(String(args?.runTime));
      return transport.call(command, args);
    },
  });
  await waitFor(() => {
    expect(screen.getByTestId("request-0").textContent).toBe(`refd-1km ${anchor} F18`);
    expect(screen.getByTestId("request-1").textContent).toBe("comparison-unavailable");
  });
  expect(requestedRuns).toEqual([anchor]);
  queryClient.clear();
});

it("does not request a synthetic total for an unconfirmed F000", async () => {
  useMapStore.getState().setPanelLayout(2);
  useForecastStore.setState({ modelKey: "hrrr", runTime: run, forecastHour: 0 });
  useForecastStore.getState().setRunComparison({ primary: "apcp", secondary: null });
  const transport = createTransport("field-error");
  const requestedProducts: unknown[] = [];
  const { queryClient } = renderWithBackend(<FieldProbe panel={0} />, {
    ...transport, call: (command, args) => {
      if (command === "get_weather_field") requestedProducts.push(args?.product);
      return transport.call(command, args);
    },
  });
  await waitFor(() => {
    expect(screen.getByTestId("request-0").textContent).toBe("comparison-unavailable");
  });
  expect(requestedProducts).toEqual(["tmp-2m"]);
  queryClient.clear();
});
