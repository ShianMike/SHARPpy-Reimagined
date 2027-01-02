// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, expect, it, vi } from "vitest";
import catalog from "@contracts/public/map/catalog.json";
import { useAppStore } from "../../stores/appStore";
import { useMapStore } from "../../stores/mapStore";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { renderWithBackend } from "../../test/backendHarness";
import { MapPanel } from "./MapPanel";
import { useGraphicsStore } from "../../stores/graphicsStore";

const mockCenter = vi.hoisted(() => ({ lat: 35.2345, lng: -97.4567 }));
const scene = vi.hoisted(() => vi.fn<() => object | undefined>());
vi.mock("../runtime/MapRuntime", () => ({ MapRuntime: class {
  map = { getCenter: () => mockCenter };
  constructor(container: HTMLElement) { const canvas = document.createElement("canvas"); canvas.tabIndex = 0; container.append(canvas); }
  dispose() {}
} }));
vi.mock("../panelScene", () => ({ usePanelScene: () => scene() ?? { blocked: "hidden", request: null, product: null, frame: { data: undefined }, issues: [] } }));
vi.mock("../controls/ParameterScale", () => ({ ParameterScale: () => <aside aria-label="Parameter scale" />, ModelLayerButton: () => null }));
vi.mock("../../features/tracking/RadarScale", () => ({ RadarScale: () => <aside aria-label="Radar scale" /> }));
vi.mock("../hover/FieldTooltip", () => ({ FieldTooltip: () => null }));

afterEach(() => {
  scene.mockReset();
  mockCenter.lat = 35.2345;
  mockCenter.lng = -97.4567;
  cleanup();
  useAppStore.setState(useAppStore.getInitialState(), true);
  useMapStore.setState(useMapStore.getInitialState(), true);
});

it("keeps progress off the title line, preserves the full name and shows load failures", () => {
  const product = catalog.products.find(({ key }) => key === "thetae-2m");
  if (!product) throw new Error("Missing long product label in the map fixture");
  const field = {
    blocked: null, comparison: null, catalog: {}, variant: null, product,
    request: { forecastHour: 5 }, frame: { isFetching: true, isError: false }, issues: [],
  };
  scene.mockReturnValue(field);
  useAppStore.getState().setActiveWorkspace("map");
  useMapStore.getState().setPanelLayout(4);
  const { view } = renderWithBackend(<MapPanel panel={0} layout={4} />, createTransport());
  const title = screen.getByTestId("panel-chip-1");
  expect(title.getAttribute("title")).toBe(product.label);
  expect(title.getAttribute("aria-label")).toContain(product.label);
  expect(title.getAttribute("aria-busy")).toBe("true");
  expect(title.getAttribute("aria-description")).toBe("Loading F005");
  expect(title.textContent).toContain(product.shortLabel);
  expect(title.textContent).not.toContain(product.label);
  expect(title.textContent).not.toContain("Loading");
  scene.mockReturnValue({ ...field, frame: { isFetching: false, isError: true } });
  view.rerender(<MapPanel panel={0} layout={4} />);
  expect(title.getAttribute("aria-busy")).toBeNull();
  expect(title.textContent).toContain("F005 could not be loaded");
});

it.each([["map", "Parameter scale"], ["live", "Radar scale"]] as const)(
  "only shows the %s scale in its active workspace while keeping the map mounted",
  (workspace, name) => {
    const app = useAppStore.getState();
    app.setActiveWorkspace(workspace);
    renderWithBackend(<MapPanel panel={0} layout={1} />, createTransport());
    const canvas = screen.getByTestId("map").querySelector("canvas");
    expect(canvas).not.toBeNull();
    expect(screen.getByRole("complementary", { name })).toBeTruthy();
    for (const other of ["sounding", "overview", "settings", "status"] as const) {
      act(() => { app.setActiveWorkspace(other); });
      expect(screen.queryByRole("complementary")).toBeNull();
    }
    act(() => { app.setActiveWorkspace(workspace); });
    expect(screen.getByRole("complementary", { name })).toBeTruthy();
    expect(screen.getByTestId("map").querySelector("canvas")).toBe(canvas);
  },
);

it("dates a retained GOES scan during refresh and clears the status when the new image arrives", () => {
  useAppStore.getState().setActiveWorkspace("live");
  const field = { blocked: "hidden", request: null, product: null, frame: { data: undefined }, issues: [] };
  scene.mockReturnValue({ ...field, retainedSatelliteTime: "2026-10-17T07:48:00Z" });
  const { view } = renderWithBackend(<MapPanel panel={0} layout={1} />, createTransport());
  expect(screen.getByRole("status", { name: "GOES scan" }).textContent).toContain("2026-10-17 07:48Z");
  expect(screen.queryByRole("button", { name: "Retry satellite" })).toBeNull();
  scene.mockReturnValue({ ...field, retainedSatelliteTime: null });
  view.rerender(<MapPanel panel={0} layout={1} />);
  expect(screen.queryByRole("status", { name: "GOES scan" })).toBeNull();
});

it("allocates one secondary canvas on effect replay and none for a cancelled mount", async () => {
  const { container, unmount } = renderWithBackend(<StrictMode><MapPanel panel={1} layout={2} /></StrictMode>, createTransport()).view;
  await waitFor(() => { expect(container.querySelectorAll("canvas")).toHaveLength(1); });
  unmount();
  const cancelled = renderWithBackend(<MapPanel panel={2} layout={4} />, createTransport());
  const panel = screen.getByTestId("map-panel-3");
  cancelled.view.unmount();
  await act(async () => { await Promise.resolve(); });
  expect(panel.querySelector("canvas")).toBeNull();
});

it("shows a failed secondary panel and recovers without clearing products or the camera", () => {
  const initial = useGraphicsStore.getState();
  const map = useMapStore.getState();
  useAppStore.getState().setActiveWorkspace("map");
  renderWithBackend(<MapPanel panel={2} layout={1} />, createTransport());
  try {
    act(() => { useGraphicsStore.getState().setRendererFailed("overlay", "shader failed", 2); });
    expect(screen.getByRole("alert").textContent).toContain("Panel 3 drawing stopped");
    act(() => { useGraphicsStore.getState().setRendererReady(2); });
    expect(screen.queryByRole("alert")).toBeNull();
    act(() => { useGraphicsStore.getState().setRendererFailed("constructor", "context unavailable", 2); });
    fireEvent.click(screen.getByRole("button", { name: "Reload maps" }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(useGraphicsStore.getState().mapAttempt).toBe(initial.mapAttempt + 1);
    expect(useMapStore.getState().panels).toBe(map.panels);
    expect(useMapStore.getState().cameraSnapshot).toBe(map.cameraSnapshot);
  } finally { useGraphicsStore.setState(initial, true); }
});

it("inspects the focused map centre on Enter while preserving Live Tracking's keyboard behavior", async () => {
  useAppStore.getState().setActiveWorkspace("map");
  renderWithBackend(<MapPanel panel={0} layout={1} />, createTransport());
  const map = screen.getByTestId("map");
  await waitFor(() => { expect(map.querySelector("canvas")).not.toBeNull(); });
  const canvas = map.querySelector("canvas");
  if (canvas === null) throw new Error("Map canvas missing");
  fireEvent.keyDown(canvas, { key: "ArrowRight" });
  expect(useAppStore.getState().selectedPoint).toBeNull();
  fireEvent.keyDown(canvas, { key: "Enter" });
  expect(useAppStore.getState().selectedPoint).toEqual({ latitude: 35.2345, longitude: -97.4567 });
  act(() => { useAppStore.getState().clearSelection(); useAppStore.getState().setActiveWorkspace("live"); });
  fireEvent.keyDown(canvas, { key: "Enter" });
  expect(useAppStore.getState().selectedPoint).toBeNull();
});

it("wraps multi-world longitudes before selecting a point with Enter", async () => {
  mockCenter.lng = -457.4567;
  useAppStore.getState().setActiveWorkspace("map");
  renderWithBackend(<MapPanel panel={0} layout={1} />, createTransport());
  const map = screen.getByTestId("map");
  await waitFor(() => { expect(map.querySelector("canvas")).not.toBeNull(); });
  const canvas = map.querySelector("canvas");
  if (canvas === null) throw new Error("Map canvas missing");
  fireEvent.keyDown(canvas, { key: "Enter" });
  const point = useAppStore.getState().selectedPoint;
  expect(point?.latitude).toBe(35.2345);
  expect(point?.longitude).toBeCloseTo(-97.4567, 6);
});
