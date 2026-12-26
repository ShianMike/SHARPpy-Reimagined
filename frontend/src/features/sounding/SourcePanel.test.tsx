// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { useAppStore } from "../../stores/appStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { renderWithBackend } from "../../test/backendHarness";
import { SourcePanel } from "./SourcePanel";
import { RELEASE_HOURS } from "./soundingTime";

afterEach(() => { cleanup(); useAppStore.setState(useAppStore.getInitialState(), true); useSoundingStore.setState(useSoundingStore.getInitialState(), true); });

it("moves focus and the visible form together at the ends of the source tabs", async () => {
  const user = userEvent.setup();
  renderWithBackend(<SourcePanel />, createTransport());
  await user.click(screen.getByRole("tab", { name: "Obs." }));
  await user.keyboard("{End}");
  expect(document.activeElement).toBe(screen.getByRole("tab", { name: "File", selected: true }));
  expect(screen.getByRole("combobox", { name: "Import format" })).toBeTruthy();
  await user.keyboard("{Home}");
  expect(document.activeElement).toBe(screen.getByRole("tab", { name: "Obs.", selected: true }));
  expect(screen.getByRole("textbox", { name: "Station" })).toBeTruthy();
});

it("shows the station location and keeps typed coordinates when changing ERA5 location mode", async () => {
  const user = userEvent.setup();
  useAppStore.getState().selectStation("72202");
  renderWithBackend(<SourcePanel />, createTransport());
  await screen.findByText("Miami, FL, USA");
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Station" }).value).toBe("72202");
  expect(screen.getByText("25.76° N, 80.38° W")).toBeTruthy();
  await user.click(screen.getByRole("tab", { name: "ERA5" }));
  const station = screen.getByRole("radio", { name: "Station", checked: true });
  expect(screen.getByText("Miami, FL, USA")).toBeTruthy();
  const coordinates = screen.getByRole("radio", { name: "Coordinates" });
  await user.click(coordinates);
  await user.type(screen.getByRole("textbox", { name: "Latitude, degrees north" }), "35.2");
  await user.click(station);
  expect(screen.queryByRole("textbox", { name: "Latitude, degrees north" })).toBeNull();
  await user.click(coordinates);
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Latitude, degrees north" }).value).toBe("35.2");
});

it("uses coordinate entry when there is no selected map station", () => {
  useSoundingStore.getState().setSource("era5");
  renderWithBackend(<SourcePanel />, createTransport());
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "Station" }).disabled).toBe(true);
  expect(screen.getByRole("radio", { name: "Coordinates", checked: true })).toBeTruthy();
  expect(screen.getByRole("textbox", { name: "Longitude, degrees east" })).toBeTruthy();
});

it("presents a single file chooser until there is a profile to open", async () => {
  const user = userEvent.setup();
  useSoundingStore.getState().setSource("file");
  renderWithBackend(<SourcePanel />, createTransport());
  const browse = screen.getByRole("button", { name: "Browse files" });
  expect(browse.textContent).toContain("5 MiB");
  expect(screen.queryByRole("button", { name: "Open sounding" })).toBeNull();
  await user.upload(screen.getByLabelText("File", { selector: "input" }), new File(["fixture"], "forecast.buf"));
  expect(screen.getByRole("button", { name: "Change file" }).textContent).toContain("forecast.buf");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Open sounding" }).disabled).toBe(false);
});

it("preserves a typed station across source and workspace remounts, then follows an explicit new selection", async () => {
  useAppStore.getState().selectStation("72357");
  const transport = createTransport();
  const workspace = renderWithBackend(<SourcePanel />, transport);
  const input = screen.getByRole<HTMLInputElement>("textbox", { name: "Station" });
  expect(input.value).toBe("72357");
  await userEvent.clear(input); await userEvent.type(input, "73111");
  await userEvent.click(screen.getByRole("tab", { name: "Model" }));
  await userEvent.click(screen.getByRole("tab", { name: "Obs." }));
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Station" }).value).toBe("73111");
  workspace.view.unmount();
  const reopened = renderWithBackend(<SourcePanel />, transport);
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Station" }).value).toBe("73111");
  reopened.view.unmount();
  useAppStore.getState().selectStation("72451");
  renderWithBackend(<SourcePanel />, transport);
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Station" }).value).toBe("72451");
});

it("chooses launch hours in a compact popup and restores focus without losing source inputs", async () => {
  const user = userEvent.setup();
  useSoundingStore.getState().setObserved({ stationId: "72357", date: "2026-10-04", hour: 0, provider: "iem" });
  renderWithBackend(<SourcePanel />, createTransport());
  const trigger = screen.getByRole("combobox", { name: "Launch" });
  await user.click(trigger);
  const popup = screen.getByRole("dialog", { name: "Launch" });
  expect(within(popup).getAllByRole("option").map((option) => option.getAttribute("value"))).toEqual(RELEASE_HOURS.map(String));
  await user.keyboard("{ArrowRight}{Enter}");
  expect(useSoundingStore.getState().observed).toEqual({ stationId: "72357", date: "2026-10-04", hour: 3, provider: "iem" });
  expect(document.activeElement).toBe(trigger);
  await user.click(trigger);
  await user.click(screen.getByRole("button", { name: "Close launch picker" }));
  expect(document.activeElement).toBe(trigger);
  expect(useSoundingStore.getState().observed.hour).toBe(3);
});

it("keeps pending observed status fixed to submitted request when inputs change mid-fetch", async () => {
  const base = createTransport();
  let finish!: (value: unknown) => void;
  useSoundingStore.getState().setObserved({ stationId: "72357", date: "2026-10-04", hour: 12, provider: "iem" });
  renderWithBackend(<SourcePanel />, {
    ...base,
    call: (command, args) => command === "open_sounding" ? new Promise((resolve) => { finish = resolve; }) : base.call(command, args),
  });
  await userEvent.click(screen.getByRole("button", { name: "Open sounding" }));
  const status = await screen.findByRole("status");
  expect(status.textContent).toContain("Fetching 72357");
  await userEvent.clear(screen.getByRole("textbox", { name: "Station" }));
  expect(status.textContent).toContain("Fetching 72357");
  finish(await base.call("open_sounding", { request: { kind: "observed", stationId: "72357", time: "2026-10-04T12:00:00Z", provider: "iem" } }));
  await waitFor(() => { expect(useSoundingStore.getState().activeId).not.toBeNull(); });
});
