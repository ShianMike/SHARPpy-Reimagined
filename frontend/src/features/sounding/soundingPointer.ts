import type { PointerEvent } from "react";
import type { SoundingView, ViewPoint } from "../../types/soundingView";

export function dragPoint(event: PointerEvent<HTMLDivElement>) {
  const rect = event.currentTarget.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return null;
  return {
    x: Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width)),
    y: Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height)),
  };
}

export function nearestEditPoint(
  points: readonly ViewPoint[],
  rect: DOMRect,
  event: PointerEvent<HTMLDivElement>,
  insideLocator: (x: number, y: number) => boolean,
): string | null {
  let nearest = null;
  let distance = 16;
  for (const point of points) {
    if (insideLocator(point.x, point.y)) continue;
    const pixels = Math.hypot(point.x * rect.width + rect.left - event.clientX, point.y * rect.height + rect.top - event.clientY);
    if (pixels < distance) {
      nearest = point.id;
      distance = pixels;
    }
  }
  return nearest;
}

export function inspectionHit({ bounds, levels }: SoundingView["inspection"], x: number, y: number, rect: DOMRect) {
  const skew = x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom;
  const nearest = levels.reduce((best, level, index) => {
    const distance = skew ? Math.abs(level.y - y) : level.hodograph === null ? Infinity
      : Math.hypot((level.hodograph.x - x) * rect.width, (level.hodograph.y - y) * rect.height);
    return distance < best.distance ? { index, distance } : best;
  }, { index: -1, distance: skew ? Infinity : 18 });
  return nearest.index < 0 ? null : { index: nearest.index, chart: skew ? "skew" : "hodograph" } as const;
}
