// @vitest-environment jsdom
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { formatDiagnosticSummary } from "../../lib/diagnostics";
import { recordCompletedRequest, recordLog, useLogStore } from "../../stores/logStore";
import { LogsWorkspace } from "./LogsWorkspace";

vi.mock("../toolbar/HealthIndicator", () => ({ HealthIndicator: () => null }));

beforeEach(() => { useLogStore.setState({ entries: [], nextId: 1 }); });
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

it("copies the chosen failure in one click, without expanding it or copying raw text", async () => {
  const user = userEvent.setup();
  const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  recordLog("error", "get_weather_field", "Failed field password=secret", "C:/Users/private?token=secret", { operation: "get_weather_field", provider: "python-bridge", code: "FIELD_FETCH_FAILED" });
  const field = useLogStore.getState().entries[0];
  recordLog("error", "updater", "Update installation failed", "https://user:secret@example.test");
  recordLog("info", "Workspace", "Session started");
  render(<LogsWorkspace />);
  const row = screen.getByText("Failed field password=secret", { selector: "summary span" }).closest("tr");
  expect(row).not.toBeNull();
  expect(screen.getAllByRole("button", { name: "Copy diagnostic summary" })).toHaveLength(2);
  await user.click(within(row as HTMLTableRowElement).getByRole("button", { name: "Copy diagnostic summary" }));
  expect(writeText).toHaveBeenCalledExactlyOnceWith(formatDiagnosticSummary(field?.time ?? "", field?.diagnostic));
  expect(row?.querySelector("details")?.open).toBe(false);
  expect(screen.getByText("Diagnostic summary copied.").getAttribute("role")).toBe("status");
  await user.click(screen.getByRole("button", { name: "Clear session log" }));
  expect(screen.queryByRole("button", { name: "Copy diagnostic summary" })).toBeNull();
});

it("keeps diagnostic actions attached to their entries when searching and filtering", async () => {
  const user = userEvent.setup();
  const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  recordLog("warning", "updater", "Could not release the previous update", "token=secret");
  recordLog("error", "Application", "Render failed", "C:/Users/private");
  render(<LogsWorkspace />);
  await user.type(screen.getByRole("searchbox", { name: "Search logs" }), "updater");
  await user.click(screen.getByRole("button", { name: "Copy diagnostic summary" }));
  expect(writeText.mock.calls[0]?.[0]).toContain("Failed operation: Application update\nProvider: Updater");
  expect(writeText.mock.calls[0]?.[0]).not.toContain("secret");
  await user.click(screen.getByRole("button", { name: "Errors" }));
  expect(screen.queryByRole("button", { name: "Copy diagnostic summary" })).toBeNull();
  await user.clear(screen.getByRole("searchbox", { name: "Search logs" }));
  await user.click(screen.getByRole("button", { name: "Copy diagnostic summary" }));
  expect(writeText.mock.calls[1]?.[0]).toContain("Error code: APPLICATION_ERROR");
});

it("waits for the clipboard result, reports denial without leaking it, and allows a retry", async () => {
  const user = userEvent.setup();
  let rejectCopy: ((error: Error) => void) | undefined;
  const writeText = vi.spyOn(navigator.clipboard, "writeText").mockImplementationOnce(() => new Promise<void>((_resolve, reject) => { rejectCopy = reject; })).mockResolvedValue();
  recordLog("error", "Application", "Render failed");
  render(<LogsWorkspace />);
  const copy = screen.getByRole<HTMLButtonElement>("button", { name: "Copy diagnostic summary" });
  await user.click(copy);
  expect(copy.disabled).toBe(true);
  expect(screen.queryByText("Diagnostic summary copied.")).toBeNull();
  await act(async () => { rejectCopy?.(new Error("credential=private clipboard error")); await Promise.resolve(); });
  expect(screen.getByRole("alert").textContent).toContain("Diagnostic copy unavailable");
  expect(screen.getByRole("button", { name: "Copy Again" })).toBeTruthy();
  expect(document.body.textContent).not.toContain("private clipboard error");
  expect(copy.disabled).toBe(false);
  await user.click(copy);
  await waitFor(() => { expect(screen.getByText("Diagnostic summary copied.")).toBeTruthy(); });
  expect(writeText).toHaveBeenCalledTimes(2);
});

it("handles a missing Clipboard API without claiming success", async () => {
  const user = userEvent.setup();
  vi.stubGlobal("navigator", { clipboard: undefined });
  recordLog("error", "Window", "Could not change fullscreen");
  render(<LogsWorkspace />);
  await user.click(screen.getByRole("button", { name: "Copy diagnostic summary" }));
  expect(screen.getByRole("alert").textContent).toContain("Clipboard access was refused");
  expect(screen.queryByText("Diagnostic summary copied.")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Clear session log" }));
  expect(screen.queryByRole("alert")).toBeNull();
});

it("finds a displayed source, raw operation or UTC time and keeps exact request durations", async () => {
  const user = userEvent.setup();
  recordCompletedRequest("get_radar_site_frame", 9410, { product: "refc", validTime: "2026-12-29T06:41:23Z", token: "private" });
  recordCompletedRequest("get_station_availability", 0);
  recordLog("warning", "Application", "No duration for warnings");
  const radar = useLogStore.getState().entries.find((entry) => entry.source === "get_radar_site_frame");
  expect(JSON.stringify(radar)).not.toContain("private");
  expect(radar?.message).toBe("Request completed in 9410 ms");
  render(<LogsWorkspace />);
  expect(screen.getByText("0 ms")).toBeTruthy();
  const search = screen.getByRole("searchbox", { name: "Search logs" });
  for (const term of ["Radar site frame", "get_radar_site", "9410 ms", "9,410 ms", "valid 12-29 06:41"]) {
    await user.clear(search);
    await user.type(search, term);
    expect(screen.getAllByRole("row")).toHaveLength(2);
    expect(screen.getByText("9,410 ms")).toBeTruthy();
  }
  const event = screen.getByText("refc · Valid 12-29 06:41Z");
  await user.click(event);
  expect(event.closest("details")?.open).toBe(true);
  expect(screen.getByText("product: refc · validTime: 2026-12-29T06:41:23Z")).toBeTruthy();
  expect(screen.getByText("Request completed in 9410 ms")).toBeTruthy();
  await user.clear(search);
  await user.type(search, radar?.time.slice(11, 19) ?? "");
  expect(screen.getByText("9,410 ms")).toBeTruthy();
});

it("shows forecast context in plain language and preserves the original details", async () => {
  const user = userEvent.setup();
  recordCompletedRequest("get_weather_field", 385, { product: "wind-speed", model: "hrrr", runTime: "2026-12-29T06:00:00Z", forecastHour: 3 });
  render(<LogsWorkspace />);
  await user.click(screen.getByText("wind speed · HRRR · Run 12-29 06Z · F003"));
  const raw = screen.getByText("product: wind-speed · model: hrrr · runTime: 2026-12-29T06:00:00Z · forecastHour: 3");
  expect(raw.closest("details")?.open).toBe(true);
  expect(screen.getByText("385 ms")).toBeTruthy();
});
