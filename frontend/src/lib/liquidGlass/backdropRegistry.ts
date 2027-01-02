// Registry of live MapLibre and deck.gl backdrop canvases for Liquid Glass capture.

import type { Map as MapLibreMap } from "maplibre-gl";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import { isCameraLinkMoving } from "../../map/runtime/cameraLink";

const PAN_CAPTURE_INTERVAL_MS = 32;
// Only the glass backdrop needs a lower cadence while several WebGL maps move.
const LINKED_CAPTURE_INTERVAL_MS = 64;

export type BackdropLayerKind = "base" | "overlay";

export interface BackdropFrameEvent {
  panel: number;
  kind: BackdropLayerKind;
  canvas: HTMLCanvasElement;
  rect: DOMRect;
  singleInterleaved: boolean;
}

export interface BackdropEntry {
  panel: number;
  map: MapLibreMap;
  overlay: MapLibreOverlay;
}

interface FrameSubscription {
  onFrame: (event: BackdropFrameEvent) => void;
  onTopologyChange: (() => void) | undefined;
}

interface BackdropRecord {
  entry: BackdropEntry;
  dispose: () => void;
  invalidateRects: () => void;
}

// Partial map mocks in unit tests may not implement the evented API surface.
interface OptionalMapEvents {
  on?: (event: string, listener: () => void) => void;
  off?: (event: string, listener: () => void) => void;
  isMoving?: () => boolean;
  triggerRepaint?: () => void;
}

function addResizeInvalidation(map: MapLibreMap, listener: () => void): () => void {
  const events: OptionalMapEvents = map;
  if (typeof events.on === "function") {
    events.on("resize", listener);
  }
  window.addEventListener("resize", listener);
  return () => {
    map.off("resize", listener);
    window.removeEventListener("resize", listener);
  };
}

const records = new Map<number, BackdropRecord>();
const frameSubscriptions = new Set<FrameSubscription>();

function notifyTopology(): void {
  for (const record of records.values()) {
    record.invalidateRects();
  }
  for (const sub of frameSubscriptions) {
    sub.onTopologyChange?.();
  }
}

function emitFrame(event: BackdropFrameEvent): void {
  for (const sub of frameSubscriptions) {
    sub.onFrame(event);
  }
}

/**
 * Registers a panel's MapLibre map and deck.gl overlay for synchronous WebGL
 * backdrop capture inside their respective render callbacks.
 */
export function registerLiquidGlassBackdrop(
  panel: number,
  map: MapLibreMap,
  overlay: MapLibreOverlay,
  onOverlayRender: (listener: () => void) => () => void,
): void {
  const existing = records.get(panel);
  existing?.dispose();
  records.delete(panel);

  let disposed = false;
  let baseContextLost = false;
  let overlayContextLost = false;
  let lastBasePanCaptureMs = 0;
  let lastOverlayPanCaptureMs = 0;
  let baseRect: DOMRect | null = null;
  let baseCanvasW = -1;
  let baseCanvasH = -1;
  let baseCanvasRef: HTMLCanvasElement | null = null;
  let overlayRect: DOMRect | null = null;
  let overlayCanvasRef: HTMLCanvasElement | null = null;
  let overlayListenerCanvas: HTMLCanvasElement | null = null;
  let overlayCanvasW = -1;
  let overlayCanvasH = -1;
  const mapEvents: OptionalMapEvents = map;

  const invalidateRects = (): void => { baseRect = null; overlayRect = null; };
  const onBaseLost = (): void => { baseContextLost = true; invalidateRects(); };
  const onBaseRestored = (): void => { baseContextLost = false; invalidateRects(); };
  const onOverlayLost = (): void => { overlayContextLost = true; overlayRect = null; };
  const onOverlayRestored = (): void => { overlayContextLost = false; overlayRect = null; };
  const setCtxListeners = (el: HTMLCanvasElement, lost: EventListener, restored: EventListener, add: boolean): void => {
    if (add) { el.addEventListener("webglcontextlost", lost); el.addEventListener("webglcontextrestored", restored); }
    else { el.removeEventListener("webglcontextlost", lost); el.removeEventListener("webglcontextrestored", restored); }
  };
  const syncOverlayCanvas = (nextCanvas: HTMLCanvasElement | null): void => {
    if (nextCanvas === overlayListenerCanvas) return;
    if (overlayListenerCanvas !== null && overlayListenerCanvas !== baseCanvasRef) {
      setCtxListeners(overlayListenerCanvas, onOverlayLost, onOverlayRestored, false);
    }
    overlayListenerCanvas = nextCanvas;
    overlayContextLost = false;
    if (nextCanvas !== null && nextCanvas !== baseCanvasRef) {
      setCtxListeners(nextCanvas, onOverlayLost, onOverlayRestored, true);
    }
  };

  const resizeObserver =
    typeof ResizeObserver === "function" ? new ResizeObserver(() => { invalidateRects(); }) : null;

  const captureTime = (last: number): number | null => {
    if (!mapEvents.isMoving?.() && !isCameraLinkMoving()) return 0;
    // All maps in this browser frame should refresh the glass together.
    const time = "timeline" in document ? document.timeline.currentTime : null;
    const now = typeof time === "number" ? time : performance.now();
    const interval = records.size > 1 ? LINKED_CAPTURE_INTERVAL_MS : PAN_CAPTURE_INTERVAL_MS;
    return last !== 0 && now - last < interval ? null : now;
  };

  const handleBaseRender = (): void => {
    if (disposed || baseContextLost || frameSubscriptions.size === 0) {
      return;
    }
    const canvas = map.getCanvas();
    if (canvas.width < 1 || canvas.height < 1) {
      return;
    }
    const time = captureTime(lastBasePanCaptureMs);
    if (time === null) return;
    lastBasePanCaptureMs = time;
    if (baseRect === null || canvas.width !== baseCanvasW || canvas.height !== baseCanvasH) {
      const measured = canvas.getBoundingClientRect();
      if (measured.width < 1 || measured.height < 1) {
        baseRect = null;
        return;
      }
      baseRect = measured;
      baseCanvasW = canvas.width;
      baseCanvasH = canvas.height;
    }
    const rect = baseRect;
    const overlayCanvas = overlay.getCanvas();
    const singleInterleaved = records.size === 1 && (overlayCanvas === null || overlayCanvas === canvas);
    emitFrame({ panel, kind: "base", canvas, rect, singleInterleaved });
  };

  const handleOverlayRender = (): void => {
    if (disposed || frameSubscriptions.size === 0) {
      return;
    }
    const overlayCanvas = overlay.getCanvas();
    const mapCanvas = map.getCanvas();
    if (overlayCanvas === null || overlayCanvas === mapCanvas) {
      return;
    }
    syncOverlayCanvas(overlayCanvas);
    if (overlayContextLost || overlayCanvas.width < 1 || overlayCanvas.height < 1) {
      return;
    }
    const time = captureTime(lastOverlayPanCaptureMs);
    if (time === null) return;
    lastOverlayPanCaptureMs = time;
    if (
      overlayRect === null ||
      overlayCanvas !== overlayCanvasRef ||
      overlayCanvas.width !== overlayCanvasW ||
      overlayCanvas.height !== overlayCanvasH
    ) {
      const measured = overlayCanvas.getBoundingClientRect();
      if (measured.width < 1 || measured.height < 1) {
        overlayRect = null;
        return;
      }
      overlayRect = measured;
      overlayCanvasRef = overlayCanvas;
      overlayCanvasW = overlayCanvas.width;
      overlayCanvasH = overlayCanvas.height;
      resizeObserver?.observe(overlayCanvas);
    }
    const rect = overlayRect;
    emitFrame({ panel, kind: "overlay", canvas: overlayCanvas, rect, singleInterleaved: false });
  };

  const unsubscribeOverlay = onOverlayRender(handleOverlayRender);

  const handleRemove = (): void => {
    dispose();
    if (records.get(panel) === record) {
      records.delete(panel);
      notifyTopology();
    }
  };

  const handleMoveEnd = (): void => {
    // A linked jumpTo emits moveend for every copied frame during a drag.
    if (disposed || (lastBasePanCaptureMs === 0 && lastOverlayPanCaptureMs === 0) || isCameraLinkMoving()) {
      return;
    }
    lastBasePanCaptureMs = 0;
    lastOverlayPanCaptureMs = 0;
    if (typeof mapEvents.triggerRepaint === "function") {
      mapEvents.triggerRepaint();
    }
  };

  const removeResizeInvalidation = addResizeInvalidation(map, invalidateRects);

  const dispose = (): void => {
    if (disposed) {
      return;
    }
    disposed = true;
    map.off("render", handleBaseRender);
    map.off("remove", handleRemove);
    if (baseCanvasRef !== null) {
      setCtxListeners(baseCanvasRef, onBaseLost, onBaseRestored, false);
    }
    syncOverlayCanvas(null);
    if (typeof mapEvents.off === "function") {
      mapEvents.off("moveend", handleMoveEnd);
      mapEvents.off("webglcontextlost", onBaseLost);
      mapEvents.off("webglcontextrestored", onBaseRestored);
    }
    removeResizeInvalidation();
    resizeObserver?.disconnect();
    unsubscribeOverlay();
  };

  const record: BackdropRecord = {
    entry: { panel, map, overlay },
    dispose,
    invalidateRects,
  };

  records.set(panel, record);
  map.on("render", handleBaseRender);
  map.on("remove", handleRemove);
  const mapCanvas = map.getCanvas();
  baseCanvasRef = mapCanvas;
  setCtxListeners(mapCanvas, onBaseLost, onBaseRestored, true);
  syncOverlayCanvas(overlay.getCanvas());
  if (typeof mapEvents.on === "function") {
    mapEvents.on("moveend", handleMoveEnd);
    mapEvents.on("webglcontextlost", onBaseLost);
    mapEvents.on("webglcontextrestored", onBaseRestored);
  }
  if (resizeObserver !== null) {
    resizeObserver.observe(mapCanvas);
    const initialOverlayCanvas = overlay.getCanvas();
    if (initialOverlayCanvas !== null && initialOverlayCanvas !== mapCanvas) {
      resizeObserver.observe(initialOverlayCanvas);
    }
  }
  notifyTopology();
}

/** Subscribes to synchronous backdrop render events and optional panel mount/unmount notifications. */
export function subscribeBackdropFrames(
  onFrame: (event: BackdropFrameEvent) => void,
  onTopologyChange?: () => void,
): () => void {
  const sub: FrameSubscription = { onFrame, onTopologyChange };
  frameSubscriptions.add(sub);
  return () => {
    frameSubscriptions.delete(sub);
  };
}

/** Returns all currently mounted backdrop entries. */
export function getBackdropEntries(): readonly BackdropEntry[] {
  return Array.from(records.values(), (record) => record.entry);
}

/** Detaches all registered backdrops and clears subscribers for unit tests. */
export function clearBackdropRegistryForTest(): void {
  for (const record of records.values()) {
    record.dispose();
  }
  records.clear();
  frameSubscriptions.clear();
}
