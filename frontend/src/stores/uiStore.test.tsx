// @vitest-environment jsdom
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useTheme, useUiStore } from "./uiStore";
import { DEFAULT_FORECAST_EXPORT_SETTINGS } from "./forecastExportSettings";
import { DEFAULT_GITHUB_STAR_PREFERENCE } from "./githubStarPreferences";
import { resetAllSettings } from "./preferences";

afterEach(() => { cleanup(); vi.unstubAllGlobals(); useUiStore.setState({ lastVersion: null, lastUpdateCheckWindow: null, whatsNewOpen: false, githubStar: DEFAULT_GITHUB_STAR_PREFERENCE, theme: "system", uiScale: 80, speed: 1, loop: true, smoothPlayback: false, collapsed: false, popupPositions: {}, forecastExport: DEFAULT_FORECAST_EXPORT_SETTINGS, forecastOutlinesOnly: false }); });

it("keeps the Beta sounding layout opt-in across restarts and resets", () => {
  const { merge, partialize } = useUiStore.persist.getOptions();
  if (merge === undefined || partialize === undefined) throw new Error("UI preferences require persistence");
  const initial = useUiStore.getInitialState();
  expect(initial.soundingLayout).toBe("classic");
  expect(merge({}, initial).soundingLayout).toBe("classic");
  expect(merge({ soundingLayout: "unknown" }, initial).soundingLayout).toBe("classic");
  useUiStore.getState().setSoundingLayout("beta");
  expect(merge(partialize(useUiStore.getState()), initial).soundingLayout).toBe("beta");
  resetAllSettings();
  expect(useUiStore.getState().soundingLayout).toBe("classic");
});

it("restores valid forecast export choices and defaults missing or invalid fields independently", () => {
  const merge = useUiStore.persist.getOptions().merge;
  if (merge === undefined) throw new Error("Persistence requires a validating merge");
  const state = useUiStore.getInitialState();
  for (const forecastExport of [undefined, null, "corrupt", [], { scope: "all", width: -1, delay: "500" }]) {
    expect(merge({ forecastExport }, state).forecastExport).toEqual(DEFAULT_FORECAST_EXPORT_SETTINGS);
  }
  expect(merge({ forecastExport: { scope: "layout", width: 2560, delay: 500 } }, state).forecastExport)
    .toEqual({ mode: "animation", scope: "layout", width: 2560, delay: 500 });
  expect(merge({ forecastExport: { scope: "layout", width: 9999, delay: 1000 } }, state).forecastExport)
    .toEqual({ mode: "animation", scope: "layout", width: 1920, delay: 1000 });
});

it("persists forecast export settings and rehydrates them across a fresh UI session", async () => {
  const storage = useUiStore.persist.getOptions().storage;
  if (storage === undefined) throw new Error("UI preferences require storage");
  useUiStore.getState().setForecastExport({ width: 3840, delay: 250, scope: "layout" });
  const saved = await storage.getItem("sharppy-workspace-ui");
  expect(saved?.state).toMatchObject({ forecastExport: { width: 3840, delay: 250, scope: "layout" } });
  useUiStore.setState({ forecastExport: DEFAULT_FORECAST_EXPORT_SETTINGS });
  if (saved === null) throw new Error("Export settings were not saved");
  await storage.setItem("sharppy-workspace-ui", saved);
  await useUiStore.persist.rehydrate();
  expect(useUiStore.getState().forecastExport).toEqual({ mode: "animation", width: 3840, delay: 250, scope: "layout" });
});

it("validates persisted workspace settings and ignores transient navigation state", () => {
  const state = useUiStore.getState();
  const merge = useUiStore.persist.getOptions().merge;
  if (merge === undefined) throw new Error("Persistence requires a validating merge");
  expect(merge({ theme: "invalid", speed: -1, loop: "false", collapsed: "yes", navigationOpen: true }, state)).toMatchObject({ theme: "system", speed: 1, loop: true, collapsed: false, navigationOpen: false });
  expect(merge({ theme: "light", speed: 2, loop: false, collapsed: true }, state)).toMatchObject({ theme: "light", speed: 2, loop: false, collapsed: true });
  expect(merge({ smoothPlayback: "yes", forecastOutlinesOnly: "yes" }, state)).toMatchObject({ smoothPlayback: false, forecastOutlinesOnly: false });
  expect(merge({ smoothPlayback: true, forecastOutlinesOnly: true }, state)).toMatchObject({ smoothPlayback: true, forecastOutlinesOnly: true });
  expect(merge({ lastVersion: "3.1.0", whatsNewOpen: true }, state)).toMatchObject({ lastVersion: "3.1.0", whatsNewOpen: false });
  expect(merge({ lastVersion: { invalid: true } }, state)).toMatchObject({ lastVersion: null });
  expect(merge({ lastVersion: "corrupted" }, state)).toMatchObject({ lastVersion: null });
  for (const value of [-1, 1.5, "corrupted", Infinity]) expect(merge({ lastUpdateCheckWindow: value }, state)).toMatchObject({ lastUpdateCheckWindow: null });
  expect(merge({ lastUpdateCheckWindow: Date.parse("2026-10-25T12:00:00Z") }, state)).toMatchObject({ lastUpdateCheckWindow: Date.parse("2026-10-25T12:00:00Z") });
  useUiStore.getState().setSmoothPlayback(true);
  useUiStore.getState().setForecastOutlinesOnly(true);
  expect(useUiStore.persist.getOptions().partialize?.(useUiStore.getState())).toMatchObject({ smoothPlayback: true, forecastOutlinesOnly: true });
  expect(merge({ popupPositions: { model: { x: 150, y: 230 }, parameter: { x: 80, y: 90 }, run: { x: Infinity, y: "12" }, hour: null } }, state)).toMatchObject({ popupPositions: { model: { x: 150, y: 230 }, parameter: { x: 80, y: 90 } } });
  expect(merge({ popupPosition: { x: 150, y: 230 } }, state)).toMatchObject({ popupPositions: {} });
  useUiStore.getState().setPopupPosition("model", { x: 150, y: 230 });
  expect(useUiStore.persist.getOptions().partialize?.(useUiStore.getState())).toMatchObject({ popupPositions: { model: { x: 150, y: 230 } } });
});

it("restores optional outlook details across sessions", () => {
  const state = useUiStore.getInitialState();
  const { merge, partialize } = useUiStore.persist.getOptions();
  if (merge === undefined || partialize === undefined) throw new Error("UI preferences require persistence");
  expect(merge({}, state).forecastDrawingDetails).toEqual({ author: "", day: null });
  expect(merge({ forecastDrawingDetails: { author: 1, day: 9 } }, state).forecastDrawingDetails)
    .toEqual({ author: "", day: null });
  state.setForecastDrawingDetails({ author: "  Casey   Nguyen ", day: 2 });
  expect(merge(partialize(useUiStore.getState()), state).forecastDrawingDetails).toEqual({ author: "Casey Nguyen", day: 2 });
  state.setForecastDrawingDetails(state.forecastDrawingDetails);
});

it.each([3, 4, 5, 6])("restores %s times playback after a fresh UI session", async (speed) => {
  const storage = useUiStore.persist.getOptions().storage;
  if (storage === undefined) throw new Error("UI preferences require storage");
  useUiStore.getState().setSpeed(speed);
  const saved = await storage.getItem("sharppy-workspace-ui");
  expect(saved?.state).toMatchObject({ speed });
  useUiStore.setState({ speed: 1 });
  if (saved === null) throw new Error("Playback preferences were not saved");
  await storage.setItem("sharppy-workspace-ui", saved);
  await useUiStore.persist.rehydrate();
  expect(useUiStore.getState().speed).toBe(speed);
});

it("follows the system theme and stops following when a theme is chosen", () => {
  const listeners = new Set<() => void>();
  const media = { matches: true, addEventListener: (_: string, listener: () => void) => { listeners.add(listener); }, removeEventListener: (_: string, listener: () => void) => { listeners.delete(listener); } };
  vi.stubGlobal("matchMedia", () => media);
  function Theme(): null { useTheme(); return null; }
  const { unmount } = render(<Theme />);
  const scale = (): string => document.documentElement.style.getPropertyValue("--ui-scale");
  expect(scale()).toBe("80%");
  act(() => { useUiStore.getState().setUiScale(115); });
  expect(scale()).toBe("115%");
  expect(document.documentElement.dataset.theme).toBe("dark");
  act(() => { media.matches = false; listeners.forEach((listener) => { listener(); }); });
  expect(document.documentElement.dataset.theme).toBe("light");
  act(() => { useUiStore.getState().setTheme("dark"); });
  act(() => { listeners.forEach((listener) => { listener(); }); });
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(scale()).toBe("115%");
  unmount();
  expect(scale()).toBe("");
  expect(listeners.size).toBe(0);
});

it("keeps all UI settings usable in memory after a storage failure, warning only once", () => {
  useUiStore.setState({ lastVersion: "3.0.0", whatsNewOpen: false });
  const save = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new Error("storage full"); });
  const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
  try {
    expect(() => { useUiStore.getState().prepareReleaseNotes("3.1.0", true); }).not.toThrow();
    expect(useUiStore.getState()).toMatchObject({ lastVersion: "3.1.0", whatsNewOpen: true });
    expect(() => { useUiStore.getState().setWhatsNewOpen(false); }).not.toThrow();
    expect(useUiStore.getState().whatsNewOpen).toBe(false);
    expect(() => {
      const ui = useUiStore.getState();
      ui.setTheme("dark"); ui.setSpeed(2); ui.setLoop(false); ui.setSmoothPlayback(true);
      ui.setCollapsed(true); ui.setNavigationOpen(true); ui.setPopupPosition("model", { x: 12, y: 34 });
      ui.setUnits({ temperature: "°F", wind: "m/s" });
    }).not.toThrow();
    expect(useUiStore.getState()).toMatchObject({ theme: "dark", speed: 2, loop: false,
      smoothPlayback: true, collapsed: true, navigationOpen: true, popupPositions: { model: { x: 12, y: 34 } } });
    expect(save).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledTimes(1);
  } finally { save.mockRestore(); warn.mockRestore(); }
});

it("validates, persists, and preserves githubStar across resetAllSettings", async () => {
  const merge = useUiStore.persist.getOptions().merge;
  const storage = useUiStore.persist.getOptions().storage;
  if (merge === undefined || storage === undefined) throw new Error("Persistence required");
  const state = useUiStore.getInitialState();
  for (const invalid of [null, "starred", { status: "bogus" }, { status: "snoozed", snoozedUntil: -1 }]) {
    expect(merge({ githubStar: invalid }, state).githubStar).toEqual(DEFAULT_GITHUB_STAR_PREFERENCE);
  }
  expect(merge({ githubStar: { status: "starred", snoozedUntil: 123 } }, state).githubStar)
    .toEqual({ status: "starred", snoozedUntil: null });
  expect(merge({ githubStar: { status: "snoozed", snoozedUntil: 1_800_000_000_000 } }, state).githubStar)
    .toEqual({ status: "snoozed", snoozedUntil: 1_800_000_000_000 });

  useUiStore.getState().setGitHubStar({ status: "starred", snoozedUntil: null });
  const saved = await storage.getItem("sharppy-workspace-ui");
  expect(saved?.state).toMatchObject({ githubStar: { status: "starred", snoozedUntil: null } });
  resetAllSettings();
  expect(useUiStore.getState().githubStar).toEqual({ status: "starred", snoozedUntil: null });
});
