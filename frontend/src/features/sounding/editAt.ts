import type { SoundingView, ViewRequest } from "../../types/soundingView";
import { replaceValues } from "./viewHistory";

/** Interpret a release in the displayed plot's coordinates. Classic uses the native widget transform. */
export function editAt(view: SoundingView | undefined, request: ViewRequest, drag: NonNullable<ViewRequest["drag"]>): ViewRequest {
  if (!view?.beta) return { ...request, drag };
  const point = view.points.find(p => p.id === drag.target);
  if (!point) throw new Error("This point is unavailable for editing.");
  const index = Number(point.id.split(":")[1]);
  const level = view.inspection.levels.find(l => l.index === index);
  const dx = drag.x - point.x, dy = drag.y - point.y;
  const { degreesPerX, knotsPerX, knotsPerY } = view.beta;
  const changes: Record<string, number> = {};
  for (const { key, value, min, max } of point.values) {
    const change = key === "u" ? dx * knotsPerX : key === "v" ? dy * knotsPerY : dx * degreesPerX;
    const floor = key === "tmpc" ? level?.dwpc ?? min : min;
    const limit = key === "dwpc" ? level?.tmpc ?? max : max;
    changes[key] = Math.min(limit, Math.max(floor, Number(Math.min(max, Math.max(min, value + change)).toFixed(2))));
  }
  return { ...request, edits: replaceValues(request.edits, index, changes) };
}
