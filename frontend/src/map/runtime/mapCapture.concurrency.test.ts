// @vitest-environment jsdom
import type { Map as MapLibreMap } from "maplibre-gl";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/appStore";
import { captureMapFrame } from "./mapCapture";

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", () => 1);
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage: vi.fn(), clearRect: vi.fn() } as unknown as CanvasRenderingContext2D);
});

afterEach(() => {
  useAppStore.setState(useAppStore.getInitialState(), true);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("serializes overlapping high-DPI captures on the same map and restores native pixelRatio", async () => {
  const canvas = document.createElement("canvas");
  const weather = document.createElement("canvas");
  Object.defineProperties(canvas, { clientWidth: { value: 500 }, clientHeight: { value: 400 } });
  canvas.width = 500;
  canvas.height = 400;
  weather.width = 500;
  weather.height = 400;
  let pixelRatio = 1;
  const ratioHistory: number[] = [];
  const handlers = new Map<string, () => void>();
  const map = {
    getCanvas: () => canvas,
    getPixelRatio: () => pixelRatio,
    setPixelRatio: vi.fn((ratio: number) => {
      pixelRatio = ratio;
      ratioHistory.push(ratio);
      canvas.width = 500 * ratio;
      canvas.height = 400 * ratio;
    }),
    triggerRepaint: vi.fn(),
    isMoving: () => false,
    areTilesLoaded: () => true,
    on: (name: string, callback: () => void) => { handlers.set(name, callback); },
    off: (name: string) => { handlers.delete(name); },
  } as unknown as MapLibreMap;
  const overlayListeners = new Set<() => void>();
  const overlay = {
    getCanvas: () => weather,
    setProps: vi.fn((props: { useDevicePixels?: number }) => {
      if (props.useDevicePixels !== undefined) {
        weather.width = 500 * props.useDevicePixels;
        weather.height = 400 * props.useDevicePixels;
      }
    }),
  } as unknown as MapLibreOverlay;
  const subscribeOverlay = (callback: () => void) => {
    overlayListeners.add(callback);
    return () => { overlayListeners.delete(callback); };
  };

  const first = captureMapFrame(map, overlay, () => true, subscribeOverlay, new AbortController().signal, { width: 1000, height: 800 });
  const second = captureMapFrame(map, overlay, () => true, subscribeOverlay, new AbortController().signal, { width: 1500, height: 1200 });
  expect(ratioHistory).toEqual([2]);

  handlers.get("render")?.();
  overlayListeners.forEach((cb) => { cb(); });
  await first;
  await vi.waitFor(() => { expect(pixelRatio).toBe(3); });

  handlers.get("render")?.();
  overlayListeners.forEach((cb) => { cb(); });
  await second;
  expect(pixelRatio).toBe(1);
  expect(ratioHistory).toEqual([2, 1, 3, 1]);
});
