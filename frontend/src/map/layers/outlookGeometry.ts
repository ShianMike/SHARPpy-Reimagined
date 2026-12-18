// Closed outlook paths and interior label candidates. Polygons are even-odd,
// so labels stay out of holes as well as outside concave edges.

export type LonLat = readonly [number, number];
export type Ring = readonly LonLat[];

/** Sorted longitudes where the latitude crosses a ring. Each pair bounds an inside span. */
function crossings(rings: readonly Ring[], lat: number): number[] {
  const out: number[] = [];
  for (let r = 0; r < rings.length; r += 1) {
    const ring = rings[r];
    if (ring === undefined) continue;
    const len = ring.length;
    for (let i = 0; i < len; i += 1) {
      const a = ring[i];
      const b = ring[i + 1 === len ? 0 : i + 1];
      if (a === undefined || b === undefined) continue;
      const sa = a[1] - lat;
      const sb = b[1] - lat;
      if ((sa > 0) !== (sb > 0)) {
        out.push(a[0] + ((b[0] - a[0]) * sa) / (sa - sb));
      }
    }
  }
  return out.sort((x, y) => x - y);
}

function insideSpans(points: readonly number[]): [number, number][] {
  const spans: [number, number][] = [];
  for (let i = 0; i + 1 < points.length; i += 2) {
    spans.push([points[i] ?? 0, points[i + 1] ?? 0]);
  }
  return spans;
}

function latitudeRange(ring: Ring): { south: number; north: number } {
  let south = Infinity;
  let north = -Infinity;
  for (let i = 0; i < ring.length; i += 1) {
    const lat = ring[i]?.[1];
    if (lat === undefined) continue;
    if (lat < south) south = lat;
    if (lat > north) north = lat;
  }
  return { south, north };
}

/** Whether a point is inside the area (even-odd, so a hole is outside). */
export function containsPoint(rings: readonly Ring[], point: LonLat): boolean {
  const lon = point[0];
  const lat = point[1];
  let inside = false;
  for (let r = 0; r < rings.length; r += 1) {
    const ring = rings[r];
    if (ring === undefined) continue;
    const len = ring.length;
    if (len < 2) continue;
    const first = ring[0];
    if (first === undefined) continue;
    let a = first;
    let ay = first[1];
    let aAbove = ay > lat;
    for (let i = 1; i < len; i += 1) {
      const b = ring[i];
      if (b === undefined) continue;
      const by = b[1];
      const bAbove = by > lat;
      if (aAbove !== bAbove) {
        const ax = a[0];
        const bx = b[0];
        if (!(ax > lon && bx > lon)) {
          const sa = ay - lat;
          if (ax + ((bx - ax) * sa) / (sa - (by - lat)) < lon) {
            inside = !inside;
          }
        }
      }
      a = b;
      ay = by;
      aAbove = bAbove;
    }
    const by = first[1];
    if (aAbove !== (by > lat)) {
      const ax = a[0];
      const bx = first[0];
      if (!(ax > lon && bx > lon)) {
        const sa = ay - lat;
        if (ax + ((bx - ax) * sa) / (sa - (by - lat)) < lon) {
          inside = !inside;
        }
      }
    }
  }
  return inside;
}

/** Each ring as a closed path, for an outline PathLayer. */
export function closedPaths(rings: readonly Ring[]): LonLat[][] {
  return rings.filter((ring) => ring.length > 1).map((ring) => [...ring, ring[0] ?? [0, 0]]);
}

/**
 * A point inside the area for its label: the middle of the widest inside span
 * of a horizontal line through its box, which is inside even
 * for a concave area or one with holes. The first vertex if the area is degenerate.
 */
export function labelPoint(rings: readonly Ring[], fraction = 0.5): LonLat {
  const outer = rings[0] ?? [];
  if (outer.length < 3) {
    return outer[0] ?? [0, 0];
  }
  const { south, north } = latitudeRange(outer);
  const lat = south + (north - south) * fraction;
  const xs = crossings(rings, lat);
  let bestLeft = 0;
  let bestRight = 0;
  let bestWidth = -1;
  for (let i = 0; i + 1 < xs.length; i += 2) {
    const left = xs[i] ?? 0;
    const right = xs[i + 1] ?? 0;
    const width = right - left;
    if (bestWidth < 0 || width > bestWidth) {
      bestWidth = width;
      bestLeft = left;
      bestRight = right;
    }
  }
  return bestWidth < 0 ? (outer[0] ?? [0, 0]) : [(bestLeft + bestRight) / 2, lat];
}

/** Keep a lower risk's label inside its visible band when higher risks overlap it. */
export function bandLabelPoints(rings: readonly Ring[], higher: readonly (readonly Ring[])[], fractions: readonly number[]): LonLat[] {
  const outer = rings[0];
  if (outer === undefined || outer.length < 3) return [];
  if (higher.length === 0) return fractions.map((fraction) => labelPoint(rings, fraction));
  const { south, north } = latitudeRange(outer);
  const out: LonLat[] = [];
  for (let f = 0; f < fractions.length; f += 1) {
    const fraction = fractions[f] ?? 0;
    const lat = south + (north - south) * fraction;
    let spans = insideSpans(crossings(rings, lat));
    for (let h = 0; h < higher.length && spans.length > 0; h += 1) {
      const poly = higher[h];
      if (poly === undefined) continue;
      const cuts = crossings(poly, lat);
      for (let c = 0; c + 1 < cuts.length && spans.length > 0; c += 2) {
        const from = cuts[c] ?? 0;
        const to = cuts[c + 1] ?? 0;
        const next: [number, number][] = [];
        for (let s = 0; s < spans.length; s += 1) {
          const span = spans[s];
          if (span === undefined) continue;
          const left = span[0];
          const right = span[1];
          if (from >= right || to <= left) {
            next.push(span);
          } else {
            if (left < from) next.push([left, from]);
            if (right > to) next.push([to, right]);
          }
        }
        spans = next;
      }
    }
    spans.sort(([a, b], [c, d]) => (d - c) - (b - a));
    for (let s = 0; s < spans.length; s += 1) {
      const span = spans[s];
      if (span !== undefined) out.push([(span[0] + span[1]) / 2, lat]);
    }
  }
  return out;
}
