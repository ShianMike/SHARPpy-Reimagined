// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { CONUS_BOUNDS, type RegionBounds } from "../runtime/camera";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useMapStore } from "../../stores/mapStore";
import { renderWithBackend } from "../../test/backendHarness";
import { MapToolbar } from "./MapToolbar";

function renderToolbar(onRegionChange: (bounds: RegionBounds) => void = () => undefined) {
  return renderWithBackend(<MapToolbar feedbackTarget={null} onZoomIn={() => undefined}
    onZoomOut={() => undefined} onRegionChange={onRegionChange} onLayoutChange={useMapStore.getState().setPanelLayout} />, createTransport());
}

afterEach(() => {
  cleanup();
  useAppStore.setState(useAppStore.getInitialState(), true);
  useForecastStore.setState(useForecastStore.getInitialState(), true);
  useMapStore.setState(useMapStore.getInitialState(), true);
});

function openPicker() {
  const trigger = screen.getByRole("button", { name: "Map Layout" });
  fireEvent.click(trigger);
  return within(screen.getByRole("dialog", { name: "Map Layout" }));
}

it.each(["map", "live"] as const)("offers region jumps without changing the %s workspace or its panel selection", (workspace) => {
  useAppStore.getState().setActiveWorkspace(workspace);
  useMapStore.setState({ view: workspace, panelLayout: 4, activePanel: 2 });
  const panels = useMapStore.getState().panels;
  const onRegionChange = vi.fn<(bounds: RegionBounds) => void>();
  renderToolbar(onRegionChange);
  const trigger = screen.getByRole("button", { name: "Map Region" });
  fireEvent.click(trigger);
  const picker = within(screen.getByRole("dialog", { name: "Map Region" }));
  const conus = picker.getByRole("button", { name: "CONUS" });
  expect(document.activeElement).toBe(conus);
  fireEvent.keyDown(conus, { key: "Escape" });
  expect(onRegionChange).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(trigger);
  for (const [name, longitude, latitude] of [
    ["CONUS", -97, 35], ["Europe", 15, 50], ["Central Europe", 13.4, 52.5], ["Japan", 139.7, 35.7],
    ["Brazil", -48, -16], ["Australia", 151, -34],
  ] as const) {
    fireEvent.click(trigger);
    fireEvent.click(within(screen.getByRole("dialog", { name: "Map Region" })).getByRole("button", { name }));
    const bounds = onRegionChange.mock.lastCall?.[0];
    if (!bounds) throw new Error(`Missing ${name} view`);
    const [[west, south], [east, north]] = bounds;
    if (name === "CONUS") expect(bounds).toEqual(CONUS_BOUNDS);
    expect(west).toBeLessThan(longitude);
    expect(east).toBeGreaterThan(longitude);
    expect(south).toBeLessThan(latitude);
    expect(north).toBeGreaterThan(latitude);
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(trigger);
  }
  expect(onRegionChange).toHaveBeenCalledTimes(6);
  expect(useMapStore.getState().panels).toBe(panels);
  expect(useMapStore.getState().activePanel).toBe(2);
  expect(useMapStore.getState().panelLayout).toBe(4);
});

it("keeps the active layout on the toolbar and opens the other choices on demand", () => {
  useAppStore.getState().setActiveWorkspace("map");
  const { view, queryClient } = renderToolbar();
  const toolbar = within(screen.getByRole("toolbar", { name: "Map" }));
  const trigger = toolbar.getByRole("button", { name: "Map Layout" });
  try {
    expect(toolbar.queryByRole("button", { name: "Four panels" })).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
    const single = openPicker();
    expect(document.activeElement).toBe(single.getByRole("button", { name: "One map", pressed: true }));
    expect(single.queryByRole("button", { name: "Compare runs" })).toBeNull();
    fireEvent.click(single.getByRole("button", { name: "Two panels" }));
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(trigger.getAttribute("aria-description")).toBe("Two panels");
    expect(document.activeElement).toBe(trigger);

    const split = openPicker();
    expect(split.getByRole("button", { name: "Compare runs", pressed: false })).toBeTruthy();
    fireEvent.click(split.getByRole("button", { name: "Four panels" }));
    expect(useMapStore.getState().panelLayout).toBe(4);
    act(() => { useAppStore.getState().setActiveWorkspace("live"); });
    const live = openPicker();
    expect(live.queryByRole("button", { name: "Compare runs" })).toBeNull();
    expect(live.getByRole("button", { name: "Four panels", pressed: true })).toBe(document.activeElement);
    fireEvent.keyDown(live.getByRole("button", { name: "Four panels" }), { key: "Escape" });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(trigger);
  } finally {
    view.unmount();
    queryClient.clear();
  }
});

it("disables both comparison toggles while a forecast export is running", () => {
  useAppStore.getState().setActiveWorkspace("map");
  useMapStore.getState().setPanelLayout(4);
  useForecastStore.getState().setRunComparison({ primary: "refd-1km", secondary: "tmp-2m" }, 3);
  const { view, queryClient } = renderToolbar();
  try {
    const picker = openPicker();
    const compare = picker.getByRole("button", { name: "Compare runs", pressed: true });
    const parameters = screen.getByRole("button", { name: "Compare two parameters", pressed: true });
    act(() => { useForecastStore.setState({ exporting: true }); });
    expect(compare).toHaveProperty("disabled", true);
    expect(parameters).toHaveProperty("disabled", true);
    act(() => { useForecastStore.setState({ exporting: false }); });
    expect(compare).toHaveProperty("disabled", false);
    expect(parameters).toHaveProperty("disabled", false);
    fireEvent.click(picker.getByRole("button", { name: "One map" }));
    expect(useForecastStore.getState().runComparison).toBeNull();
    expect(useMapStore.getState().panelLayout).toBe(1);
  } finally {
    view.unmount();
    queryClient.clear();
  }
});
