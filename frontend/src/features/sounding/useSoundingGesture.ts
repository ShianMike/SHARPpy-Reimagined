import { useCallback, useRef, useState, type PointerEvent, type RefObject } from "react";
import { useUpdateStore } from "../../stores/updateStore";
import type { SoundingView, ViewRequest } from "../../types/soundingView";
import { editAt } from "./editAt";
import { dragPoint, inspectionHit, nearestEditPoint } from "./soundingPointer";
import type { ZoomAnchor } from "./useSoundingZoom";

type Point = { x: number; y: number };
type Finger = Point & { pointer: number };
interface Gesture {
  start: Finger;
  first: Finger;
  scroll: Point;
  moved: boolean;
  touch: boolean;
  id: string | null;
  request: ViewRequest;
  view: SoundingView | undefined;
  pinch?: { second: Finger; distance: number; scale: number; focus: Point };
}

const position = (event: PointerEvent): Finger => ({ pointer: event.pointerId, x: event.clientX, y: event.clientY });
const distance = (a: Point, b: Point): number => Math.hypot(a.x - b.x, a.y - b.y);

export function useSoundingGesture({
  viewport, data, view, request, editing, unavailable, insideLocator, select, edit, inspect, clear, scale, zoomTo, panTo,
}: {
  viewport: RefObject<HTMLDivElement | null>;
  data: SoundingView | undefined;
  view: SoundingView | undefined;
  request: ViewRequest;
  editing: boolean;
  unavailable: boolean;
  insideLocator: (x: number, y: number) => boolean;
  select: (id: string) => void;
  edit: (request: ViewRequest) => void;
  inspect: (index: number, position: Point, chart: "skew" | "hodograph") => void;
  clear: () => void;
  scale: number;
  zoomTo: (scale: number, anchor: ZoomAnchor) => void;
  panTo: (x: number, y: number) => void;
}) {
  const gesture = useRef<Gesture | null>(null);
  const [preview, setPreview] = useState<(Point & { id: string }) | null>(null);
  const cancel = useCallback((event?: PointerEvent<HTMLDivElement>): void => {
    const active = gesture.current;
    if (event && active?.start.pointer !== event.pointerId && active?.pinch?.second.pointer !== event.pointerId) return;
    gesture.current = null;
    setPreview(null);
  }, []);
  const read = (event: PointerEvent<HTMLDivElement>): void => {
    if (data === undefined || unavailable || editing) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const x = (event.clientX - rect.left) / rect.width, y = (event.clientY - rect.top) / rect.height;
    const hit = insideLocator(x, y) ? null : inspectionHit(data.inspection, x, y, rect);
    if (hit === null) clear();
    else inspect(hit.index, position(event), hit.chart);
  };
  const start = (event: PointerEvent<HTMLDivElement>): void => {
    if (event.button !== 0 || data === undefined || unavailable || viewport.current === null) return;
    const active = gesture.current;
    const rect = event.currentTarget.getBoundingClientRect();
    const finger = position(event);
    if (active !== null) {
      if (!active.touch || event.pointerType !== "touch" || active.pinch || active.first.pointer === finger.pointer) return;
      // A second finger takes over for zoom. Neither release may commit a drag.
      active.id = null;
      setPreview(null);
      const first = active.first;
      active.pinch = { second: finger, scale, distance: Math.max(1, distance(first, finger)),
        focus: { x: ((first.x + finger.x) / 2 - rect.left) / rect.width, y: ((first.y + finger.y) / 2 - rect.top) / rect.height } };
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      return;
    }
    if (insideLocator((finger.x - rect.left) / rect.width, (finger.y - rect.top) / rect.height)) return;
    const touch = event.pointerType === "touch" || event.pointerType === "pen";
    const id = editing ? nearestEditPoint(data.points, rect, event, insideLocator) : null;
    if (editing && id === null && !touch) return;
    if (id !== null) select(id);
    clear();
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    gesture.current = { start: finger, first: finger, id, touch, moved: false, request, view,
      scroll: { x: viewport.current.scrollLeft, y: viewport.current.scrollTop } };
  };
  const move = (event: PointerEvent<HTMLDivElement>): void => {
    const active = gesture.current;
    if (active === null) {
      if (event.buttons === 0 && event.pointerType !== "touch") read(event);
      return;
    }
    if (active.start.pointer === event.pointerId) active.first = position(event);
    else if (active.pinch?.second.pointer === event.pointerId) active.pinch.second = position(event);
    else return;
    if (active.pinch) {
      const { first, pinch } = active;
      zoomTo(pinch.scale * distance(first, pinch.second) / pinch.distance, { ...pinch.focus,
        clientX: (first.x + pinch.second.x) / 2, clientY: (first.y + pinch.second.y) / 2 });
      return;
    }
    if (distance(active.first, active.start) > (active.touch ? 6 : 3)) active.moved = true;
    if (active.touch && !active.moved) return;
    if (active.id === null) {
      panTo(active.scroll.x - event.clientX + active.start.x, active.scroll.y - event.clientY + active.start.y);
    } else {
      if (active.moved) useUpdateStore.getState().noteSoundingWork();
      const point = dragPoint(event);
      if (point !== null) setPreview({ id: active.id, ...point });
    }
  };
  const finish = (event: PointerEvent<HTMLDivElement>): void => {
    const active = gesture.current;
    if (!active || (active.start.pointer !== event.pointerId && active.pinch?.second.pointer !== event.pointerId)) return;
    cancel();
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
    if (active.pinch || unavailable || active.view !== view) return;
    const moved = distance(active.start, position(event)) > (active.touch ? 6 : 3);
    if (active.touch && !moved && !active.moved) read(event);
    if (editing && active.id && moved) {
      const point = dragPoint(event);
      if (point !== null) edit(editAt(active.view, active.request, { target: active.id, ...point }));
    }
  };
  return { gesture, preview, start, move, finish, cancel };
}
