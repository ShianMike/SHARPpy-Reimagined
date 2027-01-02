// One camera for every map panel (REQUEST §14): a move on any linked map is
// copied to the others as it happens. The flag stops the copies' own move
// events from echoing back. All panels settle their labels only when the
// originating gesture ends; jumpTo's synthetic moveend is not a finished gesture.

import type { LngLat, Map as MapLibreMap } from "maplibre-gl";

interface LinkedPanel {
  moveEnded: () => void;
  setDensity: (() => void) | undefined;
  capturing: boolean;
  pending: { center: LngLat; zoom: number } | null;
  restoreOnIdle: boolean;
}
const linked = new Map<MapLibreMap, LinkedPanel>();
let copying = false;

export function isCameraLinkMoving(): boolean {
  if (copying) return true;
  for (const map of linked.keys()) {
    if (map.isMoving()) return true;
  }
  return false;
}

// A press can arm a handler before MapLibre reports its first moving frame.
// Both jumpTo and setPixelRatio (via resize) would stop that handler.
function inputActive(map: MapLibreMap): boolean {
  return map.dragPan.isActive() || map.boxZoom.isActive() || map.touchZoomRotate.isActive();
}

export function canCaptureCamera(map: MapLibreMap): boolean {
  const panel = linked.get(map);
  if (!panel) return !map.isMoving();
  return !panel.pending && !panel.restoreOnIdle && !isCameraLinkMoving() && !inputActive(map);
}

/** Both jumps and density changes emit synchronous movement events. */
export function withoutCameraEcho(update: () => void): void {
  const wasCopying = copying;
  copying = true;
  try {
    update();
  } finally {
    copying = wasCopying;
  }
}

export function refreshCameraDensity(map: MapLibreMap): void {
  const panel = linked.get(map);
  if (!panel?.setDensity || panel.capturing) return;
  if (map.isMoving() || inputActive(map)) {
    panel.restoreOnIdle = true;
    return;
  }
  panel.restoreOnIdle = false;
  withoutCameraEcho(panel.setDensity);
}

/** Capture owns the buffer until release. Restore the latest profile/layout, even after an abort. */
export function reserveCaptureDensity(map: MapLibreMap): (() => void) | undefined {
  const panel = linked.get(map);
  if (!panel?.setDensity) return;
  panel.capturing = true;
  return () => {
    panel.capturing = false;
    if (linked.get(map) === panel) refreshCameraDensity(map);
  };
}

function sameCamera(to: MapLibreMap, center: LngLat, zoom: number): boolean {
  const target = to.getCenter();
  return center.lng === target.lng && center.lat === target.lat && zoom === to.getZoom();
}

function finishPanel(panel: LinkedPanel, map: MapLibreMap): void {
  if (map.isMoving() || inputActive(map)) return;
  const pending = panel.pending;
  if (pending) {
    panel.pending = null;
    if (!sameCamera(map, pending.center, pending.zoom)) withoutCameraEcho(() => { map.jumpTo(pending); });
  }
  if (panel.restoreOnIdle) refreshCameraDensity(map);
  panel.moveEnded();
}

/** Links a map; returns the function that unlinks it. */
export function linkCamera(map: MapLibreMap, moveEnded: () => void, setDensity?: () => void): () => void {
  const leader = linked.keys().next().value;
  if (leader !== undefined) {
    const center = leader.getCenter(), zoom = leader.getZoom();
    if (!sameCamera(map, center, zoom)) map.jumpTo({ center, zoom });
  }
  const panel: LinkedPanel = { moveEnded, setDensity, capturing: false, pending: null, restoreOnIdle: false };
  let movedPeers = false;
  const sync = (): void => {
    const center = map.getCenter();
    const zoom = map.getZoom();
    const moving = map.isMoving();
    for (const [other, peer] of linked) {
      if (other === map) continue;
      // A resize on an idle peer must not take over a moving camera.
      if (other.isMoving() || inputActive(other)) {
        if (moving) peer.pending = { center, zoom };
        continue;
      }
      peer.pending = null;
      if (sameCamera(other, center, zoom)) continue;
      other.jumpTo({ center, zoom });
      movedPeers = true;
    }
  };
  const start = (): void => {
    // A new gesture takes over. Late moves from the old driver's inertia
    // stay local until its moveend can safely apply the latest camera.
    if (!copying && map.isMoving()) panel.pending = null;
  };
  const follow = (): void => {
    if (copying || linked.size < 2 || panel.pending) return;
    withoutCameraEcho(sync);
  };
  const idle = (): void => {
    if (copying) return;
    if (panel.pending) finishPanel(panel, map);
    else if (panel.restoreOnIdle) refreshCameraDensity(map);
  };
  const settle = (): void => {
    if (copying) return;
    // Each container resize emits its own moveend, even for an unchanged camera.
    const drovePeers = movedPeers && !panel.pending;
    movedPeers = false;
    if (drovePeers) linked.forEach(finishPanel);
    else finishPanel(panel, map);
  };
  linked.set(map, panel);
  map.on("movestart", start);
  map.on("move", follow);
  map.on("moveend", settle);
  map.on("idle", idle);
  return () => {
    map.off("movestart", start);
    map.off("move", follow);
    map.off("moveend", settle);
    map.off("idle", idle);
    if (!linked.delete(map)) return;
    // A removed driver will never emit its final moveend.
    if (movedPeers && !panel.pending) linked.forEach(finishPanel);
  };
}
