// @vitest-environment jsdom
import summaryExample from "@contracts/public/soundings/summary.example.json";
import modelCatalog from "@contracts/public/soundings/models.catalog.json";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { BackendClient } from "../../lib/backend/client";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useGraphicsStore } from "../../stores/graphicsStore";
import { MAX_LOG_ENTRIES, recordCompletedRequest, recordLog, startSessionLog, useLogStore } from "../../stores/logStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUiStore } from "../../stores/uiStore";
import { renderWithBackend } from "../../test/backendHarness";
import { SettingsView } from "../settings/SettingsView";
import { Toolbar } from "../toolbar/Toolbar";
import { LogsWorkspace } from "./LogsWorkspace";
import { OperationsWorkspace } from "./OperationsWorkspace";

const app = useAppStore.getState(), forecast = useForecastStore.getState(), sounding = useSoundingStore.getState(), ui = useUiStore.getState(), graphics = useGraphicsStore.getState();
beforeEach(() => {
  useAppStore.setState(app, true); useForecastStore.setState(forecast, true); useSoundingStore.setState(sounding, true); useUiStore.setState(ui, true); useGraphicsStore.setState(graphics, true);
  useLogStore.setState({ entries: [], nextId: 1 });
});
afterEach(cleanup);

it("links the Overview logo and title to the public home page in one tab stop", () => {
  const { queryClient } = renderWithBackend(<OperationsWorkspace />, createTransport());
  const home = screen.getByRole("link", { name: "SHARPpy Reimagined home" });
  expect(home.getAttribute("href")).toBe("https://sharppyre.online/");
  expect(home.getAttribute("target")).toBeNull();
  expect(home.querySelector("svg")).toBeTruthy();
  expect(within(home).getByRole("heading", { name: "SHARPpy Reimagined" })).toBeTruthy();
  queryClient.clear();
});

it("resumes the current forecast and opens each sounding source directly", async () => {
  useAppStore.getState().setActiveWorkspace("overview");
  useForecastStore.getState().setRun("2024-02-29T12:00:00Z");
  useForecastStore.getState().setHour(6);
  renderWithBackend(<OperationsWorkspace />, createTransport());
  expect(await screen.findByRole("heading", { name: "HRRR F006" })).toBeTruthy();
  expect(screen.getByRole("region", { name: "Model Viewer" }).textContent).toContain("02-29 18Z");
  const user = userEvent.setup();
  const viewer = screen.getByRole("button", { name: "Open Model Viewer" }), scroll = vi.fn();
  viewer.scrollIntoView = scroll;
  screen.getByRole("button", { name: "Shortcuts" }).focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement).toBe(viewer);
  expect(scroll).toHaveBeenCalledWith({ block: "start" });
  expect(useAppStore.getState().activeWorkspace).toBe("overview");
  for (const [name, source] of [["Observed", "observed"], ["Forecast", "model"], ["ERA5 Archive", "era5"], ["Open a File", "file"]] as const) {
    await user.click(screen.getByRole("button", { name }));
    expect(useSoundingStore.getState().source).toBe(source);
    expect(useAppStore.getState().activeWorkspace).toBe("sounding");
  }
  await user.click(viewer);
  expect(useAppStore.getState().activeWorkspace).toBe("map");
  expect(useForecastStore.getState()).toMatchObject({ runTime: "2024-02-29T12:00:00Z", forecastHour: 6 });
  const live = screen.getByRole("region", { name: "Live Tracking" });
  expect(within(live).getByText("Site Radar Products", { selector: "summary" })).toBeTruthy();
  expect(live.textContent).toContain("Correlation Coefficient");
  expect(live.textContent).toContain("Enhanced Echo Tops");
  await user.click(within(live).getByRole("button", { name: "Open Live Tracking" }));
  expect(useAppStore.getState().activeWorkspace).toBe("live");
  expect(useForecastStore.getState()).toMatchObject({ runTime: "2024-02-29T12:00:00Z", forecastHour: 6 });
});

it("names the active sounding on Overview and resumes it even when another profile is newer", async () => {
  const profile = parseSoundingSummary(summaryExample);
  sounding.add(profile);
  sounding.add({ ...profile, soundingId: "newer", title: "Other profile" });
  sounding.setActive(profile.soundingId);
  const { queryClient } = renderWithBackend(<OperationsWorkspace />, createTransport());
  const resume = screen.getByRole("button", { name: "Resume sounding" });
  expect(resume.textContent).toContain(profile.title);
  expect(screen.getByText("2 open")).toBeTruthy();
  await userEvent.click(resume);
  expect(useAppStore.getState().activeWorkspace).toBe("sounding");
  expect(useSoundingStore.getState().activeId).toBe(profile.soundingId);
  queryClient.clear();
});

it("checks model providers only after expanding Model Availability", async () => {
  const transport = createTransport();
  const call = vi.spyOn(transport, "call");
  const { queryClient } = renderWithBackend(<OperationsWorkspace />, transport);
  expect(screen.getByText("Models loading…")).toBeTruthy();
  await screen.findByRole("heading", { name: "HRRR F000" });
  expect(call.mock.calls.some(([command]) => command === "get_model_status")).toBe(false);
  expect(screen.queryByRole("region", { name: "Model backends" })).toBeNull();
  await userEvent.click(screen.getByText("Model Availability", { exact: true }));
  await screen.findByRole("region", { name: "Model backends" });
  await waitFor(() => { expect(call.mock.calls.some(([command]) => command === "get_model_status")).toBe(true); });
  const models = screen.getByRole("button", { name: "Model Availability" });
  const activity = screen.getByRole("button", { name: "Recent Activity" });
  expect(models.textContent).toContain("with soundings");
  await userEvent.click(screen.getByRole("button", { name: "Available" }));
  await userEvent.click(activity);
  expect(models.getAttribute("aria-expanded")).toBe("false");
  expect(screen.queryByRole("region", { name: "Model backends" })).toBeNull();
  await userEvent.click(models);
  expect(activity.getAttribute("aria-expanded")).toBe("false");
  expect(screen.getByRole("button", { name: "Available", pressed: true })).toBeTruthy();
  queryClient.clear();
});

it("discovers newly listed models on refresh and retains the last list if the next refresh fails", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const base = createTransport();
  let catalogs = 0;
  const checked: unknown[] = [];
  const { queryClient } = renderWithBackend(<OperationsWorkspace />, {
    ...base,
    call: async (command, args) => {
      if (command === "get_model_catalog") {
        catalogs += 1;
        if (catalogs === 3) {
          // eslint-disable-next-line @typescript-eslint/only-throw-error -- the bridge rejects with a plain BackendError
          throw { code: "CATALOG_UNAVAILABLE", message: "Unable to read models", retryable: false, context: { operation: command } };
        }
        return { ...modelCatalog, models: modelCatalog.models.slice(0, catalogs === 1 ? 1 : 2) };
      }
      if (command === "get_model_status") checked.push(args?.model);
      return base.call(command, args);
    },
  });
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Model Availability" }));
  await screen.findByText("1 of 1 checked");
  const refresh = screen.getByRole("button", { name: "Refresh statuses" });
  await user.click(refresh);
  await screen.findByText("2 of 2 checked");
  expect(checked.toSorted()).toEqual(["hrrr", "hrrr", "rap"]);
  await user.click(refresh);
  await screen.findByText("Model list refresh failed. Showing the previous list.");
  expect(screen.getByRole("heading", { name: "HRRR F000" })).toBeTruthy();
  expect(within(screen.getByRole("list", { name: "Model backend statuses" })).getByText("RAP")).toBeTruthy();
  expect(catalogs).toBe(3);
  queryClient.clear();
});

it("keeps viewer and sounding navigation available during a failed forecast, then retries", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const base = createTransport();
  let fail = true;
  const { queryClient } = renderWithBackend(<OperationsWorkspace />, {
    ...base,
    call: (command, args) => command === "get_model_catalog" && fail
      // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- backend contract is a plain object
      ? Promise.reject({ code: "CATALOG_UNAVAILABLE", message: "Forecast service unavailable", retryable: false, context: { operation: command } }) : base.call(command, args),
  });
  await screen.findByText("Forecast models unavailable", { exact: true });
  expect(within(screen.getByTestId("overview-model-error")).getByText("Forecast service unavailable")).toBeTruthy();
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Open Live Tracking" }));
  expect(useAppStore.getState().activeWorkspace).toBe("live");
  await user.click(screen.getByRole("button", { name: "Open a File" }));
  expect(useSoundingStore.getState().source).toBe("file");
  expect(useAppStore.getState().activeWorkspace).toBe("sounding");
  fail = false;
  await user.click(screen.getByRole("button", { name: "Reload models" }));
  await screen.findByRole("heading", { name: "HRRR F000" });
  await user.click(screen.getByRole("button", { name: "Open Model Viewer" }));
  expect(useAppStore.getState().activeWorkspace).toBe("map");
  queryClient.clear();
});

it("keeps session errors visible in the activity summary and links to full logs", async () => {
  recordLog("error", "Application", "A recorded session error");
  for (let i = 0; i < 6; i += 1) recordCompletedRequest("get_model_status", 30 + i, { model: "ecmwf-ifs-9km" });
  const { queryClient } = renderWithBackend(<OperationsWorkspace />, createTransport());
  const summary = screen.getByRole("button", { name: "Recent Activity" });
  expect(summary.textContent).toContain("1 error");
  expect(summary.getAttribute("aria-expanded")).toBe("false");
  const user = userEvent.setup();
  await user.click(screen.getByText("Recent Activity", { exact: true }));
  expect(summary.getAttribute("aria-expanded")).toBe("true");
  const latest = within(screen.getByRole("list", { name: "Latest Events" }));
  expect(latest.getByText("A recorded session error")).toBeTruthy();
  expect(latest.getAllByRole("listitem")).toHaveLength(6);
  expect(latest.getByText("Last error · Application")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "View Logs" }));
  expect(useAppStore.getState().activeWorkspace).toBe("status");
  expect(screen.getByText("Support SHARPpy Reimagined with a star on GitHub.")).toBeTruthy();
  expect(screen.getByRole("link", { name: "Star the Repo" })).toMatchObject({
    href: "https://github.com/ShianMike/SHARPpy-Reimagined",
    target: "_blank",
    rel: "noopener noreferrer",
  });
  queryClient.clear();
});

it("hides the whole map header outside map focus", () => {
  render(<Toolbar isMap={false}><button>Map detail views</button></Toolbar>);
  expect(screen.queryByRole("banner")).toBeNull();
  expect(screen.queryByText("SHARPpy")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
});

it("records real client outcomes once and keeps repeated health polls quiet", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const base = createTransport();
  const client = new BackendClient({ ...base, call: (command, args) => command === "get_station_catalog"
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- backend contract is a plain object
    ? Promise.reject({ code: "CATALOG_UNAVAILABLE", message: "Catalogue could not be loaded", retryable: true, context: { operation: command }, details: { privateTrace: "not rendered" } }) : base.call(command, args) });
  await client.getBackendHealth(); await client.getBackendHealth();
  await client.getModelCatalog();
  await expect(client.getStationCatalog()).rejects.toThrow("Catalogue could not be loaded");
  const entries = useLogStore.getState().entries;
  expect(entries.filter((entry) => entry.source === "Backend")).toHaveLength(1);
  expect(entries.filter((entry) => entry.source === "get_model_catalog")).toHaveLength(1);
  const modelLog = entries.find((entry) => entry.source === "get_model_catalog");
  expect(modelLog?.request?.durationMs).toBeGreaterThanOrEqual(0);
  expect(modelLog?.message).toBe(`Request completed in ${String(modelLog?.request?.durationMs)} ms`);
  expect(entries[0]).toMatchObject({ source: "get_station_catalog", level: "error", detail: "CATALOG_UNAVAILABLE" });
  expect(JSON.stringify(entries)).not.toContain("privateTrace");
});

it("filters errors and sources, expands details, and clears the session view", async () => {
  recordLog("info", "get_weather_field", "Request completed", "product: refc");
  recordLog("error", "open_sounding", "No profile available", "SOUNDING_UNAVAILABLE");
  renderWithBackend(<LogsWorkspace />, createTransport());
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Errors" }));
  expect(screen.getByRole("table").textContent).not.toContain("Request completed");
  await user.click(screen.getByText("No profile available", { selector: "summary span" }));
  expect(screen.getByText("SOUNDING_UNAVAILABLE").closest("details")?.open).toBe(true);
  await user.type(screen.getByRole("searchbox", { name: "Search logs" }), "missing");
  expect(screen.getByRole("heading", { name: "No Matching Events" })).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Reset Filters" }));
  await user.type(screen.getByRole("searchbox", { name: "Search logs" }), "REFC");
  expect(within(screen.getByRole("table")).getAllByRole("row")).toHaveLength(2);
  await user.clear(screen.getByRole("searchbox", { name: "Search logs" }));
  await user.click(screen.getByRole("button", { name: "Clear session log" }));
  expect(screen.getByRole("heading", { name: "No Events Yet" })).toBeTruthy();
  act(() => { recordLog("warning", "Backend", "Connection interrupted"); });
  expect(screen.getByRole("table").textContent).toContain("Connection interrupted");
});

it("exports the filtered events and reports export failures", async () => {
  recordLog("error", "Application", "Test error");
  recordLog("info", "Application", "Test information");
  let exported: Blob | undefined;
  vi.stubGlobal("URL", class extends URL {
    static override createObjectURL(blob: Blob): string { exported = blob; return "blob:log-export"; }
    static override revokeObjectURL(): void { /* released after the download starts */ }
  });
  const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => undefined);
  try {
    renderWithBackend(<LogsWorkspace />, createTransport());
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Errors" }));
    await user.click(screen.getByRole("button", { name: "Export View" }));
    expect(click).toHaveBeenCalledOnce();
    const text = await new Promise<string>((resolve) => { const reader = new FileReader(); reader.onload = () => { resolve(typeof reader.result === "string" ? reader.result : ""); }; reader.readAsText(exported as Blob); });
    expect(text).toContain("[ERROR] Application: Test error");
    expect(text).not.toContain("Test information");
    vi.spyOn(URL, "createObjectURL").mockImplementation(() => { throw new Error("No storage"); });
    await user.click(screen.getByRole("button", { name: "Export View" }));
    expect(screen.getByRole("alert").textContent).toContain("could not be exported");
  } finally { vi.unstubAllGlobals(); }
});

it("keeps a bounded log and captures application errors with removable listeners", () => {
  const stop = startSessionLog();
  window.dispatchEvent(new ErrorEvent("error", { message: "Render failed", filename: "app.js", lineno: 12 }));
  expect(useLogStore.getState().entries[0]).toMatchObject({ level: "error", message: "Render failed", detail: "app.js:12" });
  stop();
  window.dispatchEvent(new ErrorEvent("error", { message: "After cleanup" }));
  expect(useLogStore.getState().entries[0]?.message).toBe("Render failed");
  for (let i = 0; i < MAX_LOG_ENTRIES; i += 1) recordLog("info", "Workspace", String(i));
  expect(useLogStore.getState().entries).toHaveLength(MAX_LOG_ENTRIES);
  expect(useLogStore.getState().entries.at(-1)?.message).toBe("0");
  recordLog("error", "Application", "x".repeat(8000));
  expect(useLogStore.getState().entries[0]?.message).toHaveLength(4000);
});

it("keeps appearance, playback and graphics settings functional across sections", async () => {
  render(<SettingsView />);
  const user = userEvent.setup();
  await user.click(screen.getByRole("radio", { name: /^Dark/u }));
  expect(useUiStore.getState().theme).toBe("dark");
  await user.click(screen.getByRole("button", { name: "Playback" }));
  await user.click(screen.getByRole("radio", { name: "2×" }));
  const wasLooping = useUiStore.getState().loop;
  await user.click(screen.getByRole("switch", { name: "Loop forecast animation" }));
  expect(useUiStore.getState()).toMatchObject({ speed: 2, loop: !wasLooping });
  await user.click(screen.getByRole("button", { name: "Map Rendering" }));
  await user.click(screen.getByRole("button", { name: "Low" }));
  expect(useGraphicsStore.getState().override).toBe("low");
  await user.click(screen.getByRole("button", { name: "Device Info" }));
  expect(screen.getByTestId("capability-table")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  expect(screen.getByRole<HTMLInputElement>("radio", { name: /^Dark/u }).checked).toBe(true);
  await waitFor(() => { expect(JSON.parse(localStorage.getItem("sharppy-workspace-ui") ?? "{}")).toMatchObject({ state: { theme: "dark", speed: 2 } }); });
  fireEvent.click(screen.getByRole("radio", { name: /System/u }));
});
