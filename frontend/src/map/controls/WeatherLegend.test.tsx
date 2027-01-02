// @vitest-environment jsdom
import radar from "@contracts/public/map/radar.shrf?url&inline";
import alerts from "@contracts/public/map/alerts.json";
import outlook from "@contracts/public/map/outlook.cat.json";
import reports from "@contracts/public/map/reports.json";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { panelLayers, useMapStore } from "../../stores/mapStore";
import { renderWithBackend } from "../../test/backendHarness";
import { LayerPanel } from "./LayerPanel";

const map = useMapStore.getInitialState(), app = useAppStore.getInitialState();
const clock = useLiveTrackingStore.getInitialState(), forecast = useForecastStore.getInitialState();
const time = Date.parse("2026-10-04T21:00:00Z");
beforeEach(() => {
  useMapStore.setState(map, true); useAppStore.setState(app, true);
  useLiveTrackingStore.setState({ ...clock, now: time }, true); useForecastStore.setState(forecast, true);
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it("describes the pressure interval independently of the selected model field and SPC outlooks", () => {
  useMapStore.getState().setLayerVisible("isobars", true);
  useMapStore.getState().setLayerPanelGroup("legend");
  const transport = createTransport();
  const calls = vi.spyOn(transport, "call");
  const { view, queryClient } = renderWithBackend(<LayerPanel availabilities={new Set()} />, transport);
  const key = within(screen.getByTestId("legend-isobars"));
  expect(key.getByText("Mean sea-level pressure · lines every 4 hPa. Pressure labels are in hPa when available.")).toBeTruthy();
  expect(key.getByText("100% opacity")).toBeTruthy();
  expect(calls.mock.calls.some(([command]) => command === "get_spc_outlook")).toBe(false);
  expect(screen.queryByTestId("legend-model-field")).toBeNull();
  view.unmount(); queryClient.clear();
});

it("names report hazards and significant symbols without listing individual magnitudes in the key", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  useForecastStore.setState({ modelKey: "hrrr", runTime: "2026-10-04T12:00:00Z", forecastHour: 9 });
  useMapStore.getState().setLayerVisible("storm-reports", true);
  useMapStore.getState().setLayerPanelGroup("legend");
  const records = [...structuredClone(reports.reports),
    { ...reports.reports[2], category: "h", significant: false, label: "Hail 1.00 in", fill: "#26B14E", stroke: "#004D1A" },
    { ...reports.reports[0], category: "significant", significant: true, label: "Sig Wind 90 mph", fill: "#FFFFFF", stroke: "#101010" },
    { ...reports.reports[0], label: "Wind 60 mph" },
  ];
  const transport = createTransport(), original = transport.call.bind(transport);
  vi.spyOn(transport, "call").mockImplementation((command, args) => command === "get_storm_reports"
    ? Promise.resolve({ ...structuredClone(reports), shownCount: records.length, totalCount: records.length, reports: records }) : original(command, args));
  const { view, queryClient } = renderWithBackend(<LayerPanel availabilities={new Set()} />, transport);
  const key = within(screen.getByTestId("legend-storm-reports"));
  await waitFor(() => { expect(key.getByText("Hail", { exact: true })).toBeTruthy(); });
  for (const name of ["Wind gust", "Wind damage", "Tornado", "Significant hail", "Significant wind gust"]) {
    expect(key.getByText(name, { exact: true })).toBeTruthy();
  }
  expect(key.getAllByRole("listitem")).toHaveLength(6);
  for (const code of ["h", "g", "d", "t", "significant"]) expect(key.queryByText(code, { exact: true })).toBeNull();
  expect(key.getByText("7 reports · ±3 hours")).toBeTruthy();
  expect(key.getByText("Hail", { exact: true }).querySelector("svg path")?.getAttribute("fill")).toBe("#26B14E");
  view.unmount(); queryClient.clear();
});

it("collects only enabled layers, deduplicates provider keys, and follows opacity and order changes", async () => {
  useAppStore.getState().setActiveWorkspace("live");
  useLiveTrackingStore.getState().tick(Date.parse(alerts.validTime));
  const store = useMapStore.getState();
  store.setLayerVisible("warnings", true); store.setLayerVisible("watches", true);
  const transport = createTransport(), original = transport.call.bind(transport);
  const calls = vi.spyOn(transport, "call").mockImplementation((command, args) => command === "get_weather_alerts"
    ? Promise.resolve({ ...structuredClone(alerts), alerts: [...alerts.alerts, { ...alerts.alerts[0], id: "duplicate-warning" }] }) : command === "get_radar_frame"
    ? Promise.resolve(Uint8Array.from(atob(radar.split(",")[1] ?? ""), (c) => c.charCodeAt(0)).buffer)
    : original(command, args));
  const { view, queryClient } = renderWithBackend(<LayerPanel availabilities={new Set()} />, transport);
  fireEvent.click(screen.getByRole("button", { name: "Legend" }));
  const legend = within(screen.getByRole("region", { name: "Map legend" }));
  await waitFor(() => { expect(legend.getByText("Tornado Warning")).toBeTruthy(); });
  expect(calls).toHaveBeenCalledWith("get_weather_alerts", { validTime: alerts.validTime });
  expect(legend.getAllByText("Tornado Warning")).toHaveLength(1);
  expect(legend.getByText("2 active warnings")).toBeTruthy();
  expect(legend.getByText("Tornado Watch")).toBeTruthy();
  expect(legend.getByTestId("legend-warnings").querySelector('[style*="--key-stroke"]')?.getAttribute("style")).toContain("#ff0000");
  expect(legend.getAllByTestId(/^legend-/u).map((el) => el.dataset.testid)).toEqual(["legend-warnings", "legend-watches", "legend-radar"]);
  expect(legend.queryByTestId("legend-satellite")).toBeNull();
  expect(calls.mock.calls.some(([command]) => command === "get_satellite_frame")).toBe(false);
  act(() => { store.setLayerOpacity("radar", 0); store.moveLayer("radar", 1); });
  expect(legend.getAllByTestId(/^legend-/u).map((el) => el.dataset.testid)).toEqual(["legend-warnings", "legend-radar", "legend-watches"]);
  expect(within(legend.getByTestId("legend-radar")).getByText("Fully transparent on the map.")).toBeTruthy();
  expect(legend.getByRole("list", { name: "Scale ticks, dBZ" })).toBeTruthy();
  act(() => { store.setLayerVisible("warnings", false); });
  expect(legend.queryByText("Tornado Warning")).toBeNull();
  expect(legend.getByText("Tornado Watch")).toBeTruthy();
  view.unmount(); queryClient.clear();
});

it("hides the active panel's weather together while retaining opacity, order, map details and other panels", () => {
  useAppStore.getState().setActiveWorkspace("live");
  const store = useMapStore.getState();
  store.setPanelLayout(2); store.setActivePanel(1);
  store.setLayerVisible("warnings", true); store.setLayerVisible("satellite", true); store.setLayerOpacity("radar", 0.35);
  const other = panelLayers(useMapStore.getState(), 0), order = useMapStore.getState().layerOrder;
  const { view, queryClient } = renderWithBackend(<LayerPanel availabilities={new Set()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Hide all weather layers" }));
  const layers = panelLayers(useMapStore.getState(), 1);
  expect([layers.radar.visible, layers.warnings.visible, layers.satellite.visible]).toEqual([false, false, false]);
  expect(layers.radar.opacity).toBe(0.35);
  expect(layers.basemap.visible).toBe(true);
  expect(layers["radar-site-labels"].visible).toBe(true);
  expect(panelLayers(useMapStore.getState(), 0)).toBe(other);
  expect(useMapStore.getState().layerOrder).toBe(order);
  fireEvent.click(screen.getByRole("button", { name: "Legend" }));
  expect(screen.getByText("No weather layers enabled. Add one in Weather to see its key.")).toBeTruthy();
  view.unmount(); queryClient.clear();
});

it("uses SPC's actual colors and omits an outlook that does not cover the selected time", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  useForecastStore.setState({ modelKey: "hrrr", runTime: "2026-10-04T12:00:00Z", forecastHour: 9 });
  useMapStore.getState().setLayerVisible("spc-cat", true);
  useMapStore.getState().setLayerPanelGroup("legend");
  let covers = true;
  const transport = createTransport(), original = transport.call.bind(transport);
  vi.spyOn(transport, "call").mockImplementation((command, args) => command === "get_spc_outlook"
    ? Promise.resolve({ ...structuredClone(outlook), validTime: args?.validTime, outlook: { ...structuredClone(outlook.outlook), covers } }) : original(command, args));
  const { view, queryClient } = renderWithBackend(<LayerPanel availabilities={new Set()} />, transport);
  const key = within(screen.getByTestId("legend-spc-cat"));
  await waitFor(() => { expect(key.getByText("TSTM")).toBeTruthy(); });
  expect(key.getByText("TSTM").previousElementSibling?.getAttribute("style")).toContain("#C1E9C1");
  await act(async () => { covers = false; await queryClient.invalidateQueries({ queryKey: ["outlooks"] }); });
  await waitFor(() => { expect(key.getByText("No SPC outlook covers this time.")).toBeTruthy(); });
  expect(key.queryByText("TSTM")).toBeNull();
  view.unmount(); queryClient.clear();
});

it("renders WPC ERO legend keys, empty quiet days, and Auto/Day 1-3 controls with discussion summaries", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  useForecastStore.setState({ modelKey: "hrrr", runTime: "2026-10-04T12:00:00Z", forecastHour: 9 });
  useMapStore.getState().setLayerVisible("wpc-ero", true);
  useMapStore.getState().setLayerPanelGroup("legend");
  const { wpcOutlookFor } = await import("../../lib/backend/fixtureFrames");
  const base = createTransport();
  const original = base.call.bind(base);
  let mode: "normal" | "uncovered" | "quiet" = "normal";
  vi.spyOn(base, "call").mockImplementation((command, args) => {
    if (command !== "get_wpc_outlook") return original(command, args);
    const res = structuredClone(wpcOutlookFor(args)) as { product: string; validTime: string; outlook: Record<string, unknown> | null };
    if (res.outlook && mode === "uncovered" && args?.day === undefined) res.outlook.covers = false;
    if (res.outlook && mode === "quiet") res.outlook.areas = [];
    if (res.outlook === null && args?.day === 2) {
      res.outlook = { ...(wpcOutlookFor({ ...args, day: 1 }) as { outlook: Record<string, unknown> }).outlook, title: "WPC Day 2 Excessive Rainfall Outlook", subtitle: "Day 2 ERO" };
    }
    return Promise.resolve(res);
  });
  const { view, queryClient } = renderWithBackend(<LayerPanel availabilities={new Set()} />, base);
  const key = within(screen.getByTestId("legend-wpc-ero"));
  await waitFor(() => { expect(key.getByText("SLGT")).toBeTruthy(); });
  expect(key.getByText("MRGL")).toBeTruthy();
  await act(async () => { mode = "quiet"; await queryClient.invalidateQueries({ queryKey: ["wpc-outlook"] }); });
  await waitFor(() => { expect(key.getByText("No areas outlined (< 5% risk).")).toBeTruthy(); });
  await act(async () => { mode = "uncovered"; await queryClient.invalidateQueries({ queryKey: ["wpc-outlook"] }); });
  await waitFor(() => { expect(key.getByText("No WPC outlook covers this time.")).toBeTruthy(); });

  await act(async () => { mode = "normal"; await queryClient.invalidateQueries({ queryKey: ["wpc-outlook"] }); });
  fireEvent.click(screen.getByRole("button", { name: "Weather" }));
  fireEvent.click(within(screen.getByTestId("layer-row-wpc-ero")).getByRole("button", { expanded: false }));
  const editor = within(screen.getByTestId("layer-settings-wpc-ero"));
  expect(within(editor.getByRole("group", { name: "WPC outlook day" })).getAllByRole("button").map((b) => b.textContent)).toEqual(["Auto", "Day 1", "Day 2", "Day 3"]);
  await waitFor(() => { expect(editor.getByText("Forecast Discussion")).toBeTruthy(); });
  fireEvent.click(editor.getByRole("button", { name: /^Read Full Discussion · \d+ sections?$/, expanded: false }));
  expect(editor.getByRole("button", { name: "Hide Full Discussion", expanded: true })).toBeTruthy();
  expect(editor.getByText(/Repeated heavy rain bands/)).toBeTruthy();
  fireEvent.click(editor.getByRole("button", { name: "Day 2" }));
  expect(useMapStore.getState().wpcOutlookDay).toBe(2);
  await waitFor(() => { expect(editor.getByTestId("outlook-shown-ero").textContent).toContain("Day 2 ERO"); });
  expect(editor.getByText("Forecast Discussion")).toBeTruthy();
  view.unmount(); queryClient.clear();
});
