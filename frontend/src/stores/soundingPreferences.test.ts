// @vitest-environment jsdom
import summaryExample from "@contracts/public/soundings/summary.example.json";
import viewExample from "@contracts/public/soundings/view.example.json";
import { afterEach, expect, it, vi } from "vitest";
import { parseSoundingSummary } from "../lib/contracts/soundings";
import { applyPreferences, createPreferencesRepository, currentPreferences, parsePreferences, startPreferenceSync } from "./preferences";
import { DEFAULT_SOUNDING_PREFERENCES, parseSoundingPreferences, soundingPreferences } from "./soundingPreferences";
import { useSoundingStore } from "./soundingStore";

const initial = useSoundingStore.getInitialState();
const summary = parseSoundingSummary(summaryExample);
afterEach(() => { useSoundingStore.setState(initial, true); localStorage.clear(); });

it("writes only workspace choices, including the last change before pagehide", () => {
  const repository = createPreferencesRepository(() => localStorage);
  const save = vi.spyOn(repository, "save");
  const stop = startPreferenceSync(repository);
  initial.add(summary);
  initial.setObserved({ stationId: "private station" });
  initial.setView(summary.soundingId, { history: [[], [{ index: 0, values: { tmpc: 33 } }]], cursor: 1, options: {} });
  initial.setChoice("EFF");
  initial.setMode("winter");
  initial.setQuality("hd");
  initial.setParcelColumns("levels");
  initial.setHodograph({ topPressure: 100, frame: "origin", vectors: "none" });
  initial.setSectionOpen("charts", false);
  initial.setEditing(true);
  initial.setSectionOpen("view", true);
  useSoundingStore.setState({ chartOptions: { chart: "srw", panel: "SHIP" }, controlsTab: true, sidebarOpen: false });
  initial.setZoom(1.25);
  stop();
  expect(save).toHaveBeenCalledOnce();
  const saved = repository.load();
  expect(saved.sounding).toEqual({
    choice: "EFF", mode: "winter", quality: "hd", parcelColumns: "levels", zoom: 1.25, editing: true,
    controlsTab: true, sidebarOpen: false, hodograph: { topPressure: 100, frame: "origin", vectors: "none" },
    chartOptions: { chart: "srw", panel: "SHIP" },
    inspectSections: { charts: false, view: true, hodograph: true },
    editSections: { charts: false, view: true, hodograph: false },
  });
  expect(JSON.stringify(saved)).not.toContain(summary.soundingId);
  expect(JSON.stringify(saved)).not.toContain("private station");
  useSoundingStore.setState(initial, true);
  applyPreferences(saved);
  expect(currentPreferences().sounding).toEqual(saved.sounding);
  expect(useSoundingStore.getState()).toMatchObject({ open: [], activeId: null, views: {}, timeIndices: {} });
});

it("does not write workspace settings just for a level edit or a new sounding", () => {
  const repository = createPreferencesRepository(() => localStorage);
  const save = vi.spyOn(repository, "save");
  const stop = startPreferenceSync(repository);
  initial.add(summary);
  initial.setView(summary.soundingId, { history: [[], [{ index: 1, values: { tmpc: 15 } }]], cursor: 1, options: {} });
  stop();
  expect(save).not.toHaveBeenCalled();
});

it("keeps valid choices in partially damaged preferences and preserves mode-dependent vector defaults", () => {
  expect(parseSoundingPreferences({
    zoom: -1, mode: "oops", quality: "hd", choice: "unknown", editing: "true", sidebarOpen: 0,
    chartOptions: { chart: "unknown", panel: "VROT", edits: [] },
    hodograph: { topPressure: 300, frame: "left", vectors: "unknown" }, inspectSections: { charts: false, view: null },
  })).toStrictEqual({ ...DEFAULT_SOUNDING_PREFERENCES, quality: "hd", hodograph: { frame: "left" },
    chartOptions: { panel: "VROT" }, inspectSections: { ...initial.inspectSections, charts: false } });
  for (const zoom of ["width", "all", "plot", 0.25, 1, 2]) expect(parseSoundingPreferences({ zoom }).zoom).toBe(zoom);
  for (const zoom of [null, 0, 2.01, NaN, "unknown"]) expect(parseSoundingPreferences({ zoom }).zoom).toBe("width");
  expect(parseSoundingPreferences({ hodograph: {} }).hodograph).toBeUndefined();
  for (const group of viewExample.options) for (const option of group.choices) {
    const chartOptions = { [group.key]: option.key };
    expect(parseSoundingPreferences({ chartOptions }).chartOptions).toEqual(chartOptions);
  }
});

it("opens pre-upgrade workspaces with the original defaults and keeps the rest of their setup", () => {
  const old = parsePreferences(JSON.stringify({ version: 1, modelKey: "gfs", panelLayout: 2 }));
  applyPreferences(old);
  expect(soundingPreferences(useSoundingStore.getState())).toEqual(DEFAULT_SOUNDING_PREFERENCES);
  expect(currentPreferences()).toMatchObject({ modelKey: "gfs", panelLayout: 2 });
  expect(useSoundingStore.getState().workspaceControls).toBe(false);
});
