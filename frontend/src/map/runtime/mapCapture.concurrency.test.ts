// @vitest-environment jsdom
import type { Map as MapLibreMap } from "maplibre-gl";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/appStore";
import { linkCamera, refreshCameraDensity } from "./cameraLink";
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

function linkedPanel() {
  const canvas = document.createElement("canvas");
  Object.defineProperties(canvas, { clientWidth: { value: 400 }, clientHeight: { value: 320 } });
  canvas.width = 600; canvas.height = 480;
  const handlers = new Map<string, Set<() => void>>();
  const emit = (event: string) => { handlers.get(event)?.forEach((listener) => { listener(); }); };
  let lng = -97, ratio = 1.5, normal = ratio, moving = false;
  const writes: number[] = [];
  const map = {
    isMoving: () => moving, getCenter: () => ({ lng, lat: 35 }), getZoom: () => 4,
    dragPan: { isActive: () => false }, boxZoom: { isActive: () => false }, touchZoomRotate: { isActive: () => false },
    getCanvas: () => canvas, getPixelRatio: () => ratio, areTilesLoaded: () => true, triggerRepaint: vi.fn(),
    on: (event: string, handler: () => void) => {
      const listeners = handlers.get(event) ?? new Set();
      listeners.add(handler); handlers.set(event, listeners);
    },
    off: (event: string, handler: () => void) => handlers.get(event)?.delete(handler),
    jumpTo: (options: { center: { lng: number } }) => {
      lng = options.center.lng; emit("movestart"); emit("move"); emit("moveend");
    },
    setPixelRatio: (value: number) => {
      if (moving) throw new Error("Resize interrupted movement");
      writes.push(value); ratio = value;
      canvas.width = 400 * ratio; canvas.height = 320 * ratio;
      emit("movestart"); emit("move"); emit("resize"); emit("moveend");
    },
  } as unknown as MapLibreMap;
  const overlay = { getCanvas: () => canvas, setProps: vi.fn() } as unknown as MapLibreOverlay;
  const settled = vi.fn();
  const unlink = linkCamera(map, settled, () => {
    if (normal !== ratio) map.setPixelRatio(normal);
  });
  return {
    writes, unlink, emit, map, overlay, settled,
    changeProfile: (value: number) => { normal = value; refreshCameraDensity(map); },
    drag: () => { moving = true; for (let i = 0; i < 10; i++) { lng++; emit("move"); } },
    settle: () => { moving = false; emit("moveend"); },
  };
}

it.each([false, true])("waits for linked movement, then protects capture through another drag (high DPI=%s)", async (highDpi) => {
  const driver = linkedPanel(), follower = linkedPanel();
  let frame = (): void => undefined;
  vi.stubGlobal("requestAnimationFrame", (next: () => void) => { frame = next; return 1; });
  const abort = new AbortController();
  try {
    driver.drag();
    const job = captureMapFrame(follower.map, follower.overlay, () => true, () => () => undefined, abort.signal,
      highDpi ? { width: 1200, height: 960 } : undefined);
    frame(); follower.emit("render");
    expect(follower.writes).toEqual([]);
    driver.settle(); frame();
    const expected = highDpi ? [3] : [];
    expect(follower.writes).toEqual(expected);
    driver.drag(); follower.emit("render");
    follower.changeProfile(1.25);
    driver.settle();
    expect(follower.writes).toEqual(expected);
    follower.emit("render");
    const result = await job;
    expect([result.width, result.height]).toEqual(highDpi ? [1200, 960] : [600, 480]);
    expect(follower.writes).toEqual([...expected, 1.25]);
    expect(follower.settled).toHaveBeenCalledTimes(2);
    expect(driver.writes).toEqual([]);
  } finally { abort.abort(); driver.unlink(); follower.unlink(); }
});

it("reuses a matching export density without resizing or settling labels", async () => {
  const panel = linkedPanel();
  try {
    const job = captureMapFrame(panel.map, panel.overlay, () => true, () => () => undefined, new AbortController().signal, { width: 600, height: 480 });
    panel.emit("render");
    expect((await job).width).toBe(600);
    expect(panel.writes).toEqual([]);
    expect(panel.settled).not.toHaveBeenCalled();
  } finally { panel.unlink(); }
});

it("aborts before the first available capture frame without reserving or resizing a follower", async () => {
  const driver = linkedPanel(), follower = linkedPanel(), abort = new AbortController();
  try {
    driver.drag();
    const job = captureMapFrame(follower.map, follower.overlay, () => true, () => () => undefined, abort.signal, { width: 1200, height: 960 });
    abort.abort();
    await expect(job).rejects.toMatchObject({ name: "AbortError" });
    driver.settle(); driver.drag(); driver.settle();
    expect(follower.writes).toEqual([]);
  } finally { driver.unlink(); follower.unlink(); }
});

it("defers cancelled export restoration until the active gesture finishes", async () => {
  const panel = linkedPanel(), abort = new AbortController();
  try {
    const job = captureMapFrame(panel.map, panel.overlay, () => false, () => () => undefined, abort.signal, { width: 1200, height: 960 });
    panel.drag(); abort.abort();
    await expect(job).rejects.toMatchObject({ name: "AbortError" });
    expect(panel.writes).toEqual([3]);
    panel.settle();
    expect(panel.writes).toEqual([3, 1.5]);
  } finally { panel.unlink(); }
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
