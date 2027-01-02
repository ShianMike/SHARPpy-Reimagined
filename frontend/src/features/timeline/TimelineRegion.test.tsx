// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import modelCatalog from "@contracts/public/soundings/models.catalog.json";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { mapKeys } from "../../lib/backend/queryOptions";
import { useForecastStore } from "../../stores/forecastStore";
import { useMapStore } from "../../stores/mapStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUiStore } from "../../stores/uiStore";
import { renderWithBackend } from "../../test/backendHarness";
import { ForecastControls } from "../toolbar/ForecastControls";
import { ModelForm } from "../sounding/ModelForm";
import { TimelineRegion } from "./TimelineRegion";

// jsdom has no Vite server to fetch the export preview's field from.
vi.mock("@contracts/public/map/field.shrf?url&no-inline", () => import("@contracts/public/map/field.shrf?url&inline"));
beforeEach(() => {
  useForecastStore.setState(useForecastStore.getInitialState(), true);
  useMapStore.setState(useMapStore.getInitialState(), true);
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  HTMLElement.prototype.scrollIntoView = vi.fn();
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute("open", ""); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute("open"); };
});
afterEach(cleanup);

it("supports keyboard navigation across the sounding models", async () => {
  renderWithBackend(<ModelForm />, createTransport());
  const model = await screen.findByRole("combobox", { name: "Model" });
  const ensembles = ["AIGEFS", "ARPEGE/PEARP", "GEFS", "HGEFS", "ICON-D2-EPS", "ICON-EPS", "ICON-EU-EPS",
    "MOGREPS-G", "MOGREPS-UK", "NAEFS", "REFSm1", "REFSm2", "REFSm3", "REFSm4", "REFSm5", "REPS"];
  const names = ["HRRR", "RAP", "NAM", "NAM 3km CONUS", "RDPS", "RRFS", "GFS", "GDPS", "ECMWF 0.25°", "ECMWF 0.1°", "ICON", ...ensembles].toSorted();
  await userEvent.click(model);
  expect(screen.getAllByRole("option").map((option) => option.getAttribute("aria-label")).toSorted()).toEqual(names);
  const soundingModels = screen.getByRole("listbox", { name: "Model" });
  expect(within(soundingModels).getByRole("group", { name: "CONUS" }).querySelectorAll('[role="option"]')).toHaveLength(4);
  expect(within(within(soundingModels).getByRole("group", { name: "Global" })).getAllByRole("option").map((option) => option.getAttribute("aria-label"))).toEqual(["GFS", "ECMWF 0.1°", "ICON", "ECMWF 0.25°", "GDPS"]);
  expect(within(within(soundingModels).getByRole("group", { name: "Regional" })).getAllByRole("option").map((option) => option.getAttribute("aria-label"))).toEqual(["RAP", "RDPS"]);
  const ensembleGroup = within(soundingModels).getByRole("group", { name: "Ensemble" });
  expect(within(ensembleGroup).getAllByRole("option").map((option) => option.getAttribute("aria-label"))).toEqual(ensembles);
  await userEvent.keyboard("{ArrowDown}{End}");
  expect(document.activeElement).toBe(screen.getByRole("option", { name: "REPS" }));
  await userEvent.keyboard("{ArrowUp}");
  expect(document.activeElement).toBe(screen.getByRole("option", { name: "REFSm5" }));
  await userEvent.keyboard("ge");
  expect(document.activeElement).toBe(screen.getByRole("option", { name: "GEFS" }));
  expect((model as HTMLButtonElement).value).toBe("hrrr");
  await userEvent.keyboard("{Escape}");
});

it("lists the supported map models in the forecast picker", async () => {
  renderWithBackend(<ForecastControls />, createTransport());
  const picker = screen.getByRole<HTMLButtonElement>("button", { name: "Choose model" });
  await waitFor(() => { expect(picker.disabled).toBe(false); });
  fireEvent.click(picker);
  const dialog = screen.getByRole("dialog", { name: "Forecast Model" });
  expect(document.activeElement).toBe(screen.getByRole("searchbox", { name: "Search models" }));
  expect(within(dialog).getByRole<HTMLInputElement>("radio", { name: "CONUS" }).checked).toBe(true);
  const conusGroup = within(dialog).getByRole("group", { name: "CONUS" });
  expect(within(conusGroup).getAllByRole("button").map((button) => button.getAttribute("aria-label")).toSorted())
    .toEqual(["Choose HRRR", "Choose NAM", "Choose NAM 3km CONUS", "Choose RRFS"]);
  expect(within(dialog).queryByRole("button", { name: "Choose ECMWF 0.25°" })).toBeNull();
  fireEvent.click(within(dialog).getByRole("radio", { name: "Global" }));
  expect(within(within(dialog).getByRole("group", { name: "Global" })).getAllByRole("button").map((button) => button.getAttribute("aria-label"))).toEqual(["Choose GFS", "Choose ECMWF 0.1°", "Choose ICON", "Choose ECMWF 0.25°", "Choose GDPS", "Choose AIGFS"]);
  fireEvent.click(within(dialog).getByRole("radio", { name: "Regional" }));
  expect(within(within(dialog).getByRole("group", { name: "Regional" })).getAllByRole("button").map((button) => button.getAttribute("aria-label"))).toEqual(["Choose RAP", "Choose RDPS", "Choose HRDPS"]);
});

it("keeps GEFS selected on the timeline and opens the explicit control by default", async () => {
  useForecastStore.getState().setModel("gefs");
  useSoundingStore.getState().setModel({ modelKey: "gefs", latitude: "35", longitude: "-97" });
  const transport = createTransport();
  const calls = vi.spyOn(transport, "call");
  renderWithBackend(<><ForecastControls /><TimelineRegion /><ModelForm /></>, transport);
  expect((await screen.findByRole<HTMLButtonElement>("combobox", { name: "Model" })).value).toBe("gefs");
  expect(screen.getByRole("combobox", { name: "Ensemble member" }).textContent).toContain("Control");
  await waitFor(() => { expect(screen.getByRole("button", { name: "Choose model" }).textContent).toContain("GEFS"); });
  expect(screen.getByRole("slider", { name: "Forecast hour" }).getAttribute("max")).toBe("104");
  fireEvent.click(screen.getByRole("button", { name: "Open sounding" }));
  await waitFor(() => {
    const request = calls.mock.calls.find(([command]) => command === "open_sounding")?.[1];
    expect(request).toMatchObject({ request: { kind: "model", model: "gefs-member-00" } });
  });
});

it("falls back to HRRR for a model outside the picker", async () => {
  const modelKey = "cfs";
  useForecastStore.getState().setModel(modelKey);
  useSoundingStore.getState().setModel({ modelKey, latitude: "35", longitude: "-97" });
  const transport = createTransport();
  const calls = vi.spyOn(transport, "call");
  renderWithBackend(<><ForecastControls /><ModelForm /></>, transport);
  const model = await screen.findByRole<HTMLButtonElement>("combobox", { name: "Model" });
  expect(model.value).toBe("hrrr");
  expect(screen.getByRole("button", { name: "Choose model" }).textContent).toContain("HRRR");
  fireEvent.click(screen.getByRole("button", { name: "Open sounding" }));
  await waitFor(() => {
    const request = calls.mock.calls.find(([command]) => command === "open_sounding")?.[1];
    expect(request).toMatchObject({ request: { kind: "model", model: "hrrr" } });
  });
});

it("keeps AIGFS in maps and safely falls back to HRRR in the sounding form", async () => {
  useForecastStore.getState().setModel("aigfs");
  useSoundingStore.getState().setModel({ modelKey: "aigfs", latitude: "35", longitude: "-97" });
  renderWithBackend(<><ForecastControls /><TimelineRegion /><ModelForm /></>, createTransport());
  const model = await screen.findByRole<HTMLButtonElement>("combobox", { name: "Model" });
  expect(model.value).toBe("hrrr");
  await userEvent.click(model);
  expect(screen.queryByRole("option", { name: "AIGFS" })).toBeNull();
  expect(screen.getByRole("option", { name: "GDPS" })).toBeTruthy();
  await userEvent.keyboard("{Escape}");
  await waitFor(() => { expect(screen.getByRole("button", { name: "Choose model" }).textContent).toContain("AIGFS"); });
  expect(screen.getByRole("slider", { name: "Forecast hour" }).getAttribute("max")).toBe("64");
});

it.each(["openmeteo-ecmwf-ifs025", "ecmwf-ifs-9km"])("shares %s run limits between the timeline and sounding form and requests the selected model", async (modelKey) => {
  const model = modelCatalog.models.find((item) => item.key === modelKey);
  const fullRun = model?.recentRuns.find((run) => new Date(run).getUTCHours() === 0);
  const shortRun = model?.recentRuns.find((run) => new Date(run).getUTCHours() === 6);
  expect(fullRun).toBeDefined();
  expect(shortRun).toBeDefined();
  useForecastStore.getState().setModel(modelKey);
  useForecastStore.getState().setRun(fullRun ?? "");
  useForecastStore.getState().setHour(360);
  useSoundingStore.getState().setModel({ modelKey, runTime: shortRun ?? null, forecastHour: 360, latitude: "35", longitude: "-97" });
  const base = createTransport();
  let request: unknown;
  renderWithBackend(<><ForecastControls /><TimelineRegion /><ModelForm /></>, {
    ...base,
    call: (command, args) => {
      if (command === "open_sounding") request = args;
      return base.call(command, args);
    },
  });
  const slider = await screen.findByRole("slider", { name: "Forecast hour" });
  await waitFor(() => { expect(slider.getAttribute("aria-valuetext")).toContain("F360"); });
  const hours = screen.getByRole("combobox", { name: "Forecast" });
  await userEvent.click(hours);
  expect(screen.getAllByRole("option").at(-1)?.getAttribute("value")).toBe("144");
  await userEvent.keyboard("{Escape}");
  act(() => { useForecastStore.getState().setRun(shortRun ?? ""); });
  await waitFor(() => { expect(slider.getAttribute("aria-valuetext")).toContain("F144"); });
  expect((slider as HTMLInputElement).value).toBe(slider.getAttribute("max"));
  await userEvent.click(hours);
  await userEvent.click(screen.getByRole("option", { name: "F144" }));
  await userEvent.click(screen.getByRole("button", { name: "Open sounding" }));
  await waitFor(() => { expect(request).toMatchObject({ request: { model: modelKey, runTime: shortRun, forecastHour: 144 } }); });
});

it("links forecast setup and timeline to the same run limits and valid time", async () => {
  renderWithBackend(<><ForecastControls /><TimelineRegion /></>, createTransport());
  expect(screen.getByText("Loading forecast…").getAttribute("role")).toBe("status");
  expect(screen.queryByLabelText("Valid time")).toBeNull();
  const slider = await screen.findByRole("slider", { name: "Forecast hour" });
  await waitFor(() => { expect(slider.getAttribute("max")).toBe("18"); });
  expect(screen.queryByText("Loading forecast…")).toBeNull();
  const controls = screen.getByRole("group", { name: "Forecast" });
  const timeline = screen.getByRole("region", { name: "Forecast timeline" });
  expect(within(timeline).queryByText("HRRR", { exact: true })).toBeNull();
  expect(within(timeline).getByText("F000", { exact: true })).not.toBeNull();
  expect(controls.querySelector("[title]")).toBeNull();
  expect(timeline.querySelector("[title]")).toBeNull();
  for (const button of within(controls).getAllByRole("button")) {
    expect(button.querySelector(':scope > [data-side="bottom"]')).not.toBeNull();
  }
  for (const button of within(timeline).getAllByRole("button")) {
    expect(button.querySelector(':scope > [data-side="top"]')).not.toBeNull();
  }
  expect(screen.getByRole("button", { name: "Choose run" }).querySelector('[data-side="bottom"]')?.textContent).toContain("2026-10-04");
  await userEvent.click(screen.getByRole("button", { name: "Next frame" }));
  expect(screen.getByRole("button", { name: "Choose forecast hour" }).textContent).toContain("F001");
  expect((slider as HTMLInputElement).value).toBe("1");
  expect(screen.getByLabelText("Valid time").textContent).toContain("Sun 10-04 17Z UTC");
  expect(slider.getAttribute("aria-valuetext")).toBe("F001 · valid Sun 10-04 17Z UTC");
  await userEvent.click(screen.getByRole("button", { name: "Choose run" }));
  const dialog = screen.getByRole("dialog", { name: "Model Run" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Run 10-04 12Z" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Choose run" }));
  await userEvent.click(screen.getByRole("button", { name: "Choose forecast hour" }));
  await userEvent.click(within(screen.getByRole("dialog", { name: "Forecast Hour" })).getByRole("button", { name: "Select forecast hour 40" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(slider.getAttribute("max")).toBe("48");
  act(() => { useForecastStore.getState().setRun("2026-10-04T16:00:00Z"); });
  await waitFor(() => { expect(slider.getAttribute("aria-valuetext")).toContain("F018"); });
  expect(screen.getByLabelText("Valid time").textContent).toContain("Mon 10-05 10Z UTC");
  expect(slider.getAttribute("aria-valuetext")).toBe("F018 · valid Mon 10-05 10Z UTC");
  expect(slider.getAttribute("max")).toBe("18");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Next frame" }).disabled).toBe(true);
});

it("searches models, returns to the map, and scrubs sparse hours while pausing playback", async () => {
  renderWithBackend(<><ForecastControls /><TimelineRegion /></>, createTransport());
  await waitFor(() => { expect(screen.getByRole<HTMLButtonElement>("button", { name: "Choose model" }).disabled).toBe(false); });
  await userEvent.click(screen.getByRole("button", { name: "Choose model" }));
  await userEvent.type(screen.getByRole("searchbox", { name: "Search models" }), "Regional");
  expect(screen.getByRole("button", { name: "Choose RDPS" })).toBeTruthy();
  expect(screen.queryByRole("group", { name: "Global" })).toBeNull();
  await userEvent.clear(screen.getByRole("searchbox", { name: "Search models" }));
  await userEvent.type(screen.getByRole("searchbox", { name: "Search models" }), "GFS");
  expect(screen.queryByRole("button", { name: "Choose HRRR" })).toBeNull();
  expect(screen.queryByRole("group", { name: "CONUS" })).toBeNull();
  expect(screen.queryByRole("group", { name: "Regional" })).toBeNull();
  expect(within(screen.getByRole("group", { name: "Global" })).getAllByRole("button")).toHaveLength(2);
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Choose GFS" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Choose model" }));
  const slider = screen.getByRole("slider", { name: "Forecast hour" });
  const hours = modelCatalog.models.find((model) => model.key === "gfs")?.forecastHours ?? [];
  const gap = hours.findIndex((hour, index) => index > 0 && hour - (hours[index - 1] ?? 0) > 1);
  expect(gap).toBeGreaterThan(0);
  fireEvent.change(slider, { target: { value: String(gap - 1) } });
  await userEvent.click(screen.getByRole("button", { name: "Next frame" }));
  expect(useForecastStore.getState().forecastHour).toBe(hours[gap]);
  act(() => { useForecastStore.getState().setPlaying(true); });
  fireEvent.change(slider, { target: { value: "0" } });
  expect(useForecastStore.getState().playing).toBe(false);
  fireEvent.change(slider, { target: { value: slider.getAttribute("max") } });
  expect(useForecastStore.getState().forecastHour).toBe(hours.at(-1));
  expect(slider.getAttribute("aria-valuetext")).toContain("F384");
});

it("changes shared playback speed and loop settings", async () => {
  useUiStore.setState({ speed: 1, loop: true, smoothPlayback: false });
  renderWithBackend(<TimelineRegion />, createTransport());
  const options = within(screen.getByRole("group", { name: "Playback options" }));
  await userEvent.click(options.getByRole("button", { name: "Playback speed 1 times" }));
  expect(useUiStore.getState().speed).toBe(1.5);
  for (const [before, after] of [[1.5, 2], [2, 3], [3, 4], [4, 5], [5, 6], [6, 0.5]]) {
    await userEvent.click(options.getByRole("button", { name: `Playback speed ${String(before)} times` }));
    expect(useUiStore.getState().speed).toBe(after);
  }
  const loop = options.getByRole("button", { name: "Loop Forecast Animation" });
  const mode = options.getByRole("button", { name: "Smooth Playback" });
  expect(mode.querySelectorAll(":scope > span:not([aria-hidden])")).toHaveLength(0);
  await userEvent.click(loop);
  expect(useUiStore.getState().loop).toBe(false);
  await userEvent.click(mode);
  expect(document.activeElement).toBe(mode);
  expect(useUiStore.getState().smoothPlayback).toBe(true);
  expect(mode.getAttribute("aria-pressed")).toBe("true");
});

it("changes compact playback settings by keyboard and returns focus to the speed readout", async ({ onTestFinished }) => {
  const saved = useUiStore.getState();
  vi.stubGlobal("CSS", { escape: String }); // jsdom lacks CSS.escape for user-event's radio name lookup.
  onTestFinished(() => { vi.unstubAllGlobals(); useUiStore.setState(saved, true); });
  useUiStore.setState({ speed: 1, loop: true, smoothPlayback: false });
  renderWithBackend(<TimelineRegion />, createTransport());
  await userEvent.click(screen.getByRole("button", { name: "Playback settings, 1×" }));
  const panel = within(screen.getByRole("dialog", { name: "Playback settings" }));
  expect(document.activeElement).toBe(panel.getByRole("radio", { checked: true }));
  await userEvent.keyboard("{ArrowRight}{Tab}");
  expect(document.activeElement).toBe(panel.getByRole("switch", { name: "Loop animation" }));
  await userEvent.keyboard(" {Tab} ");
  expect(useUiStore.getState()).toMatchObject({ speed: 1.5, loop: false, smoothPlayback: true });
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog", { name: "Playback settings" })).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Playback settings, 1.5×" }));
});

it("only marks the displayed frame as loading", async () => {
  const key = mapKeys.field;
  const run = "2026-10-04T12:00:00Z";
  useForecastStore.setState({ modelKey: "hrrr", runTime: run, forecastHour: 0 });
  const { view, queryClient } = renderWithBackend(<TimelineRegion />, createTransport());
  try {
    await waitFor(() => { expect(screen.getByRole("slider", { name: "Forecast hour" }).getAttribute("aria-valuetext")).toContain("F000"); });
    const valid = screen.getByLabelText("Valid time");
    const pending = (queryKey: readonly unknown[]) => queryClient.query({ queryKey, queryFn: () => new Promise(() => undefined) }).catch(() => undefined);
    void pending(key("refc", run, 1, "hrrr"));
    void pending(key("refc", run, 0, "rrfs-a"));
    await act(async () => { await new Promise((resolve) => { setTimeout(resolve, 0); }); });
    expect(valid.getAttribute("aria-busy")).toBe("false");
    void pending(key("refc", run, 0, "hrrr"));
    await waitFor(() => { expect(valid.getAttribute("aria-busy")).toBe("true"); });
  } finally { view.unmount(); queryClient.clear(); }
});

it("toggles the export dialog from its toolbar button and closes it if the model changes", async () => {
  useForecastStore.setState({ modelKey: "hrrr", runTime: null, forecastHour: 0 });
  useMapStore.getState().setLayerVisible("model-field", true);
  const { view, queryClient } = renderWithBackend(<TimelineRegion />, createTransport());
  try {
    const button = await screen.findByRole<HTMLButtonElement>("button", { name: "Export Forecast" });
    await waitFor(() => { expect(button.disabled).toBe(false); });
    await userEvent.click(button);
    await act(async () => { await vi.dynamicImportSettled(); });
    expect(await screen.findByRole("dialog", { name: "Export Forecast" })).toBeTruthy();
    await userEvent.click(button);
    expect(screen.queryByRole("dialog", { name: "Export Forecast" })).toBeNull();
    await userEvent.click(button);
    expect(await screen.findByRole("dialog", { name: "Export Forecast" })).toBeTruthy();
    act(() => { useForecastStore.getState().setModel("gfs"); });
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Export Forecast" })).toBeNull(); });
  } finally { view.unmount(); queryClient.clear(); }
});
