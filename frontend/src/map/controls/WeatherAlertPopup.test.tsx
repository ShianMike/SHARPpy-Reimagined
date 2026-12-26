// @vitest-environment jsdom
import fixture from "@contracts/public/map/alerts.json";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseWeatherAlerts } from "../../lib/contracts/weatherAlerts";
import { useMapStore } from "../../stores/mapStore";
import { renderWithBackend, scriptedTransport } from "../../test/backendHarness";
import { useHoverStore } from "../hover/hoverStore";
import { NwsBulletin } from "./NwsBulletin";
import { WeatherAlertPopup } from "./WeatherAlertPopup";

const { alerts } = parseWeatherAlerts(fixture);
const pick = { kind: "alert" as const, panel: 0, id: "synthetic-warning", point: [-97, 35] as const };

beforeEach(() => {
  useMapStore.setState({ view: "live" });
  useMapStore.getState().setLayerVisible("warnings", true);
  useMapStore.getState().setLayerVisible("watches", true);
});
afterEach(() => {
  cleanup();
  useMapStore.setState(useMapStore.getInitialState(), true);
  useHoverStore.setState(useHoverStore.getInitialState(), true);
});

it("loads on click only, keeps the full text when the pointer leaves and switches overlapping bulletins by ID", async () => {
  const transport = createTransport();
  const requests = vi.spyOn(transport, "call");
  const { queryClient } = renderWithBackend(<WeatherAlertPopup panel={0} alerts={alerts} />, transport);
  expect(requests).not.toHaveBeenCalled();
  act(() => { useHoverStore.setState({ pinned: pick }); });
  const dialog = screen.getByRole("dialog", { name: "Tornado Warning" });
  await screen.findByText("NWS instructions");
  expect(dialog.textContent).toContain("The simulated storm is moving northeast toward Norman.");
  expect(dialog.textContent).toContain("This is a simulated warning. No action is necessary.");
  expect(dialog.textContent).toContain("Cleveland, OK; McClain, OK");
  expect(requests).toHaveBeenCalledWith("get_weather_alert_detail", { alertId: pick.id });
  act(() => { useHoverStore.getState().clear(true); });
  fireEvent.pointerDown(document.body);
  expect(screen.getByRole("dialog")).toBe(dialog);
  fireEvent.click(screen.getByRole("button", { name: "Next alert, Tornado Watch" }));
  await screen.findByText(/The watch includes Cleveland/u);
  expect(screen.getByRole("dialog", { name: "Tornado Watch" })).toBe(dialog);
  expect(screen.queryByText("NWS instructions")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Next alert, Tornado Warning" }));
  expect(screen.getByText("NWS instructions")).toBeTruthy();
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => { useHoverStore.setState({ pinned: pick }); });
  expect(screen.getByText("NWS instructions")).toBeTruthy();
  expect(requests).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "Close alert" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  queryClient.clear();
});

it("rejects a mismatched response, retries the selected ID and excludes hidden alerts", async () => {
  const bulletin = { id: pick.id, areaDesc: null, senderName: null, description: "First line.\n\n" + "Details. ".repeat(400) + "Last line.", instruction: null };
  const transport = scriptedTransport({ get_weather_alert_detail: [{ ...bulletin, id: "wrong" }, bulletin] });
  useMapStore.getState().setLayerVisible("watches", false);
  useHoverStore.setState({ pinned: pick });
  const { queryClient } = renderWithBackend(<WeatherAlertPopup panel={0} alerts={alerts} />, transport);
  await screen.findByRole("alert");
  expect(screen.queryByRole("button", { name: /Next alert/u })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  const last = await screen.findByText(/Last line/u);
  expect([last.previousElementSibling?.textContent, last.textContent].join("\n\n")).toBe(bulletin.description);
  act(() => { useMapStore.getState().setLayerVisible("warnings", false); });
  await waitFor(() => { expect(useHoverStore.getState().pinned).toBeNull(); });
  expect(screen.queryByRole("dialog")).toBeNull();
  queryClient.clear();
});

it("lays out river warnings as fields, reflows wrapped lines and keeps forecast details together", () => {
  const description = [
    "...The Flood Warning continues for the following rivers in", "Washington...", "",
    "Skokomish River At Potlatch affecting Mason County.", "",
    "* WHAT...Minor flooding is forecast.", "", "* WHERE...Skokomish River at Potlatch.",
    "* WHEN...Until Tuesday afternoon.", "* IMPACTS...At 16.5 feet, water flows over",
    "  West Bourgault Road.", "", "* ADDITIONAL DETAILS...",
    "- At 3:30 AM PST the stage was 16.2 feet.", "- Forecast...The river will slowly recede",
    "  before rising again.", "- http://www.weather.gov/safety/flood",
  ].join("\r\n");
  const { container } = render(<NwsBulletin text={description} />);
  expect(screen.getByText("The Flood Warning continues for the following rivers in Washington")).toBeTruthy();
  expect(screen.getByText("Skokomish River At Potlatch affecting Mason County.")).toBeTruthy();
  expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual(["What", "Where", "When", "Impacts"]);
  expect(screen.getAllByRole("definition").map((value) => value.textContent)).toEqual([
    "Minor flooding is forecast.", "Skokomish River at Potlatch.", "Until Tuesday afternoon.",
    "At 16.5 feet, water flows over West Bourgault Road.",
  ]);
  expect(screen.getByRole("heading", { name: "Additional details" })).toBeTruthy();
  expect(screen.getAllByRole("listitem")).toHaveLength(3);
  expect(screen.getByText("Forecast").closest("li")?.textContent).toContain("The river will slowly recede before rising again.");
  expect(screen.getByRole("link").getAttribute("href")).toBe("https://www.weather.gov/safety/flood");
  expect(container.textContent).not.toMatch(/\.\.\.|\*/u);
});

it("keeps instructions, unfamiliar text and untrusted links as supplied", () => {
  const { container } = render(<NwsBulletin text={"Stay away from\nflooded areas.\n\nSee www.weather.gov.\n\nLocal...note: <img> https://weather.gov.example.com/"} />);
  expect(screen.getByText("Stay away from flooded areas.")).toBeTruthy();
  expect(screen.getByRole("link").getAttribute("href")).toBe("https://www.weather.gov");
  expect(screen.getByText("Local...note: <img> https://weather.gov.example.com/")).toBeTruthy();
  expect(container.querySelector("img")).toBeNull();
});

it("recognizes unstarred hazard fields, marine forecast periods and additional details written as prose", () => {
  render(<NwsBulletin text={"HAZARD...Wind.\nSOURCE...Radar.\nIMPACT...High waves.\n\n.TODAY...NE wind 10 to 20 kt.\n.SUN NIGHT...Seas 7 to\n9 ft.\n\n* ADDITIONAL DETAILS...Wind will increase."} />);
  expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual(["Hazard", "Source", "Impact", "Today", "Sun night"]);
  expect(screen.getByText("Seas 7 to 9 ft.")).toBeTruthy();
  expect(screen.getByText("Wind will increase.")).toBeTruthy();
});
