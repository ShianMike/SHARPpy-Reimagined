// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { useGraphicsStore } from "../../stores/graphicsStore";
import { useMapStore } from "../../stores/mapStore";
import { useHoverStore } from "../hover/hoverStore";
import { MapRuntime } from "./MapRuntime";

const calls = vi.hoisted(() => [] as string[]);
const pixelRatios = vi.hoisted(() => new Map<HTMLElement, number[]>());
vi.mock("./maplibreWorker", () => ({}));
vi.mock("maplibre-gl", () => ({ Map: class {
  private center = { lng: -97, lat: 35 };
  private zoom = 4;
  private ratio: number;
  private listeners = new globalThis.Map<string, Set<() => void>>();
  constructor(options: { pixelRatio: number }) { this.ratio = options.pixelRatio; }
  keyboard = { disableRotation: vi.fn() };
  touchZoomRotate = { disableRotation: vi.fn(), isActive: () => false };
  dragPan = { isActive: () => false };
  boxZoom = { isActive: () => false };
  isMoving = vi.fn(() => false);
  on(event: string, listener: () => void) {
    const listeners = this.listeners.get(event) ?? new Set();
    listeners.add(listener); this.listeners.set(event, listeners);
  }
  off(event: string, listener: () => void) { this.listeners.get(event)?.delete(listener); }
  emit(event: string) { this.listeners.get(event)?.forEach((listener) => { listener(); }); }
  getPixelRatio() { return this.ratio; }
  setPixelRatio = vi.fn((ratio: number) => {
    if (this.isMoving()) throw new Error("Resize interrupted a gesture");
    this.ratio = ratio;
    this.emit("movestart"); this.emit("move"); this.emit("resize"); this.emit("moveend");
  });
  resize = vi.fn();
  getCenter() { return this.center; }
  getZoom() { return this.zoom; }
  jumpTo(options: { center: [number, number] | { lng: number; lat: number }; zoom: number }) {
    if (!Array.isArray(options.center)) {
      if (this.isMoving()) throw new Error("Camera copy interrupted a gesture");
      this.center = options.center; this.zoom = options.zoom;
      this.emit("movestart"); this.emit("move"); this.emit("moveend");
      return;
    }
    this.center = { lng: options.center[0], lat: options.center[1] }; this.zoom = options.zoom;
    calls.push("saved camera");
  }
  flyTo(options: { center: [number, number]; zoom: number }) { this.jumpTo(options); }
  fitBounds() { calls.push("default camera"); }
  addControl() { calls.push("overlay attached"); }
  remove() {}
} }));
vi.mock("../canvasTokens", () => ({ documentTokenReader: () => () => "monospace", readCanvasTokens: () => ({ lengths: { pickingRadius: 6 } }), readCameraDurationMs: () => 0 }));
vi.mock("./runtimeEvents", () => ({
  wireMapEvents: () => undefined, wireOverlayEvents: () => () => undefined,
  createPanelOverlay: (_tokens: unknown, _ratio: number, target: MapRuntime) => {
    const history: number[] = [];
    pixelRatios.set(target.container, history);
    return { setProps: (props: { useDevicePixels: number }) => history.push(props.useDevicePixels) };
  },
}));
vi.mock("../forecastDrawing/forecastDrawingRuntime", () => ({ wireMapDrawingTools: () => () => undefined }));
vi.mock("./runtimeWiring", async (importOriginal) => ({ ...await importOriginal<typeof import("./runtimeWiring")>(), createRuntimeWatch: () => ({ dispose: () => undefined }) }));
vi.mock("./stationScene", async (importOriginal) => {
  const { StationScene } = await importOriginal<typeof import("./stationScene")>();
  return { StationScene: class extends StationScene { override updateLabels() {} override render() {} } };
});

const original = useMapStore.getState(), graphics = useGraphicsStore.getState();
afterEach(() => {
  useMapStore.setState(original, true); useGraphicsStore.setState(graphics, true);
  calls.length = 0; pixelRatios.clear(); vi.unstubAllGlobals(); vi.useRealTimers();
});

it.each([false, true])("initializes the map camera before attaching the overlay (saved=%s)", (saved) => {
  useMapStore.setState({ cameraSnapshot: saved ? { center: [-97, 35], zoom: 4 } : null });
  const runtime = new MapRuntime(document.createElement("div"), 1);
  try {
    expect(calls).toEqual([saved ? "saved camera" : "default camera", "overlay attached"]);
  } finally {
    runtime.dispose();
  }
});

it.each([false, true])("restores the exact latest camera when rebuilt before the snapshot delay (move ended=%s)", (ended) => {
  vi.useFakeTimers();
  const previous = { center: [-98, 36] as [number, number], zoom: 4 };
  const latest = { center: [-97.4567890123, 35.2345678901] as [number, number], zoom: 6.375 };
  useMapStore.setState({ cameraSnapshot: previous });
  const runtime = new MapRuntime(document.createElement("div"));
  runtime.map?.jumpTo(latest);
  if (ended) runtime.moveEnded();
  runtime.dispose();
  expect(useMapStore.getState().cameraSnapshot).toEqual(latest);
  const replacement = new MapRuntime(document.createElement("div"));
  try {
    expect(replacement.map?.getCenter()).toEqual({ lng: latest.center[0], lat: latest.center[1] });
    expect(replacement.map?.getZoom()).toBe(latest.zoom);
    vi.advanceTimersByTime(500);
    expect(useMapStore.getState().cameraSnapshot).toEqual(latest);
  } finally { replacement.dispose(); }
});

it("does not replace the shared camera when a secondary panel closes", () => {
  const snapshot = { center: [-97, 35] as [number, number], zoom: 6.375 };
  useMapStore.setState({ cameraSnapshot: snapshot });
  const runtime = new MapRuntime(document.createElement("div"), 1);
  runtime.map?.jumpTo({ center: [-90, 40], zoom: 3 });
  runtime.dispose();
  expect(useMapStore.getState().cameraSnapshot).toBe(snapshot);
});

it("focuses radar coordinates without a sounding-station record and retains a closer zoom", () => {
  const runtime = new MapRuntime(document.createElement("div"));
  const secondary = new MapRuntime(document.createElement("div"), 1);
  const position = { latitude: 35.3333, longitude: -97.2783 };
  try {
    useMapStore.getState().requestFocus("KTLX", position);
    expect(runtime.map?.getCenter()).toEqual({ lat: position.latitude, lng: position.longitude });
    expect(runtime.map?.getZoom()).toBe(5);
    expect(secondary.map?.getCenter()).toEqual({ lat: 35, lng: -97 });
    runtime.map?.jumpTo({ center: [-90, 30], zoom: 7.25 });
    useMapStore.getState().requestFocus("KTLX", position);
    expect(runtime.map?.getCenter()).toEqual({ lat: position.latitude, lng: position.longitude });
    expect(runtime.map?.getZoom()).toBe(7.25);
  } finally { runtime.dispose(); secondary.dispose(); }
});

it("renders changed radar selection and availability scene data immediately", () => {
  const runtime = new MapRuntime(document.createElement("div"), 1);
  if (runtime.scene === null) throw new Error("Missing station scene");
  const render = vi.spyOn(runtime.scene, "render"), updateLabels = vi.spyOn(runtime.scene, "updateLabels"), setData = vi.spyOn(runtime.scene, "setData");
  try {
    const unavailableRadarSites = new Set(["KTLX"]);
    runtime.setScene({ selectedRadarSite: "KTLX" });
    expect(updateLabels).toHaveBeenCalledTimes(1);
    runtime.setScene({ unavailableRadarSites });
    expect(setData).toHaveBeenNthCalledWith(1, { selectedRadarSite: "KTLX" });
    expect(setData).toHaveBeenNthCalledWith(2, { unavailableRadarSites });
    expect(render).toHaveBeenCalledTimes(2);
    expect(updateLabels).toHaveBeenCalledTimes(1);
    runtime.setScene({ selectedRadarSite: null });
    expect(updateLabels).toHaveBeenCalledTimes(2);
  } finally { runtime.dispose(); }
});

function testMap(panel: MapRuntime) {
  return panel.map as unknown as {
    emit(event: string): void;
    isMoving: ReturnType<typeof vi.fn<() => boolean>>;
    setPixelRatio: ReturnType<typeof vi.fn<(ratio: number) => void>>;
    resize: ReturnType<typeof vi.fn>;
  };
}

it("leaves the container resize to MapLibre when a new layout keeps the same density", () => {
  const runtime = new MapRuntime(document.createElement("div"));
  try {
    for (const count of [2, 4, 1] as const) useMapStore.getState().setPanelLayout(count);
    expect(testMap(runtime).setPixelRatio).not.toHaveBeenCalled();
    expect(testMap(runtime).resize).not.toHaveBeenCalled();
  } finally { runtime.dispose(); }
});

it.each([
  [1, "balanced", 1.5, 1.5], [2, "balanced", 1.5, 1.5], [4, "balanced", 1.5, 1.125],
  [2, "balanced", 1, 1], [4, "low", 1.5, 1], [2, "high", 2, 2],
] as const)("links %i panels on %s at DPR %f without resizing during gestures", (layout, profile, dpr, normal) => {
  vi.stubGlobal("devicePixelRatio", dpr);
  useGraphicsStore.setState({ effective: { ...graphics.effective, profile } });
  useMapStore.getState().setPanelLayout(layout);
  const panels = Array.from({ length: layout }, (_, i) => new MapRuntime(document.createElement("div"), i));
  const settled = panels.map((panel) => vi.spyOn(panel, "moveEnded"));
  try {
    for (const active of panels) {
      const source = testMap(active);
      source.isMoving.mockReturnValue(true);
      for (let i = 0; i < 60; i++) {
        active.map?.jumpTo({ center: [-96 + i / 100, 35], zoom: 4 });
        source.emit("move");
      }
      expect(settled.every((fn) => fn.mock.calls.length === 0)).toBe(true);
      source.isMoving.mockReturnValue(false);
      source.emit("moveend");
      for (const panel of panels) {
        expect(panel.map?.getCenter()).toEqual(active.map?.getCenter());
        expect(panel.map?.getPixelRatio()).toBe(normal);
        expect(testMap(panel).setPixelRatio).not.toHaveBeenCalled();
        expect(pixelRatios.get(panel.container)).toEqual([]);
      }
      for (const fn of settled) { expect(fn).toHaveBeenCalledOnce(); fn.mockClear(); }
    }
  } finally { panels.forEach((panel) => { panel.dispose(); }); }
});

it("applies a pending density change once after the gesture, without recursive camera events", () => {
  vi.stubGlobal("devicePixelRatio", 1.5);
  const runtime = new MapRuntime(document.createElement("div"));
  const map = testMap(runtime);
  const settled = vi.spyOn(runtime, "moveEnded");
  try {
    map.isMoving.mockReturnValue(true);
    useMapStore.getState().setPanelLayout(4);
    expect(map.setPixelRatio).not.toHaveBeenCalled();
    map.isMoving.mockReturnValue(false);
    map.emit("moveend");
    map.emit("idle");
    expect(map.setPixelRatio).toHaveBeenCalledExactlyOnceWith(1.125);
    expect(pixelRatios.get(runtime.container)).toEqual([1.125]);
    expect(settled).toHaveBeenCalledOnce();
  } finally { runtime.dispose(); }
});

it.each([
  { projection: "mercator", linear: false },
  { projection: "globe", linear: true },
] as const)("fits regions with the configured duration and a safe $projection transition", ({ projection, linear }) => {
  useMapStore.setState({ view: "map", projection });
  const runtime = new MapRuntime(document.createElement("div"));
  try {
    if (!runtime.map) throw new Error("Missing test map");
    const fit = vi.spyOn(runtime.map, "fitBounds");
    runtime.fitRegion([[122, 24], [147, 46]]);
    expect(fit).toHaveBeenCalledExactlyOnceWith([[122, 24], [147, 46]], { duration: 0, linear });
  } finally { runtime.dispose(); }
});

it("updates capture readiness without submitting layers again when the scene stays the same", () => {
  const runtime = new MapRuntime(document.createElement("div"), 1);
  try {
    const { scene } = runtime;
    if (scene === null) throw new Error("Missing station scene");
    const radarSites = [{ id: "KTLX", latitude: 35.33, longitude: -97.28 }];
    runtime.setScene({ radarSites, captureTime: "2026-11-20T09:00:00Z" });
    const render = vi.spyOn(scene, "render");
    const updateLabels = vi.spyOn(scene, "updateLabels");

    runtime.setScene({ radarSites, captureTime: "2026-11-20T10:00:00Z", captureReady: true });
    expect(scene.readyForCapture()).toBe(true);
    expect(render).not.toHaveBeenCalled();

    runtime.setScene({ radarSites, captureReady: false, reports: [] });
    expect(scene.readyForCapture()).toBe(false);
    expect(render).toHaveBeenCalledTimes(1);
    expect(updateLabels).not.toHaveBeenCalled();
  } finally { runtime.dispose(); }
});

it("clears a removed spotter popup for its own panel while preserving other inspection state", () => {
  const runtime = new MapRuntime(document.createElement("div"), 1);
  const other = new MapRuntime(document.createElement("div"), 2);
  const position = { longitude: -97, latitude: 35, updatedAt: "2026-11-20T09:10:27Z", chaseCam: false };
  const remaining = { ...position, longitude: -96 };
  const pointer = { panel: 1, longitude: -97, latitude: 35, x: 100, y: 50 };
  const pinned = { kind: "spotter" as const, panel: 1, position };
  try {
    runtime.setScene({ spotterPositions: [position, remaining] });
    useHoverStore.setState({ pointer, pinned });
    other.setScene({ spotterPositions: null });
    runtime.setScene({ reports: [] });
    runtime.setScene({ spotterPositions: [remaining, { ...position }] });
    expect(useHoverStore.getState().pinned).toBe(pinned);

    runtime.setScene({ spotterPositions: [remaining] });
    expect(useHoverStore.getState().pinned).toBeNull();
    expect(useHoverStore.getState().pointer).toBe(pointer);

    runtime.setScene({ spotterPositions: [position] });
    useHoverStore.getState().pin(pinned);
    runtime.setScene({ spotterPositions: null });
    expect(useHoverStore.getState().pinned).toBeNull();
  } finally { runtime.dispose(); other.dispose(); }
});

it("disables map rotation handlers and wraps multi-world longitudes when saving camera snapshots", () => {
  const runtime = new MapRuntime(document.createElement("div"));
  try {
    const map = runtime.map as unknown as {
      keyboard: { disableRotation: ReturnType<typeof vi.fn> };
      touchZoomRotate: { disableRotation: ReturnType<typeof vi.fn> };
      jumpTo: (options: { center: [number, number]; zoom: number }) => void;
    };
    expect(map.keyboard.disableRotation).toHaveBeenCalledOnce();
    expect(map.touchZoomRotate.disableRotation).toHaveBeenCalledOnce();
    map.jumpTo({ center: [265, 35], zoom: 5 });
    runtime.moveEnded();
    runtime.dispose();
    expect(useMapStore.getState().cameraSnapshot).toEqual({ center: [-95, 35], zoom: 5 });
  } finally { runtime.dispose(); }
});
