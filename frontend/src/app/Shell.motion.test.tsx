// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../lib/backend/fixtureTransport";
import { useAppStore } from "../stores/appStore";
import { useForecastDrawingStore } from "../stores/forecastDrawingStore";
import { useForecastStore } from "../stores/forecastStore";
import { useGraphicsStore } from "../stores/graphicsStore";
import { useMapStore } from "../stores/mapStore";
import { useUiStore } from "../stores/uiStore";
import { renderWithBackend } from "../test/backendHarness";
import { Shell } from "./Shell";
import { workspaceDefinition } from "./workspaces";

const { mapMounts } = vi.hoisted(() => ({ mapMounts: vi.fn() }));
vi.mock("../map/WeatherMap", async () => {
  const { useEffect } = await import("react");
  return { default: function MapStandIn() {
    useEffect(() => { mapMounts(); }, []);
    return <div data-testid="map-canvas" />;
  } };
});

const app = useAppStore.getState(), forecast = useForecastStore.getState(), graphics = useGraphicsStore.getState();
const map = useMapStore.getState(), ui = useUiStore.getState();
const drawing = useForecastDrawingStore.getInitialState();
beforeEach(() => {
  useAppStore.setState(app, true); useForecastStore.setState(forecast, true);
  useGraphicsStore.setState(graphics, true);
  useMapStore.setState(map, true); useUiStore.setState(ui, true);
  mapMounts.mockClear();
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }));
});
afterEach(() => { cleanup(); useForecastDrawingStore.setState(drawing, true); vi.unstubAllGlobals(); });

function pendingExit(element: HTMLElement) {
  let finish = (): void => undefined;
  const finished = new Promise<void>((resolve) => { finish = resolve; });
  Object.defineProperty(element, "getAnimations", { value: () => [{ finished }] });
  return finish;
}

it("keeps a drawn map mounted through recoverable errors and falls back for startup failure", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  const { queryClient } = renderWithBackend(<Shell />, createTransport());
  const loading = screen.getByRole("status", { name: "Loading map" });
  expect(loading.getAttribute("data-feedback")).toBe("loading");
  expect(loading.textContent).toContain("Preparing your weather workspace");
  const canvas = await screen.findByTestId("map-canvas");
  expect(screen.getByRole("status", { name: "Loading map" })).toBeTruthy();
  act(() => { useGraphicsStore.getState().setRendererReady(); });
  expect(screen.queryByRole("status", { name: "Loading map" })).toBeNull();
  expect(screen.getByTestId("map-canvas")).toBe(canvas);
  expect(mapMounts).toHaveBeenCalledTimes(1);
  act(() => { useGraphicsStore.getState().setRendererFailed("overlay", "Temporary shader failure"); });
  expect(useGraphicsStore.getState().panelErrors[0]?.message).toBe("Temporary shader failure");
  expect(screen.getByTestId("map-canvas")).toBe(canvas);
  expect(screen.queryByTestId("reduced-rendering")).toBeNull();
  act(() => { useGraphicsStore.getState().setRendererReady(); });
  expect(useGraphicsStore.getState().panelErrors[0]).toBeUndefined();
  expect(screen.getByTestId("map-canvas")).toBe(canvas);
  expect(mapMounts).toHaveBeenCalledTimes(1);
  act(() => { useGraphicsStore.getState().beginRendererAttempt(); });
  expect(screen.getByRole("status", { name: "Loading map" })).toBeTruthy();
  act(() => { useGraphicsStore.getState().setRendererFailed("timeout", "Test startup timeout"); });
  expect(screen.queryByRole("status", { name: "Loading map" })).toBeNull();
  expect(screen.getByTestId("reduced-rendering")).toBeTruthy();
  queryClient.clear();
});

it("hides Point controls only in Live Tracking and returns focus to Layers after closing station details", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  const { queryClient } = renderWithBackend(<Shell />, createTransport());
  await screen.findByTestId("map-canvas");
  expect(screen.getByRole("button", { name: "Point details" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Point details" }));
  expect(document.getElementById("map-details")?.querySelector('[data-testid="inspector"]')).toBeNull();
  expect(screen.getByRole("heading", { name: "Explore a Forecast Point" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Live Tracking" }));
  expect(screen.queryByRole("button", { name: "Point details" })).toBeNull();
  const layers = screen.getByRole("button", { name: "Layers" });
  fireEvent.click(layers);
  expect(screen.getByRole("heading", { name: "Layers" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Show point details" })).toBeNull();
  act(() => { useAppStore.getState().selectStation("72357"); });
  expect(await screen.findByRole("heading", { name: "Norman/Max Westheimer A, OK, USA" })).toBeTruthy();
  expect(screen.queryByRole("heading", { name: "Point" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Close map details" }));
  expect(useAppStore.getState().selectedStationId).toBe("72357");
  expect(document.activeElement).toBe(layers);
  fireEvent.click(screen.getByRole("button", { name: "Model Viewer" }));
  expect(screen.getByRole("button", { name: "Point details" })).toBeTruthy();
  queryClient.clear();
});

it("keeps the map clear of a floating forecast notice throughout Draw Forecast", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  useForecastDrawingStore.setState({ enabled: true });
  const { queryClient } = renderWithBackend(<Shell />, createTransport());
  try {
    await screen.findByTestId("map-canvas");
    for (const mode of ["idle", "draw", "edit"] as const) {
      act(() => { useForecastDrawingStore.setState({ mode }); });
      expect(screen.queryByRole("note", { name: "Unofficial user forecast" })).toBeNull();
    }
  } finally { queryClient.clear(); }
});

it("routes undo and redo shortcuts to a forecast draft outside text inputs", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  const { queryClient } = renderWithBackend(<><Shell /><input aria-label="Shortcut test input" /></>, createTransport());
  try {
    await screen.findByTestId("map-canvas");
    act(() => {
      const draft = useForecastDrawingStore.getState();
      draft.setEnabled(true);
      draft.startDraw();
      draft.addVertex([-100, 35]);
      draft.addVertex([-99, 36]);
    });
    const input = screen.getByRole("textbox", { name: "Shortcut test input" });
    fireEvent.keyDown(input, { key: "z", ctrlKey: true });
    expect(useForecastDrawingStore.getState().points).toHaveLength(2);
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(useForecastDrawingStore.getState().points).toEqual([[-100, 35]]);
    fireEvent.keyDown(document.body, { key: "y", ctrlKey: true });
    expect(useForecastDrawingStore.getState().points).toHaveLength(2);
  } finally { queryClient.clear(); }
});

it("transitions from Soundings to Model Viewer without rebuilding the map", async () => {
  const workspace = "sounding";
  useAppStore.getState().setActiveWorkspace(workspace);
  const { queryClient } = renderWithBackend(<Shell />, createTransport());
  const canvas = await screen.findByTestId("map-canvas");
  expect(canvas.parentElement?.hasAttribute("inert")).toBe(true);
  expect(mapMounts).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "Model Viewer" }));
  expect(screen.getByTestId("map-canvas")).toBe(canvas);
  fireEvent.click(screen.getByRole("button", { name: workspaceDefinition(workspace).label }));
  const panel = screen.getByTestId("workspace-panel");
  const finish = pendingExit(panel);

  fireEvent.click(screen.getByRole("button", { name: "Model Viewer" }));
  expect(screen.getByTestId("map-canvas")).toBe(canvas);
  expect(canvas.parentElement?.hasAttribute("inert")).toBe(false);
  expect(screen.getByTestId("map-overlay").parentElement?.dataset.motion).toBe("fade");
  expect(panel.dataset.motion).toBe("panel");
  expect(panel.hidden).toBe(true);
  expect(panel.hasAttribute("inert")).toBe(true);
  expect(panel.getAttribute("aria-hidden")).toBe("true");
  expect(screen.getByTestId("workspace-panel")).toBe(panel);

  await act(async () => { finish(); await Promise.resolve(); });
  expect(screen.queryByTestId("workspace-panel")).toBeNull();
  expect(mapMounts).toHaveBeenCalledTimes(1);
  queryClient.clear();
});

it("ignores an old exit when another workspace opens before it finishes", async () => {
  useAppStore.getState().setActiveWorkspace("overview");
  const { queryClient } = renderWithBackend(<Shell />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Model Viewer" }));
  await screen.findByTestId("map-canvas");
  fireEvent.click(screen.getByRole("button", { name: "Overview" }));
  const finish = pendingExit(screen.getByTestId("workspace-panel"));
  fireEvent.click(screen.getByRole("button", { name: "Model Viewer" }));
  fireEvent.click(screen.getByRole("button", { name: "Settings" }));
  await act(async () => { finish(); await Promise.resolve(); });
  expect(screen.getByTestId("workspace-panel").dataset.workspace).toBe("settings");
  expect(screen.getByTestId("workspace-panel").hasAttribute("inert")).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Model Viewer" }));
  await act(async () => { await Promise.resolve(); });
  expect(screen.queryByTestId("workspace-panel")).toBeNull();
  expect(mapMounts).toHaveBeenCalledTimes(1);
  queryClient.clear();
});

it("keeps the selected point and inspector state across model, parameter, layout and workspace changes", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  const snapshot = { center: [-97.4567890123, 35.2345678901] as [number, number], zoom: 6.375 };
  useMapStore.getState().setCameraSnapshot(snapshot);
  const fixture = createTransport("field-error");
  let release!: () => void;
  const pendingCatalog = new Promise<void>((resolve) => { release = resolve; });
  const { view, queryClient } = renderWithBackend(<Shell />, { ...fixture, call: (command, args) =>
    command === "get_map_catalog" && args?.model === "rap" ? pendingCatalog.then(() => fixture.call(command, args)) : fixture.call(command, args),
  });
  try {
    await screen.findByTestId("map-canvas");
    act(() => { useAppStore.getState().selectPoint({ latitude: 35.2345678901, longitude: -97.4567890123 }); });
    const selected = useAppStore.getState().selectedPoint;
    const user = userEvent.setup();
    await user.click(await screen.findByText("Forecast & Source"));
    expect(screen.getByText("Forecast & Source").closest("details")?.open).toBe(true);
    act(() => { useForecastStore.getState().setModel("rap"); });
    expect(screen.getByText("Forecast & Source").closest("details")?.open).toBe(true);
    expect(screen.getByText("Forecast & Source").closest("details")?.textContent).toContain("RAP");
    release();
    await waitFor(() => { expect(screen.getByText("Forecast & Source").closest("details")?.open).toBe(true); });
    for (const layout of [2, 4, 1] as const) {
      act(() => { useMapStore.getState().setProduct("tmp-2m"); useMapStore.getState().setPanelLayout(layout); });
      expect(screen.getByText("Forecast & Source").closest("details")?.open).toBe(true);
    }
    for (const workspace of ["overview", "settings", "status", "sounding", "live", "map"] as const) {
      act(() => { useAppStore.getState().setActiveWorkspace(workspace); });
      expect(useAppStore.getState().selectedPoint).toBe(selected);
      expect(useMapStore.getState().cameraSnapshot).toEqual(snapshot);
    }
    await waitFor(() => { expect(screen.getByText("Forecast & Source").closest("details")?.open).toBe(true); });
    expect(screen.getByRole("button", { name: "Point details" }).getAttribute("aria-expanded")).toBe("true");
    await user.click(screen.getByRole("button", { name: "Close map details" }));
    act(() => {
      useForecastStore.getState().setModel("hrrr"); useMapStore.getState().setProduct("dpt-2m"); useMapStore.getState().setPanelLayout(2);
      useAppStore.getState().setActiveWorkspace("settings");
    });
    act(() => { useAppStore.getState().setActiveWorkspace("map"); });
    expect(screen.getByRole("button", { name: "Point details" }).getAttribute("aria-expanded")).toBe("false");
    expect(useAppStore.getState().selectedPoint).toBe(selected);
  } finally { view.unmount(); queryClient.clear(); }
});

it("retains Layers across workspace changes and restores focus without clearing the point", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  const { view, queryClient } = renderWithBackend(<Shell />, createTransport("field-error"));
  try {
    await screen.findByTestId("map-canvas");
    act(() => { useAppStore.getState().selectPoint({ latitude: 35.23, longitude: -97.46 }); });
    const selected = useAppStore.getState().selectedPoint;
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Close map details" }));
    await user.click(screen.getByRole("button", { name: "Layers" }));
    act(() => { useAppStore.getState().setActiveWorkspace("sounding"); });
    act(() => { useAppStore.getState().setActiveWorkspace("map"); });
    expect(screen.getByRole("button", { name: "Layers" }).getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("heading", { name: "Layers" })).toBeTruthy();
    expect(useAppStore.getState().selectedPoint).toBe(selected);
    expect(screen.getByRole("dialog", { name: "Layers" }).getAttribute("data-movable")).toBe("true");
    await user.click(screen.getByRole("button", { name: "Close layers" }));
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Layers" })).toBeNull(); });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Layers" }));
    await user.click(screen.getByRole("button", { name: "Layers" }));
    fireEvent.keyDown(screen.getByRole("dialog", { name: "Layers" }), { key: "Escape" });
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Layers" })).toBeNull(); });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Layers" }));
    expect(useAppStore.getState().selectedPoint).toBe(selected);
  } finally { view.unmount(); queryClient.clear(); }
});
