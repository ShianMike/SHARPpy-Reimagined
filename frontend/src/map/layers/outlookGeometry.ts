// Closed outlook paths and interior label candidates. Polygons are even-odd,
// so labels stay out of holes as well as outside concave edges.

export type LonLat = readonly [number, number];
export type Ring = readonly LonLat[];

/** Sorted longitudes where the latitude crosses a ring. Each pair bounds an inside span. */
function crossings(rings: readonly Ring[], lat: number): number[] {
  const out: number[] = [];
  for (const ring of rings) {
    for (let i = 0; i < ring.length; i++) {
      const a = ring[i], b = ring[i + 1 === ring.length ? 0 : i + 1];
      if (a === undefined || b === undefined) continue;
      const sa = a[1] - lat;
      const sb = b[1] - lat;
      if (sa > 0 !== sb > 0) {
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

function latitudeRange(ring: Ring) {
  let south = Infinity, north = -Infinity;
  for (const point of ring) {
    south = Math.min(south, point[1]);
    north = Math.max(north, point[1]);
  }
  return { south, north };
}

/** Whether a point is inside the area (even-odd, so a hole is outside). */
export function containsPoint(rings: readonly Ring[], point: LonLat): boolean {
  const [lon, lat] = point;
  return crossings(rings, lat).filter((x) => x < lon).length % 2 === 1;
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
  const spans = insideSpans(crossings(rings, lat));
  const widest = spans.reduce<[number, number] | null>((best, span) =>
    best === null || span[1] - span[0] > best[1] - best[0] ? span : best, null);
  return widest === null ? (outer[0] ?? [0, 0]) : [(widest[0] + widest[1]) / 2, lat];
}

/** Keep a lower risk's label inside its visible band when higher risks overlap it. */
export function bandLabelPoints(rings: readonly Ring[], higher: readonly (readonly Ring[])[], fractions: readonly number[]): LonLat[] {
  const outer = rings[0];
  if (outer === undefined || outer.length < 3) return [];
  if (higher.length === 0) return fractions.map((fraction) => labelPoint(rings, fraction));
  const { south, north } = latitudeRange(outer);
  return fractions.flatMap((fraction) => {
    const lat = south + (north - south) * fraction;
    const spansAtLatitude = (polygon: readonly Ring[]) => insideSpans(crossings(polygon, lat));
    let spans = spansAtLatitude(rings);
    for (const [from, to] of higher.flatMap(spansAtLatitude)) {
      spans = spans.flatMap(([left, right]): [number, number][] => {
        if (from >= right || to <= left) return [[left, right]];
        const visible: [number, number][] = [];
        if (left < from) visible.push([left, from]);
        if (right > to) visible.push([to, right]);
        return visible;
      });
    }
    return spans.sort(([a, b], [c, d]) => (d - c) - (b - a)).map(([a, b]): LonLat => [(a + b) / 2, lat]);
  });
}
