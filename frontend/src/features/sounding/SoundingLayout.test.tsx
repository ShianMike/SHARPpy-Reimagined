// @vitest-environment jsdom
import summaryExample from "@contracts/public/soundings/summary.example.json";
import viewExample from "@contracts/public/soundings/view.example.json";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { useSoundingStore } from "../../stores/soundingStore";
import { applyPreferences, createPreferencesRepository, startPreferenceSync } from "../../stores/preferences";
import { renderWithBackend } from "../../test/backendHarness";
import type { ViewRequest } from "../../types/soundingView";
import { Surface } from "../../ui/Surface";
import { SoundingWorkspace } from "./SoundingWorkspace";

const renderedSounding = { ...viewExample, width: 3260, height: 2198,
  image: btoa(String.fromCharCode(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13)) };
beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: () => "blob:fixture" });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: () => undefined });
});
afterEach(() => { cleanup(); useSoundingStore.setState(useSoundingStore.getInitialState(), true); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it("switches sidebar views by keyboard and restores focus when reopening the quick start or choosing a source", async () => {
  const user = userEvent.setup();
  useSoundingStore.getState().setSource("file");
  renderWithBackend(<SoundingWorkspace />, createTransport());
  const views = within(screen.getByRole("tablist", { name: "Sidebar view" }));
  const sources = views.getByRole("tab", { name: "Sources", selected: true });
  const controls = views.getByRole("tab", { name: "Controls", selected: false });
  await user.tab();
  expect(document.activeElement).toBe(sources);
  await user.keyboard("{ArrowRight}");
  expect(document.activeElement).toBe(controls);
  expect(views.getByRole("tab", { name: "Controls", selected: true })).toBe(controls);
  expect(views.getByRole("tab", { name: "Sources", selected: false })).toBe(sources);
  await user.keyboard("{ArrowLeft}");
  expect(document.activeElement).toBe(sources);
  expect(views.getByRole("tab", { name: "Sources", selected: true })).toBe(sources);
  await user.keyboard("{End}");
  await user.click(screen.getByRole("button", { name: "Hide controls" }));
  expect(screen.queryByRole("tablist", { name: "Sidebar view" })).toBeNull();
  const show = screen.getByRole("button", { name: "Show Controls" });
  await waitFor(() => { expect(document.activeElement).toBe(show); });
  await user.click(show);
  const panel = screen.getByRole("tabpanel", { name: "Controls" });
  await waitFor(() => { expect(document.activeElement).toBe(panel); });
  const guide = screen.getByRole("region", { name: "Sounding quick start" });
  expect(within(guide).getByRole("heading", { name: "Start with a Sounding" })).toBeTruthy();
  expect(within(guide).getAllByRole("listitem")).toHaveLength(3);
  expect(guide.textContent).toContain("Undo history");
  expect(guide.textContent).toContain("all four height charts");
  await user.click(within(guide).getByRole("button", { name: "Choose a Source" }));
  const source = screen.getByRole("tab", { name: "File", selected: true });
  await waitFor(() => { expect(document.activeElement).toBe(source); });
  expect(screen.getByRole("button", { name: "Browse files" })).toBeTruthy();
  expect(screen.queryByRole("region", { name: "Sounding quick start" })).toBeNull();
});

it("swaps sources and controls without losing a file or draft, with no Info panel", async () => {
  useSoundingStore.getState().add(parseSoundingSummary(summaryExample));
  const base = createTransport();
  const render = vi.fn(() => Promise.resolve(renderedSounding));
  renderWithBackend(<Surface><SoundingWorkspace /></Surface>, { ...base,
    call: (command, args) => command === "render_sounding_view" ? render() : base.call(command, args) });
  await screen.findByTestId("sounding-image");
  await userEvent.click(screen.getByRole("tab", { name: "File" }));
  await userEvent.upload(screen.getByLabelText("File", { selector: "input" }), new File(["profile"], "retained.npz"));
  expect(screen.queryByLabelText("Sounding details")).toBeNull();
  const image = screen.getByTestId("sounding-image");
  await userEvent.click(screen.getByRole("tab", { name: "Controls" }));
  expect(screen.queryByRole("tablist", { name: "Source" })).toBeNull();
  const sidebar = document.getElementById("sounding-sources");
  expect(sidebar?.dataset.surface).toBe("flat");
  expect(sidebar?.querySelector('[data-material="glass"]')).toBeNull();
  expect(sidebar?.contains(screen.getByRole("toolbar", { name: "Sounding image controls" }))).toBe(true);
  expect(screen.queryByRole("combobox", { name: "Undo history" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Undo edit" })).toBeNull();
  const charts = screen.getByRole("region", { name: "Chart Panels" }).querySelector("details");
  const hodograph = screen.getByRole<HTMLDetailsElement>("group", { name: "Hodograph" });
  expect(charts?.open).toBe(true);
  expect(hodograph.open).toBe(true);
  expect(screen.getByRole("group", { name: "View controls" }).hasAttribute("open")).toBe(true);
  expect(screen.getByTestId("sounding-viewer").getAttribute("aria-description")).toContain("39 levels");
  expect(screen.getByTestId("sounding-viewer").dataset.surface).toBe("flat");
  expect(screen.getByTestId("sounding-viewer").querySelector("header, [role=toolbar]")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Edit profile" }));
  await userEvent.click(screen.getByRole("combobox", { name: "Profile level" }));
  await userEvent.keyboard("{Home}{Enter}");
  const input = screen.getByRole<HTMLInputElement>("spinbutton", { name: "Temperature °C" });
  const editor = screen.getByRole("region", { name: "Level editor" });
  expect(charts?.open).toBe(false);
  expect(hodograph.open).toBe(false);
  await userEvent.click(within(hodograph).getByRole("heading", { name: "Hodograph" }));
  expect(hodograph.open).toBe(true);
  expect(within(hodograph).getByRole("combobox", { name: "Center and zoom" })).toBeTruthy();
  expect(screen.getByRole("group", { name: "View controls" }).hasAttribute("open")).toBe(false);
  expect(within(editor).getByRole("combobox", { name: "Profile level" })).toBeTruthy();
  expect(within(editor).getByRole("form", { name: "Edit selected level" }).contains(input)).toBe(true);
  expect(editor.compareDocumentPosition(screen.getByRole("button", { name: "Export PNG" })) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  await userEvent.clear(input); await userEvent.type(input, "32");
  expect(sidebar?.contains(input)).toBe(true);
  await userEvent.click(screen.getByRole("tab", { name: "Sources" }));
  expect(screen.getByText("retained.npz")).toBeTruthy();
  expect(screen.queryByLabelText("Sounding details")).toBeNull();
  await userEvent.click(screen.getByRole("tab", { name: "Controls" }));
  expect(screen.getByRole("spinbutton", { name: "Temperature °C" })).toBe(input);
  expect(input.value).toBe("32");
  await userEvent.click(screen.getByRole("button", { name: "Hide controls" }));
  const show = screen.getByRole("button", { name: "Show Controls" });
  await waitFor(() => { expect(document.activeElement).toBe(show); });
  await userEvent.click(show);
  expect(input.value).toBe("32");
  expect(screen.getByTestId("sounding-image")).toBe(image);
  expect(render).toHaveBeenCalledOnce();
  await userEvent.click(screen.getByRole("button", { name: "Finish editing" }));
  expect(screen.queryByRole("region", { name: "Level editor" })).toBeNull();
  expect(screen.getByRole("button", { name: "Inspect" }).getAttribute("aria-pressed")).toBe("true");
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Inspect" }));
  expect(charts?.open).toBe(true);
  expect(screen.getByRole("group", { name: "View controls" }).hasAttribute("open")).toBe(true);
});

async function openMultiTimeControls() {
  const user = userEvent.setup();
  const store = useSoundingStore.getState();
  const other = parseSoundingSummary(summaryExample);
  const multi = { ...other, soundingId: "multi-time", title: "Two-time profile", timeCount: 2, times: [other.validTime, "2026-06-26T01:00:00Z"] };
  store.add(other);
  store.add(multi);
  const base = createTransport();
  const requests: { soundingId: string; view: ViewRequest }[] = [];
  renderWithBackend(<SoundingWorkspace />, { ...base, call: (command, args) => {
    if (command !== "render_sounding_view") return base.call(command, args);
    requests.push(args as { soundingId: string; view: ViewRequest });
    return Promise.resolve(renderedSounding);
  } });
  await screen.findByTestId("sounding-image");
  await user.click(screen.getByRole("tab", { name: "Controls" }));
  return { user, other, multi, requests };
}

it("reopens the controls on a new profile using the saved workspace and the first render", async () => {
  const repository = createPreferencesRepository(() => localStorage);
  const stop = startPreferenceSync(repository);
  const { user, other } = await openMultiTimeControls();
  await user.click(screen.getByRole("button", { name: "ML" }));
  await user.click(screen.getByRole("button", { name: "Fit sounding to view" }));
  const select = async (name: string, option: string) => {
    const menu = screen.getByRole<HTMLButtonElement>("combobox", { name });
    await waitFor(() => { expect(menu.disabled).toBe(false); });
    await user.click(menu);
    await user.click(screen.getByRole("option", { name: option }));
  };
  await select("Image resolution", "HD · lossless");
  await select("Trace top", "100 mb");
  await select("Height chart", "Storm-Relative Wind");
  await select("Diagnostic panel", "Sig-Hail Stats");
  await user.click(screen.getByRole("heading", { name: "Hodograph" }));
  await user.click(screen.getByRole("button", { name: "Edit profile" }));
  await user.click(screen.getByText("View", { selector: "summary" }));
  await waitFor(() => { expect(useSoundingStore.getState().editSections.view).toBe(true); });
  stop();
  cleanup();
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  applyPreferences(repository.load());
  useSoundingStore.getState().add({ ...other, soundingId: "another" });
  const base = createTransport(), calls: unknown[] = [];
  renderWithBackend(<SoundingWorkspace />, { ...base, call: (command, args) => {
    if (command !== "render_sounding_view") return base.call(command, args);
    calls.push(args);
    return Promise.resolve(renderedSounding);
  } });
  await screen.findByTestId("sounding-image");
  expect(calls).toHaveLength(1);
  expect(calls[0]).toMatchObject({ soundingId: "another", ascent: "ML", imageMode: "hd",
    view: { edits: [], hodograph: { topPressure: 100 }, chart: "srw", panel: "SHIP" } });
  expect(screen.getByRole("tab", { name: "Controls", selected: true })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Edit profile", pressed: true })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Fit sounding to view", pressed: true })).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Finish editing" }));
  expect(screen.getByRole<HTMLDetailsElement>("group", { name: "Hodograph" }).open).toBe(false);
  expect(screen.getByRole("combobox", { name: "Diagnostic panel" }).textContent).toBe("Sig-Hail Stats");
  expect(useSoundingStore.getState().views).toEqual({});
});

it("sends explicit hodograph choices from Controls and retains them across mode, time, and profile changes", async () => {
  const { user, other, multi, requests } = await openMultiTimeControls();
  const lastRender = () => requests.at(-1);

  const getControl = (name: string) => {
    const panel = within(screen.getByRole("tabpanel", { name: "Controls" }));
    return within(panel.getByRole("group", { name: "Hodograph" })).getByRole("combobox", { name });
  };
  expect(getControl("Trace top").textContent).toBe("150 mb");
  expect(getControl("Center and zoom").textContent).toBe("Fit trace");
  expect(getControl("Wind vectors").textContent).toBe("All vectors");
  expect(lastRender()?.view).toEqual({ edits: [] });

  const traceTop = getControl("Trace top");
  const trigger = vi.spyOn(traceTop, "getBoundingClientRect").mockReturnValue(new DOMRect(100, window.innerHeight - 60, 300, 40));
  await user.click(traceTop);
  const menu = screen.getByRole("listbox", { name: "Trace top" });
  expect(menu.dataset.side).toBe("top");
  expect(menu.style.getPropertyValue("--popover-anchor-w")).toBe("300px");
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(traceTop);
  trigger.mockReturnValue(new DOMRect(100, 20, 300, 40));
  await user.click(traceTop);
  expect(screen.getByRole("listbox", { name: "Trace top" }).dataset.side).toBe("bottom");
  await user.keyboard("{End}{Enter}");
  expect(document.activeElement).toBe(traceTop);
  const traceTopRequest = { edits: [], hodograph: { topPressure: 100 } };
  await waitFor(() => { expect(lastRender()?.view).toEqual(traceTopRequest); });
  const previous = lastRender()?.view;

  const winter = screen.getByRole<HTMLButtonElement>("button", { name: "Winter" });
  await waitFor(() => { expect(winter.disabled).toBe(false); });
  await user.click(winter);
  expect(getControl("Wind vectors").textContent).toBe("Trace only");
  await waitFor(() => { expect(lastRender()?.view).toEqual({ ...traceTopRequest, mode: "winter" }); });
  await user.click(getControl("Center and zoom"));
  await user.click(screen.getByRole("option", { name: "Right mover (RM)" }));
  await waitFor(() => {
    expect(lastRender()?.view).toEqual({ edits: [], mode: "winter", hodograph: { topPressure: 100, frame: "right" } });
  });
  await user.click(getControl("Wind vectors"));
  await user.click(screen.getByRole("option", { name: "Trace only", selected: true }));
  const selected = { edits: [], hodograph: { topPressure: 100, frame: "right", vectors: "none" } };
  await waitFor(() => { expect(lastRender()?.view).toEqual({ ...selected, mode: "winter" }); });
  expect(previous).toEqual(traceTopRequest);

  const severe = screen.getByRole<HTMLButtonElement>("button", { name: "Severe" });
  await waitFor(() => { expect(severe.disabled).toBe(false); });
  await user.click(severe);
  expect(getControl("Wind vectors").textContent).toBe("Trace only");
  await waitFor(() => { expect(lastRender()?.view).toEqual(selected); });
  await user.click(screen.getByRole("combobox", { name: "Sounding time (UTC)" }));
  await user.keyboard("{End}{Enter}");
  await waitFor(() => { expect(lastRender()?.view).toEqual({ ...selected, timeIndex: 1 }); });

  await user.click(screen.getByRole("tab", { name: "Sources" }));
  await user.click(screen.getByRole("button", { name: other.title }));
  await waitFor(() => {
    expect(lastRender()?.soundingId).toBe(other.soundingId);
    expect(lastRender()?.view).toEqual(selected);
  });
  await user.click(screen.getByRole("button", { name: `Close ${multi.title}` }));
  expect(screen.queryByRole("dialog", { name: "Discard sounding changes?" })).toBeNull();
  expect(useSoundingStore.getState().views).toEqual({});
});

it("keeps the parcel table column choice across severe soundings and times", async () => {
  const { user, other, requests } = await openMultiTimeControls();

  const cape = "ECAPE / 3CAPE / 6CAPE";
  const levels = "LFC / EL / MPL";
  const getColumns = () => within(screen.getByRole("region", { name: "Chart Panels" }))
    .getByRole("combobox", { name: "Parcel table columns" });
  const columns = getColumns();
  expect(columns.textContent).toBe(cape);
  expect(requests.at(-1)?.view).toStrictEqual({ edits: [] });

  columns.focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement).toBe(screen.getByRole("option", { name: cape, selected: true }));
  await user.keyboard("{ArrowDown}{Enter}");
  expect(document.activeElement).toBe(columns);
  expect(columns.textContent).toBe(levels);
  const levelsView = { edits: [], parcelColumns: "levels" };
  await waitFor(() => { expect(requests.at(-1)?.view).toStrictEqual(levelsView); });

  const winter = screen.getByRole<HTMLButtonElement>("button", { name: "Winter" });
  await waitFor(() => { expect(winter.disabled).toBe(false); });
  await user.click(winter);
  expect(screen.queryByRole("combobox", { name: "Parcel table columns" })).toBeNull();
  await waitFor(() => { expect(requests.at(-1)?.view).toStrictEqual({ edits: [], mode: "winter" }); });

  const severe = screen.getByRole<HTMLButtonElement>("button", { name: "Severe" });
  await waitFor(() => { expect(severe.disabled).toBe(false); });
  await user.click(severe);
  expect(getColumns().textContent).toBe(levels);
  await user.click(screen.getByRole("combobox", { name: "Sounding time (UTC)" }));
  await user.keyboard("{End}{Enter}");
  await waitFor(() => { expect(requests.at(-1)?.view).toStrictEqual({ ...levelsView, timeIndex: 1 }); });

  await user.click(screen.getByRole("tab", { name: "Sources" }));
  await user.click(screen.getByRole("button", { name: other.title }));
  await waitFor(() => {
    expect(requests.at(-1)).toMatchObject({ soundingId: other.soundingId });
    expect(requests.at(-1)?.view).toStrictEqual(levelsView);
  });
  await user.click(screen.getByRole("tab", { name: "Controls" }));
  expect(getColumns().textContent).toBe(levels);
  await user.click(getColumns());
  await user.click(screen.getByRole("option", { name: cape }));
  expect(getColumns().textContent).toBe(cape);
  await waitFor(() => { expect(requests.at(-1)?.view).toStrictEqual({ edits: [] }); });
});
