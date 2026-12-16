const MAX_SUM = 255 * 3;

export interface PaletteMatcher {
  len: number;
  r: Int16Array;
  g: Int16Array;
  b: Int16Array;
  sum: Int16Array;
  origIndex: Uint8Array;
  sumStart: Uint8Array;
}

export function buildPaletteMatcher(palette: readonly (readonly number[])[]): PaletteMatcher {
  const len = palette.length;
  const order = new Uint8Array(len);
  const sums = new Int16Array(len);
  for (let i = 0; i < len; i++) {
    order[i] = i;
    const entry = palette[i];
    sums[i] = (entry?.[0] ?? 0) + (entry?.[1] ?? 0) + (entry?.[2] ?? 0);
  }
  order.sort((a, b) => ((sums[a] ?? 0) - (sums[b] ?? 0)) || (a - b));

  const r = new Int16Array(len);
  const g = new Int16Array(len);
  const b = new Int16Array(len);
  const sum = new Int16Array(len);
  for (let i = 0; i < len; i++) {
    const orig = order[i] ?? 0;
    const entry = palette[orig];
    const cr = entry?.[0] ?? 0;
    const cg = entry?.[1] ?? 0;
    const cb = entry?.[2] ?? 0;
    r[i] = cr;
    g[i] = cg;
    b[i] = cb;
    sum[i] = cr + cg + cb;
  }

  // First sorted index whose sum is >= s (clamped to len - 1).
  const sumStart = new Uint8Array(MAX_SUM + 1);
  let cursor = 0;
  for (let s = 0; s <= MAX_SUM; s++) {
    while (cursor < len - 1 && (sum[cursor] ?? 0) < s) cursor++;
    sumStart[s] = cursor;
  }

  return { len, r, g, b, sum, origIndex: order, sumStart };
}

/**
 * Exact nearest RGB palette index with lowest-original-index tie breaking.
 * Uses Cauchy-Schwarz pruning on channel sum: (dr + dg + db)^2 <= 3 * (dr^2 + dg^2 + db^2).
 */
export function nearestPaletteIndex(r: number, g: number, b: number, matcher: PaletteMatcher): number {
  const { len, r: palR, g: palG, b: palB, sum: palSum, origIndex, sumStart } = matcher;
  const targetSum = r + g + b;
  const start = sumStart[targetSum] ?? 0;

  const dr0 = (palR[start] ?? 0) - r;
  const dg0 = (palG[start] ?? 0) - g;
  const db0 = (palB[start] ?? 0) - b;
  let bestDist = dr0 * dr0 + dg0 * dg0 + db0 * db0;
  let best = origIndex[start] ?? 0;
  if (bestDist === 0) return best;

  let bound3 = bestDist * 3;

  for (let hi = start + 1; hi < len; hi++) {
    const ds = (palSum[hi] ?? 0) - targetSum;
    if (ds * ds > bound3) break;
    const dr = (palR[hi] ?? 0) - r;
    const dg = (palG[hi] ?? 0) - g;
    const db = (palB[hi] ?? 0) - b;
    const dist = dr * dr + dg * dg + db * db;
    if (dist < bestDist) {
      bestDist = dist;
      best = origIndex[hi] ?? 0;
      if (dist === 0) return best;
      bound3 = dist * 3;
    } else if (dist === bestDist) {
      const orig = origIndex[hi] ?? 0;
      if (orig < best) best = orig;
    }
  }

  for (let lo = start - 1; lo >= 0; lo--) {
    const ds = targetSum - (palSum[lo] ?? 0);
    if (ds * ds > bound3) break;
    const dr = (palR[lo] ?? 0) - r;
    const dg = (palG[lo] ?? 0) - g;
    const db = (palB[lo] ?? 0) - b;
    const dist = dr * dr + dg * dg + db * db;
    if (dist < bestDist) {
      bestDist = dist;
      best = origIndex[lo] ?? 0;
      if (dist === 0) return best;
      bound3 = dist * 3;
    } else if (dist === bestDist) {
      const orig = origIndex[lo] ?? 0;
      if (orig < best) best = orig;
    }
  }

  return best;
}
