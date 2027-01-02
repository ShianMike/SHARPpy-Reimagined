import type { Map as MapLibreMap } from "maplibre-gl";
import { expect, it, vi } from "vitest";
import { isCameraLinkMoving, linkCamera, refreshCameraDensity } from "./cameraLink";

function mapAt(lng = -97, lat = 35, zoom = 5) {
  const listeners = new Map<string, Set<() => void>>();
  const emit = (event: string) => { listeners.get(event)?.forEach((listener) => { listener(); }); };
  const map = {
    getCenter: () => ({ lng, lat }), getZoom: () => zoom,
    isMoving: vi.fn(() => false),
    dragPan: { isActive: vi.fn(() => false) },
    boxZoom: { isActive: () => false }, touchZoomRotate: { isActive: () => false },
    on: (event: string, listener: () => void) => {
      const set = listeners.get(event) ?? new Set(); set.add(listener); listeners.set(event, set);
    },
    off: (event: string, listener: () => void) => { listeners.get(event)?.delete(listener); },
    jumpTo: vi.fn((options: { center: { lng: number; lat: number }; zoom: number }) => {
      ({ lng, lat } = options.center); zoom = options.zoom;
      emit("move"); emit("moveend");
    }),
  };
  return {
    map: map as unknown as MapLibreMap, jumpTo: map.jumpTo, emit, moving: map.isMoving, pressed: map.dragPan.isActive,
    move: (nextLng: number) => { lng = nextLng; emit("move"); },
  };
}

it.each([1, 2, 4])("synchronizes %i panels but settles their labels once per completed gesture", (count) => {
  const panels = Array.from({ length: count }, () => ({ ...mapAt(), settled: vi.fn() }));
  const settled = panels.map((panel) => panel.settled);
  const unlinks = panels.map((panel) => linkCamera(panel.map, panel.settled));
  try {
    for (const source of panels) {
      panels.forEach((panel) => { panel.jumpTo.mockClear(); });
      settled.forEach((callback) => { callback.mockClear(); });
      source.emit("move"); // A resize or unchanged camera must not stop another panel's animation.
      expect(panels.every((panel) => panel.jumpTo.mock.calls.length === 0)).toBe(true);
      for (let frame = 0; frame < 60; frame++) {
        source.move(-96 + frame / 100);
        expect(panels.every((panel) => panel.map.getCenter().lng === source.map.getCenter().lng)).toBe(true);
      }
      expect(settled.every((callback) => callback.mock.calls.length === 0)).toBe(true);
      source.emit("moveend");
      expect(settled.every((callback) => callback.mock.calls.length === 1)).toBe(true);
    }
  } finally { unlinks.forEach((unlink) => { unlink(); }); }
});

it("settles each resized canvas once without redrawing unchanged neighbors", () => {
  const panels = Array.from({ length: 4 }, () => ({ ...mapAt(), settled: vi.fn() }));
  const unlinks = panels.map((panel) => linkCamera(panel.map, panel.settled));
  try {
    for (const panel of panels) {
      panel.emit("move");
      panel.emit("moveend");
    }
    for (const panel of panels) {
      expect(panel.settled).toHaveBeenCalledOnce();
      expect(panel.jumpTo).not.toHaveBeenCalled();
    }
  } finally { unlinks.forEach((unlink) => { unlink(); }); }
});

it("skips an armed drag and catches up to just the last missed camera when released", () => {
  const active = mapAt(), held = mapAt();
  const settled = vi.fn(), setDensity = vi.fn();
  const first = linkCamera(active.map, vi.fn());
  const second = linkCamera(held.map, settled, setDensity);
  try {
    held.pressed.mockReturnValue(true);
    active.moving.mockReturnValue(true);
    for (let i = 0; i < 12; i++) active.move(-96 + i);
    active.moving.mockReturnValue(false);
    active.emit("moveend");
    held.emit("idle");
    expect(held.jumpTo).not.toHaveBeenCalled();
    expect(setDensity).not.toHaveBeenCalled();
    held.pressed.mockReturnValue(false);
    held.emit("idle"); held.emit("idle");
    expect(held.map.getCenter()).toEqual(active.map.getCenter());
    expect(held.jumpTo).toHaveBeenCalledOnce();
    expect(active.jumpTo).not.toHaveBeenCalled();
    expect(settled).toHaveBeenCalledOnce();
  } finally { first(); second(); }
});

it("does not let a missed copy overwrite the next gesture or resize its driver", () => {
  const old = mapAt(), next = mapAt();
  const setDensity = vi.fn();
  const first = linkCamera(old.map, vi.fn());
  const second = linkCamera(next.map, vi.fn(), setDensity);
  try {
    next.moving.mockReturnValue(true);
    old.moving.mockReturnValue(true); old.move(-95);
    old.moving.mockReturnValue(false); old.emit("moveend");
    refreshCameraDensity(next.map);
    expect(setDensity).not.toHaveBeenCalled();
    next.emit("movestart"); next.move(-88);
    next.moving.mockReturnValue(false);
    next.emit("moveend"); next.emit("idle");
    expect(next.jumpTo).not.toHaveBeenCalled();
    expect(old.map.getCenter().lng).toBe(-88);
    expect(setDensity).toHaveBeenCalledOnce();
  } finally { first(); second(); }
});

it("ignores the old driver's inertia after another panel takes over", () => {
  const old = mapAt(), next = mapAt(), follower = mapAt();
  const settled = vi.fn();
  const first = linkCamera(old.map, vi.fn());
  const second = linkCamera(next.map, vi.fn());
  const third = linkCamera(follower.map, settled);
  try {
    old.moving.mockReturnValue(true);
    old.emit("movestart"); old.move(-95);
    next.moving.mockReturnValue(true);
    next.emit("movestart"); next.move(-84);
    old.move(-94);
    expect(follower.map.getCenter().lng).toBe(-84);
    expect(old.jumpTo).not.toHaveBeenCalled();
    next.moving.mockReturnValue(false);
    next.emit("moveend");
    old.move(-93);
    old.moving.mockReturnValue(false);
    old.emit("moveend");
    expect([old, next, follower].map((p) => p.map.getCenter().lng)).toEqual([-84, -84, -84]);
    expect(settled).toHaveBeenCalledOnce();
  } finally { first(); second(); third(); }
});

it("settles the remaining followers when the driver closes without a moveend", () => {
  const driver = mapAt(), follower = mapAt(), removed = mapAt();
  const settled = vi.fn(), previous = vi.fn();
  const first = linkCamera(driver.map, vi.fn());
  const second = linkCamera(follower.map, settled);
  const third = linkCamera(removed.map, previous);
  try {
    driver.moving.mockReturnValue(true);
    for (let i = 0; i < 12; i++) driver.move(-96 + i);
    expect(isCameraLinkMoving()).toBe(true);
    expect(settled).not.toHaveBeenCalled();
    third(); first();
    driver.move(-55); driver.emit("moveend"); removed.emit("idle");
    expect(follower.map.getCenter().lng).toBe(-85);
    expect(previous).not.toHaveBeenCalled();
    expect(settled).toHaveBeenCalledOnce();
    expect(isCameraLinkMoving()).toBe(false);
  } finally { first(); second(); third(); }
});

it("joins the current camera and releases all synchronization listeners when closed", () => {
  const first = mapAt(); const second = mapAt(0, 0, 1);
  const firstSettled = vi.fn(); const secondSettled = vi.fn();
  const unlinkFirst = linkCamera(first.map, firstSettled);
  const unlinkSecond = linkCamera(second.map, secondSettled);
  try {
    expect(second.map.getCenter()).toEqual(first.map.getCenter());
    expect(second.map.getZoom()).toBe(first.map.getZoom());
    unlinkSecond(); second.jumpTo.mockClear();
    first.move(-90); first.emit("moveend");
    second.move(-80); second.emit("moveend");
    expect(second.jumpTo).not.toHaveBeenCalled();
    expect(first.map.getCenter().lng).toBe(-90);
    expect(firstSettled).toHaveBeenCalledTimes(1);
    expect(secondSettled).not.toHaveBeenCalled();
  } finally { unlinkFirst(); unlinkSecond(); }
});
