// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { useMapStore } from "../../stores/mapStore";
import { useUiStore } from "../../stores/uiStore";
import { renderWithBackend } from "../../test/backendHarness";
import { LiveRadarControls } from "./LiveRadarControls";

const map = useMapStore.getState(), app = useAppStore.getState(), forecast = useForecastStore.getState();
const clock = useLiveTrackingStore.getState(), ui = useUiStore.getState();
beforeEach(() => {
  useMapStore.setState(map, true); useAppStore.setState(app, true); useForecastStore.setState(forecast, true);
  useLiveTrackingStore.setState({ ...clock, now: Date.parse("2026-10-17T08:00:00Z"), selectedTime: null }, true);
  useUiStore.setState(ui, true);
});
afterEach(cleanup);

it("keeps radar toolbar choices in the active live panel and reports the source's actual tilt support", async () => {
  useAppStore.getState().setActiveWorkspace("live");
  const { view, queryClient } = renderWithBackend(<LiveRadarControls />, createTransport());
  await waitFor(() => { expect(screen.getByRole("combobox", { name: "Site Product" }).textContent).toContain("Composite Reflectivity"); });
  expect(screen.getByRole("button", { name: "Site Tilt" }).textContent).toContain("All tilts");
  const network = screen.getByRole("combobox", { name: "Network" });
  fireEvent.click(network);
  const networkPicker = screen.getByRole("dialog", { name: "Network" });
  expect(within(networkPicker).getByRole("option", { name: "All networks" }).textContent).toBe("All networks");
  expect(networkPicker.getAttribute("data-movable")).toBe("true");
  expect(within(networkPicker).getByRole("button", { name: "Move popup" })).toBeTruthy();
  fireEvent.click(within(networkPicker).getByRole("button", { name: "Close network picker" }));
  expect(document.activeElement).toBe(network);
  fireEvent.click(screen.getByRole("combobox", { name: "Site" }));
  const sitePicker = screen.getByRole("dialog", { name: "Site" });
  const search = within(sitePicker).getByRole("searchbox", { name: "Find a radar by code or place name" });
  fireEvent.change(search, { target: { value: "KTLX" } });
  const site = await screen.findByRole("option", { name: "KTLX" });
  expect(within(sitePicker).getAllByRole("option")).toHaveLength(1);
  expect(within(sitePicker).getByRole("status").textContent).toMatch(/^1 of \d+$/u);
  fireEvent.keyDown(search, { key: "ArrowDown" });
  expect(document.activeElement).toBe(site);
  fireEvent.click(site);
  expect(document.activeElement).toBe(screen.getByRole("combobox", { name: "Site" }));
  fireEvent.click(screen.getByRole("combobox", { name: "Site Product" }));
  expect(screen.getByRole("dialog", { name: "Site Product" }).getAttribute("data-movable")).toBe("true");
  fireEvent.click(screen.getByRole("option", { name: "Velocity" }));
  await waitFor(() => { expect(screen.getByRole("combobox", { name: "Site Tilt" }).textContent).toContain("0.5°"); });
  fireEvent.click(screen.getByRole("combobox", { name: "Site Tilt" }));
  expect(screen.getByRole("dialog", { name: "Site Tilt" }).getAttribute("data-movable")).toBe("true");
  expect(screen.queryByRole("option", { name: "−0.2°" })).toBeNull();
  expect(screen.queryByRole("option", { name: "0.0° / 0.2°" })).toBeNull();
  expect(screen.queryByRole("option", { name: "0.3° / 0.4°" })).toBeNull();
  expect(screen.queryByText("Requires an available scan at this elevation")).toBeNull();
  fireEvent.click(screen.getByRole("option", { name: "1.3° / 1.5°" }));
  const chosen = useMapStore.getState().livePanels[0];
  expect(chosen).toMatchObject({ radarScope: "site", radarSite: "KTLX", radarProduct: "velocity", radarTilt: "1" });
  act(() => { useMapStore.getState().setPanelLayout(2); useMapStore.getState().setActivePanel(1); });
  expect(screen.getByRole("combobox", { name: "Site" }).textContent).toContain("CONUS mosaic");
  expect(screen.getByRole("combobox", { name: "Site Product · 2" }).textContent).toContain("Composite Reflectivity");
  expect(screen.getByRole("button", { name: "Site Tilt" }).textContent).toContain("All tilts");
  expect(useMapStore.getState().livePanels[0]).toBe(chosen);
  expect(useMapStore.getState().panels).toBe(map.panels);
  act(() => { useMapStore.getState().setActivePanel(0); });
  expect(screen.getByRole("combobox", { name: "Site" }).textContent).toContain("KTLX");
  expect(screen.getByRole("combobox", { name: "Site Product" }).textContent).toContain("Velocity");
  expect(screen.getByRole("combobox", { name: "Site Tilt" }).textContent).toContain("1.3° / 1.5°");
  act(() => { useMapStore.getState().setActivePanel(0); useMapStore.getState().setRadarProduct("one-hour"); });
  expect(screen.getByRole("button", { name: "Site Tilt" }).textContent).toContain("Not applicable");
  view.unmount(); queryClient.clear();
});

it("keeps network filters separate across live radar panels", async () => {
  useAppStore.getState().setActiveWorkspace("live");
  useMapStore.getState().setPanelLayout(2);
  const { view, queryClient } = renderWithBackend(<LiveRadarControls />, createTransport());
  try {
    await waitFor(() => { expect(screen.getByRole("combobox", { name: "Site Product" }).textContent).toContain("Composite Reflectivity"); });
    fireEvent.click(screen.getByRole("combobox", { name: "Network" }));
    const otherOption = await waitFor(() => {
      const found = screen.getAllByRole("option").find((option) => !option.textContent.includes("All networks"));
      if (found === undefined) throw new Error("Waiting for network options");
      return found;
    });
    fireEvent.click(otherOption);
    act(() => { useMapStore.getState().setActivePanel(1); });
    expect(screen.getByRole("combobox", { name: "Network" }).textContent).toContain("All networks");
    act(() => { useMapStore.getState().setActivePanel(0); });
    expect(screen.getByRole("combobox", { name: "Network" }).textContent).not.toContain("All networks");
  } finally {
    view.unmount();
    queryClient.clear();
  }
});
