// @vitest-environment jsdom
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useMapStore } from "../../stores/mapStore";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { renderWithBackend } from "../../test/backendHarness";
import { AvailabilityControl } from "./AvailabilityControl";
import { SatelliteControls } from "./SatelliteControls";
import { RadarControls } from "./OverlayControls";
import { ReportControls } from "./ReportControls";

const initial = useMapStore.getState();
beforeEach(() => { useMapStore.setState(initial, true); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it("chooses provider settings through custom menus and preserves numeric and automatic values", async () => {
  renderWithBackend(<><RadarControls /><SatelliteControls /><ReportControls /><AvailabilityControl /></>, createTransport("overlay-error"));
  const radar = screen.getByRole("combobox", { name: "Radar" });
  await userEvent.click(radar);
  await userEvent.keyboard("{End}{Enter}");
  expect(useMapStore.getState().radarScope).toBe("site");
  expect(useMapStore.getState().radarProduct).toBeNull();
  expect(document.activeElement).toBe(radar);
  const site = await screen.findByRole("combobox", { name: "Site" });
  await userEvent.click(site);
  await userEvent.click(screen.getByRole("option", { name: "KTLX" }));
  expect(useMapStore.getState().radarSite).toBe("KTLX");
  await userEvent.click(site);
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(useMapStore.getState().radarSite).toBeNull();
  const product = await screen.findByRole("combobox", { name: "Product" });
  await userEvent.click(product);
  const lastProduct = within(screen.getByRole("listbox", { name: "Product" })).getAllByRole("option").at(-1)?.getAttribute("value");
  await userEvent.keyboard("{End}{Enter}");
  expect(useMapStore.getState().radarProduct).toBe(lastProduct);
  await userEvent.click(radar);
  await userEvent.keyboard("{Home}{Enter}");
  expect(useMapStore.getState().radarProduct).toBeNull();
  expect(screen.queryByRole("combobox", { name: "Site" })).toBeNull();

  const channel = screen.getByRole("combobox", { name: "Channel" });
  await userEvent.click(channel);
  await userEvent.keyboard("{End}{Enter}");
  expect(useMapStore.getState().satelliteChannel).toBe("visible");
  const window = await screen.findByRole("combobox", { name: "Event window" });
  await userEvent.click(window);
  await userEvent.keyboard("{Home}{Enter}");
  expect(useMapStore.getState().reportWindowS).toBe(7200);
  const hazard = screen.getByRole("combobox", { name: "Hazard" });
  await userEvent.click(hazard);
  await userEvent.click(screen.getByRole("option", { name: "Tornado" }));
  expect(useMapStore.getState().reportFilter).toBe("tornado");
  await userEvent.click(hazard);
  await userEvent.keyboard("{End}{Escape}");
  expect(useMapStore.getState().reportFilter).toBe("tornado");
  expect(document.activeElement).toBe(hazard);

  const availability = screen.getByRole("combobox", { name: "Availability" });
  await userEvent.click(availability);
  const release = within(screen.getByRole("listbox", { name: "Availability" })).getAllByRole("option")[1]?.getAttribute("value");
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(useMapStore.getState().availabilityTime).toBe(release);
  await userEvent.click(availability);
  await userEvent.keyboard("{Home}{Enter}");
  expect(useMapStore.getState().availabilityTime).toBeNull();
});

it("keeps GOES coverage and compatible bands per panel and can fit the selected area", async () => {
  const store = useMapStore.getState();
  useMapStore.setState({ view: "live" });
  store.setPanelLayout(2);
  store.setActivePanel(1);
  const onRegionChange = vi.fn();
  renderWithBackend(<SatelliteControls onRegionChange={onRegionChange} />, createTransport());
  const choose = async (label: string, option: string) => {
    await userEvent.click(screen.getByRole("combobox", { name: label }));
    await userEvent.click(await screen.findByRole("option", { name: option }));
  };
  await choose("Coverage", "Pacific & West Coast");
  await choose("Channel", "Visible");
  expect(useMapStore.getState().livePanels[1]?.satelliteChannel).toBe("west:visible");
  await choose("Coverage", "Alaska");
  expect(useMapStore.getState().livePanels[1]?.satelliteChannel).toBe("alaska:infrared");
  expect(screen.getByRole("status").textContent).toMatch(/Switched to Clean IR/);
  await userEvent.click(screen.getByRole("button", { name: "Fit coverage" }));
  expect(onRegionChange).toHaveBeenCalledWith([[-180, 48], [-126, 73]]);
  await userEvent.click(screen.getByRole("combobox", { name: "Channel" }));
  expect(screen.queryByRole("option", { name: "Visible" })).toBeNull();
  await userEvent.click(screen.getByRole("option", { name: "Upper water vapor" }));
  await choose("Coverage", "Caribbean & Gulf");
  expect(useMapStore.getState().livePanels[1]?.satelliteChannel).toBe("carib:upper");
  expect(useMapStore.getState().livePanels[0]?.satelliteChannel).toBe("infrared");
});
