// @vitest-environment jsdom
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import type { Map as MapLibreMap, MapMouseEvent } from "maplibre-gl";
import { afterEach, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/appStore";
import { panelWeather, useMapStore } from "../../stores/mapStore";
import { useHoverStore } from "../hover/hoverStore";
import { createPanelOverlay, wireOverlayEvents, type RuntimeEventTarget } from "./runtimeEvents";
import { NO_WATCH } from "./runtimeWiring";
import type { CanvasTokens } from "../canvasTokens";

type MapPointer = { point: Pick<MapMouseEvent["point"], "x" | "y">; lngLat: Pick<MapMouseEvent["lngLat"], "lng" | "lat"> };

const overlayCallbacks = vi.hoisted(() => ({
  click: undefined as ((info: import("@deck.gl/core").PickingInfo) => void) | undefined,
  hover: undefined as ((info: import("@deck.gl/core").PickingInfo) => void) | undefined,
}));
vi.mock("./overlay", () => ({ createOverlay: (_options: unknown, callbacks: { onClick: typeof overlayCallbacks.click; onHover: typeof overlayCallbacks.hover }) => {
  overlayCallbacks.click = callbacks.onClick;
  overlayCallbacks.hover = callbacks.onHover;
  return { getCanvas: () => null };
} }));

afterEach(() => { vi.unstubAllGlobals(); useHoverStore.setState(useHoverStore.getInitialState(), true); useMapStore.setState(useMapStore.getInitialState(), true); });

it.each(["interleaved", "separate"] as const)("passes the clicked panel through the %s overlay handler", (mode) => {
  useMapStore.setState({ view: "live", panelLayout: 2, activePanel: 0 });
  const site = { id: "KTLX", longitude: -97, latitude: 35 };
  const picked = { layer: { id: "radar-site-labels" }, object: site };
  const target: RuntimeEventTarget = { panel: 1, container: document.createElement("div"), primary: false, watch: NO_WATCH,
    errors: [], dragging: false, overlayReady: true, live: (fn) => fn, styleLoaded: vi.fn(), runtimeError: vi.fn() };
  if (mode === "separate") {
    createPanelOverlay({ lengths: { pickingRadius: 6 } } as CanvasTokens, 1, target);
    overlayCallbacks.click?.(picked as import("@deck.gl/core").PickingInfo);
  } else {
    const handlers = new Map<string, (event: MapPointer) => void>();
    const map = { on: (name: string, fn: (event: MapPointer) => void) => { handlers.set(name, fn); }, off: () => undefined };
    const overlay = { pickObject: () => picked };
    const unsubscribe = wireOverlayEvents(map as unknown as MapLibreMap, overlay as unknown as MapLibreOverlay, target, 6);
    handlers.get("click")?.({ point: { x: 1, y: 2 }, lngLat: { lng: -97, lat: 35 } });
    unsubscribe();
  }
  expect(useMapStore.getState().activePanel).toBe(1);
  expect(panelWeather(useMapStore.getState(), 1)).toMatchObject({ radarScope: "site", radarSite: "KTLX" });
});

it("limits live hover to station hits, clears the previous hit and keeps clicks on all overlays", () => {
  useMapStore.setState({ view: "live" });
  const events = new Map<string, (event: MapPointer) => void>();
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => frames.push(callback));
  const map = {
    on: (name: string, fn: (event: MapPointer) => void) => events.set(name, fn),
    off: () => undefined, isMoving: () => false,
  };
  const pickObject = vi.fn().mockReturnValueOnce({ layer: { id: "stations" }, object: { id: "72357" } })
    .mockReturnValue({ layer: { id: "warnings" }, object: { alert: { id: "test" } } });
  const target: RuntimeEventTarget = {
    panel: 0, container: document.createElement("div"), primary: true, watch: NO_WATCH,
    errors: [], dragging: false, overlayReady: true, live: (fn) => fn, styleLoaded: vi.fn(), runtimeError: vi.fn(),
    scene: { needsGpuHoverPick: (_map, x) => x < 20, matchesField: () => false, readyForCapture: () => false },
  };
  const event = (x: number) => ({ point: { x, y: 40 }, lngLat: { lng: -97, lat: 36 } });
  const dispose = wireOverlayEvents(map as unknown as MapLibreMap, { pickObject } as unknown as MapLibreOverlay, target, 6);
  try {
    events.get("mousemove")?.(event(10));
    frames.shift()?.(0);
    expect(useHoverStore.getState().hovered?.stationId).toBe("72357");
    expect(pickObject).toHaveBeenCalledExactlyOnceWith({ x: 10, y: 40, radius: 6, layerIds: ["stations", "station-labels"] });
    events.get("mousemove")?.(event(41));
    frames.shift()?.(16);
    expect(pickObject).toHaveBeenCalledTimes(1);
    expect(useHoverStore.getState()).toMatchObject({ hovered: null, pointer: { panel: 0, x: 41, y: 40 } });
    events.get("click")?.(event(41));
    expect(pickObject).toHaveBeenLastCalledWith({ x: 41, y: 40, radius: 6 });
    expect(useHoverStore.getState().pinned).toMatchObject({ kind: "alert", id: "test" });
  } finally { dispose(); }
});

it("coalesces map movement into one atomic pick, selects points without a pick, and cancels on leaving, moving and disposal", () => {
  const saved = useAppStore.getState();
  const handlers = new Map<string, (event: MapPointer) => void>();
  const frames = new Map<number, FrameRequestCallback>();
  let next = 0;
  vi.stubGlobal("requestAnimationFrame", (fn: FrameRequestCallback) => { frames.set(++next, fn); return next; });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => { frames.delete(id); });
  const map = {
    on: (name: string, fn: (event: MapPointer) => void) => { handlers.set(name, fn); },
    off: (name: string) => { handlers.delete(name); },
    isMoving: vi.fn(() => false),
  };
  let initialized = false;
  const overlay = { pickObject: vi.fn(() => {
    if (!initialized) throw new Error("deck.gl: assertion failed.");
    return null;
  }) };
  const target: RuntimeEventTarget = {
    panel: 2, container: document.createElement("div"), primary: false, watch: NO_WATCH,
    errors: [], dragging: false, overlayReady: false, live: (fn) => fn, styleLoaded: vi.fn(), runtimeError: vi.fn(),
  };
  const event = (x: number): MapPointer => ({ point: { x, y: 30 }, lngLat: { lng: -97, lat: 35 } });
  const emit = (name: string, x = 50): void => { handlers.get(name)?.(event(x)); };
  const flush = (): void => { const pending = [...frames.values()]; frames.clear(); pending.forEach((fn) => { fn(0); }); };
  const unsubscribe = wireOverlayEvents(map as unknown as MapLibreMap, overlay as unknown as MapLibreOverlay, target, 6);
  let writes = 0;
  const stop = useHoverStore.subscribe(() => { writes += 1; });
  try {
    emit("mousemove");
    flush();
    emit("click");
    expect(overlay.pickObject).not.toHaveBeenCalled();
    expect(useAppStore.getState().selectedPoint).toEqual({ longitude: -97, latitude: 35 });
    initialized = true;
    target.overlayReady = true;
    writes = 0;
    for (let x = 0; x < 100; x++) emit("mousemove", x);
    expect(overlay.pickObject).not.toHaveBeenCalled();
    expect(frames.size).toBe(1);
    flush();
    expect(overlay.pickObject).toHaveBeenCalledExactlyOnceWith({ x: 99, y: 30, radius: 6 });
    expect(writes).toBe(1);
    expect(useHoverStore.getState().pointer).toEqual({ panel: 2, longitude: -97, latitude: 35, x: 99, y: 30 });
    emit("click");
    expect(useAppStore.getState().selectedPoint).toEqual({ longitude: -97, latitude: 35 });
    emit("mousemove");
    useHoverStore.getState().setInspecting(false);
    overlay.pickObject.mockClear();
    writes = 0;
    flush();
    emit("mousemove");
    expect(frames.size).toBe(0);
    expect(overlay.pickObject).not.toHaveBeenCalled();
    expect(useHoverStore.getState().pointer).toBeNull();
    expect(writes).toBe(0);
    useHoverStore.getState().setInspecting(true);
    for (const exit of ["mouseout", "movestart"]) {
      emit("mousemove"); emit(exit);
      expect(frames.size).toBe(0);
      expect(useHoverStore.getState().pointer).toBeNull();
    }
    target.dragging = true;
    emit("mousemove");
    expect(frames.size).toBe(0);
    target.dragging = false;
    map.isMoving.mockReturnValue(true);
    emit("mousemove");
    expect(frames.size).toBe(0);
    map.isMoving.mockReturnValue(false);
    emit("mousemove");
    unsubscribe();
    expect(frames.size).toBe(0);
    expect(handlers.size).toBe(0);
  } finally {
    stop(); unsubscribe(); useAppStore.setState(saved, true);
  }
});

it("wraps separate-overlay coordinates, clears hover off-canvas, and strips off-globe sky hits", () => {
  const saved = useAppStore.getState();
  const map = {
    project: () => ({ x: 999, y: 999 }),
    getCanvas: () => document.createElement("canvas"),
    getStyle: () => ({ sources: {} }),
    on: vi.fn(),
    off: vi.fn(),
    isStyleLoaded: () => true,
  } as unknown as MapLibreMap;
  const target: RuntimeEventTarget = { panel: 0, container: document.createElement("div"), primary: true, watch: NO_WATCH,
    errors: [], dragging: false, overlayReady: true, live: (fn) => fn, styleLoaded: vi.fn(), runtimeError: vi.fn(), map };
  try {
    useMapStore.setState({ view: "map", projection: "mercator" });
    createPanelOverlay({ lengths: { pickingRadius: 6 } } as CanvasTokens, 1, target);
    overlayCallbacks.hover?.({ x: 12, y: 24, coordinate: [263, 35] } as import("@deck.gl/core").PickingInfo);
    expect(useHoverStore.getState().pointer).toEqual({ panel: 0, longitude: -97, latitude: 35, x: 12, y: 24 });
    overlayCallbacks.hover?.({ x: -1, y: 24, coordinate: [-97, 35] } as import("@deck.gl/core").PickingInfo);
    expect(useHoverStore.getState().pointer).toBeNull();
    useMapStore.setState({ view: "map", projection: "globe" });
    const sky = { x: 12, y: 24, coordinate: [-97, 35], layer: { id: "stations" }, object: { id: "72357" } } as unknown as import("@deck.gl/core").PickingInfo;
    overlayCallbacks.hover?.(sky);
    expect(useHoverStore.getState().pointer).toBeNull();
    expect(useHoverStore.getState().hovered).toBeNull();
    overlayCallbacks.click?.(sky);
    expect(useAppStore.getState().selectedStationId).toBe(saved.selectedStationId);
    expect(useAppStore.getState().selectedPoint).toBeNull();
  } finally {
    useAppStore.setState(saved, true);
  }
});
