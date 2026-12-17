// Label declutter (DESIGN-frontend F5). Pure: project the items, keep those
// inside the viewport, and keep each one at least a cell from every label kept
// before it, in priority order. A distance, not cell membership: two points a
// few pixels apart on either side of a cell edge would both be labelled.
// Stations go selected first, then by id, so labels do not jitter between
// moves; place names go in the order the backend gives (major cities, then
// towns largest first). Runs once per gesture, on moveend.

import type { Station } from "../../types/contracts";

/** Screen position in CSS pixels, relative to the map container. */
export interface ScreenPoint {
  x: number;
  y: number;
}

export interface Viewport {
  width: number;
  height: number;
}

export interface DeclutterOptions {
  project: (station: Station) => ScreenPoint;
  viewport: Viewport;
  /** Cell size in CSS pixels. */
  cell: number;
  selectedId: string | null;
}

function byPriority(selectedId: string | null): (a: Station, b: Station) => number {
  return (a, b) => {
    if (a.id === selectedId) {
      return b.id === selectedId ? 0 : -1;
    }
    if (b.id === selectedId) {
      return 1;
    }
    if (a.id === b.id) {
      return 0;
    }
    return a.id < b.id ? -1 : 1;
  };
}

/** Whether two screen points are less than `distance` apart on both axes. */
export function near(a: ScreenPoint, b: ScreenPoint, distance: number): boolean {
  return Math.abs(a.x - b.x) < distance && Math.abs(a.y - b.y) < distance;
}

const MAX_FLAT_GRID_CELLS = 262_144;

/**
 * The items, in the given order, inside the viewport and at least `cell` from
 * every item kept before them on one axis or the other. A kept point owns its
 * cell (no other point in it can be that far away), so only the 3 by 3 cells
 * around a candidate need checking. `accept` can check a candidate's full label
 * bounds before it takes a cell.
 */
export function declutterPoints<T>(
  items: readonly T[],
  project: (item: T) => ScreenPoint,
  viewport: Viewport,
  cell: number,
  accept?: (item: T, point: ScreenPoint) => boolean,
): T[] {
  const size = Math.max(1, cell);
  const vpW = viewport.width;
  const vpH = viewport.height;
  if (!(vpW >= 0 && vpH >= 0 && Number.isFinite(vpW) && Number.isFinite(vpH))) {
    return [];
  }

  const cols = Math.floor(vpW / size) + 1;
  const rowsCount = Math.floor(vpH / size) + 1;
  const gridCells = cols * rowsCount;
  const kept: T[] = [];

  if (gridCells <= MAX_FLAT_GRID_CELLS) {
    // 0 means unoccupied; positive entries store 1-based indices into keptX/keptY.
    const grid = new Int32Array(gridCells);
    const keptX: number[] = [];
    const keptY: number[] = [];

    for (let i = 0; i < items.length; i += 1) {
      const item = items[i];
      if (item === undefined) continue;
      const point = project(item);
      const px = point.x;
      const py = point.y;
      if (!(px >= 0 && px <= vpW && py >= 0 && py <= vpH)) {
        continue;
      }

      const gx = Math.floor(px / size);
      const gy = Math.floor(py / size);
      const ownCell = gy * cols + gx;
      const ownIdx = grid[ownCell] ?? 0;
      if (ownIdx !== 0) {
        const ox = keptX[ownIdx - 1] ?? 0;
        const oy = keptY[ownIdx - 1] ?? 0;
        if (Math.abs(ox - px) < size && Math.abs(oy - py) < size) {
          continue;
        }
      }

      const y0 = gy > 0 ? gy - 1 : 0;
      const y1 = gy + 1 < rowsCount ? gy + 1 : rowsCount - 1;
      const x0 = gx > 0 ? gx - 1 : 0;
      const x1 = gx + 1 < cols ? gx + 1 : cols - 1;
      let crowded = false;
      neighbors: for (let ny = y0; ny <= y1; ny += 1) {
        const rowOffset = ny * cols;
        for (let nx = x0; nx <= x1; nx += 1) {
          const idx = grid[rowOffset + nx] ?? 0;
          if (idx === 0) continue;
          const ox = keptX[idx - 1] ?? 0;
          const oy = keptY[idx - 1] ?? 0;
          if (Math.abs(ox - px) < size && Math.abs(oy - py) < size) {
            crowded = true;
            break neighbors;
          }
        }
      }

      if (crowded || accept?.(item, point) === false) {
        continue;
      }
      keptX.push(px);
      keptY.push(py);
      grid[ownCell] = keptX.length;
      kept.push(item);
    }
    return kept;
  }

  // Sparse fallback for unusually dense grids (> 262,144 cells).
  const cells = new Map<number, ScreenPoint>();
  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    if (item === undefined) continue;
    const point = project(item);
    const px = point.x;
    const py = point.y;
    if (!(px >= 0 && px <= vpW && py >= 0 && py <= vpH)) {
      continue;
    }
    const gx = Math.floor(px / size);
    const gy = Math.floor(py / size);
    const ownKey = gy * cols + gx;
    const own = cells.get(ownKey);
    if (own !== undefined && near(own, point, size)) {
      continue;
    }
    const y0 = gy > 0 ? gy - 1 : 0;
    const y1 = gy + 1 < rowsCount ? gy + 1 : rowsCount - 1;
    const x0 = gx > 0 ? gx - 1 : 0;
    const x1 = gx + 1 < cols ? gx + 1 : cols - 1;
    let crowded = false;
    neighbors: for (let ny = y0; ny <= y1; ny += 1) {
      const rowOffset = ny * cols;
      for (let nx = x0; nx <= x1; nx += 1) {
        const owner = cells.get(rowOffset + nx);
        if (owner !== undefined && near(owner, point, size)) {
          crowded = true;
          break neighbors;
        }
      }
    }
    if (crowded || accept?.(item, point) === false) {
      continue;
    }
    cells.set(ownKey, point);
    kept.push(item);
  }
  return kept;
}

export function declutter(stations: readonly Station[], options: DeclutterOptions): Station[] {
  const { project, viewport, cell, selectedId } = options;
  return declutterPoints([...stations].sort(byPriority(selectedId)), project, viewport, cell);
}
