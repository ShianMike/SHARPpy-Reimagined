// @vitest-environment jsdom
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import type { Map as MapLibreMap } from "maplibre-gl";
import { afterEach, expect, it } from "vitest";
import {
  clearBackdropRegistryForTest,
  registerLiquidGlassBackdrop,
  subscribeBackdropFrames,
  type BackdropFrameEvent,
} from "./backdropRegistry";

afterEach(() => { clearBackdropRegistryForTest(); });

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
