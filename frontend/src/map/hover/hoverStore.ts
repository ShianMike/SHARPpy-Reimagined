// Transient map readouts and the clicked popup have separate lifetimes.
// Pointer moves only update the readouts. Dragging clears those readouts
// without discarding an open popup. Positions are viewport CSS pixels.

import { create } from "zustand";
import { subscribeWithSelector } from "zustand/middleware";
import type { ReportPoint } from "../../types/map";
import type { SceneData } from "../layers/registry";
import type { SpotterPosition } from "../../types/spotters";
import type { SurfacePlot } from "../../types/surface";

export interface HoveredStation {
  stationId: string;
  /** Pointer position in viewport CSS pixels. */
  x: number;
  y: number;
}

/** An SPC or WPC outlook area under the pointer. */
export interface HoveredOutlook {
  label: string;
  description: string;
  /** The provider's title and validity. */
  title: string;
  subtitle: string;
  x: number;
  y: number;
}

/** A click opens just one map popup, independent of later pointer movement. */
export type MapSelection =
  | { kind: "alert"; panel: number; id: string; point: readonly [number, number] | null }
  | { kind: "spotter"; panel: number; position: SpotterPosition }
  | { kind: "storm"; panel: number; report: ReportPoint }
  | { kind: "surface"; panel: number; plot: SurfacePlot };

/** Where the pointer is on a panel's map, for that panel's field readout. */
export interface PointerPosition {
  panel: number;
  longitude: number;
  latitude: number;
  /** CSS pixels relative to this panel. */
  x: number;
  y: number;
}

export interface HoverState {
  inspecting: boolean;
  setInspecting: (inspecting: boolean) => void;
  hovered: HoveredStation | null;
  outlook: HoveredOutlook | null;
  pinned: MapSelection | null;
  pin: (pinned: MapSelection | null) => void;
  pointer: PointerPosition | null;
  setHovered: (hovered: HoveredStation | null) => void;
  setOutlook: (outlook: HoveredOutlook | null) => void;
  setPointer: (pointer: PointerPosition | null) => void;
  /** Keep the clicked popup when leaving the canvas or moving the map. */
  clear: (keepPinned?: boolean) => void;
}

const sameStation = (a: HoveredStation | null, b: HoveredStation | null): boolean =>
  a === b || (a !== null && b !== null && a.stationId === b.stationId && a.x === b.x && a.y === b.y);

export const useHoverStore = create<HoverState>()(
  subscribeWithSelector((set, get) => ({
    inspecting: true,
    setInspecting: (inspecting) => {
      set({ inspecting, hovered: null, outlook: null, pointer: null });
    },
    hovered: null,
    outlook: null,
    pinned: null,
    pin: (pinned) => { set({ pinned, hovered: null, outlook: null, pointer: null }); },
    pointer: null,
    setHovered: (hovered) => {
      if (!sameStation(get().hovered, hovered)) {
        set({ hovered });
      }
    },
    setOutlook: (outlook) => {
      const current = get().outlook;
      if (current !== outlook && !(current === null && outlook === null)) {
        set({ outlook });
      }
    },
    setPointer: (pointer) => {
      const current = get().pointer;
      if (
        current === pointer ||
        (current !== null &&
          pointer !== null &&
          current.panel === pointer.panel &&
          current.longitude === pointer.longitude &&
          current.latitude === pointer.latitude &&
          current.x === pointer.x &&
          current.y === pointer.y)
      ) {
        return;
      }
      set({ pointer });
    },
    clear: (keepPinned = false) => {
      const { hovered, outlook, pointer, pinned } = get();
      if (hovered === null && outlook === null && pointer === null && (keepPinned || pinned === null)) return;
      set({ hovered: null, outlook: null, pointer: null, pinned: keepPinned ? pinned : null });
    },
  })),
);

/** A refreshed panel may no longer contain the clicked observation. */
export function clearRemovedMarker(panel: number, patch: Partial<SceneData>): void {
  const { pinned } = useHoverStore.getState();
  if (pinned?.panel !== panel) return;
  if (pinned.kind === "spotter" && patch.spotterPositions !== undefined) {
    const { longitude, latitude, updatedAt, chaseCam, displayName } = pinned.position;
    if (patch.spotterPositions?.some((p) => p.longitude === longitude && p.latitude === latitude
      && p.updatedAt === updatedAt && p.chaseCam === chaseCam && p.displayName === displayName)) return;
  } else if (pinned.kind === "storm" && patch.reports !== undefined) {
    const { longitude, latitude, valid, label, description } = pinned.report;
    if (patch.reports?.some((r) => r.longitude === longitude && r.latitude === latitude
      && r.valid === valid && r.label === label && r.description === description)) return;
  } else if (pinned.kind === "surface" && patch.surfacePlots !== undefined) {
    const { id, valid, description, rawMetar } = pinned.plot;
    if (patch.surfacePlots?.some((p) => p.id === id && p.valid === valid && p.description === description && p.rawMetar === rawMetar)) return;
  } else return;
  useHoverStore.setState({ pinned: null });
}
