// @vitest-environment jsdom
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import type { Map as MapLibreMap } from "maplibre-gl";
import { afterEach, expect, it, vi } from "vitest";
import { linkCamera } from "../../map/runtime/cameraLink";
import {
  clearBackdropRegistryForTest,
  registerLiquidGlassBackdrop,
  subscribeBackdropFrames,
  type BackdropFrameEvent,
} from "./backdropRegistry";

afterEach(() => { clearBackdropRegistryForTest(); vi.restoreAllMocks(); });

it("keeps the glass capture budget through copied movement and captures the settled view", () => {
  const now = vi.spyOn(performance, "now").mockReturnValue(100);
  const frames: number[] = [];
  const unsub = subscribeBackdropFrames(({ panel }) => { frames.push(panel); });
  let moving = true;
  const maps = [0, 1].map((panel) => {
    const listeners = new Map<string, Set<() => void>>();
    const canvas = document.createElement("canvas");
    canvas.getBoundingClientRect = () => new DOMRect(0, 0, 640, 360);
    const emit = (name: string) => { listeners.get(name)?.forEach((f) => { f(); }); };
    const map = {
      getCenter: () => ({ lng: -97, lat: 35 }), getZoom: () => 4, getCanvas: () => canvas,
      isMoving: () => moving && panel === 0,
      dragPan: { isActive: () => false }, boxZoom: { isActive: () => false }, touchZoomRotate: { isActive: () => false },
      triggerRepaint: vi.fn(),
      on(event: string, f: () => void) {
        const callbacks = listeners.get(event) ?? new Set();
        callbacks.add(f); listeners.set(event, callbacks);
      },
      off: (event: string, f: () => void) => { listeners.get(event)?.delete(f); },
    };
    const instance = map as unknown as MapLibreMap;
    registerLiquidGlassBackdrop(panel, instance, { getCanvas: () => canvas } as unknown as MapLibreOverlay,
      () => () => undefined);
    return { emit, map, unlink: linkCamera(instance, vi.fn()) };
  });
  try {
    const render = () => { maps.forEach(({ emit }) => { emit("render"); }); };
    render();
    now.mockReturnValue(136);
    maps[1]?.emit("moveend");
    render();
    expect(frames).toEqual([0, 1]);
    expect(maps[1]?.map.triggerRepaint).not.toHaveBeenCalled();
    now.mockReturnValue(166);
    render();
    expect(frames).toEqual([0, 1, 0, 1]);
    moving = false;
    maps[0]?.emit("moveend");
    render();
    expect(frames).toEqual([0, 1, 0, 1, 0, 1]);
  } finally {
    unsub();
    maps.forEach(({ unlink }) => { unlink(); });
  }
});

it("skips backdrop capture during webglcontextlost and resumes after webglcontextrestored", () => {
  const mapListeners = new Map<string, Set<() => void>>();
  const mapCanvas = document.createElement("canvas");
  mapCanvas.width = 400;
  mapCanvas.height = 300;
  mapCanvas.getBoundingClientRect = () => new DOMRect(0, 0, 400, 300);

  const overlayCanvas = document.createElement("canvas");
  overlayCanvas.width = 400;
  overlayCanvas.height = 300;
  overlayCanvas.getBoundingClientRect = () => new DOMRect(0, 0, 400, 300);

  const fakeMap = {
    getCanvas: () => mapCanvas,
    on: (ev: string, fn: () => void) => {
      const set = mapListeners.get(ev) ?? new Set<() => void>();
      set.add(fn);
      mapListeners.set(ev, set);
    },
    off: (ev: string, fn: () => void) => { mapListeners.get(ev)?.delete(fn); },
  } as unknown as MapLibreMap;

  const fakeOverlay = { getCanvas: () => overlayCanvas } as unknown as MapLibreOverlay;
  let fireOverlayRender: () => void = () => undefined;
  const events: BackdropFrameEvent[] = [];
  const unsub = subscribeBackdropFrames((ev) => events.push(ev));

  registerLiquidGlassBackdrop(0, fakeMap, fakeOverlay, (cb) => {
    fireOverlayRender = cb;
    return () => { fireOverlayRender = () => undefined; };
  });

  const fireBaseRender = () => { for (const fn of mapListeners.get("render") ?? []) fn(); };
  fireBaseRender();
  fireOverlayRender();
  expect(events.map((e) => e.kind)).toEqual(["base", "overlay"]);

  events.length = 0;
  mapCanvas.dispatchEvent(new Event("webglcontextlost"));
  overlayCanvas.dispatchEvent(new Event("webglcontextlost"));
  fireBaseRender();
  fireOverlayRender();
  expect(events).toEqual([]);

  mapCanvas.dispatchEvent(new Event("webglcontextrestored"));
  overlayCanvas.dispatchEvent(new Event("webglcontextrestored"));
  fireBaseRender();
  fireOverlayRender();
  expect(events.map((e) => e.kind)).toEqual(["base", "overlay"]);
  unsub();
});
