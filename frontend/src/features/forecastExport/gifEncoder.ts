import { quantize } from "gifenc";
import { ByteStream, GifLzwEncoder, writeGifHeader } from "./gifLzw";

export interface GifFrame {
  rgba: ArrayBuffer;
  width: number;
  height: number;
  delay: number;
  paletteSample?: Uint8Array;
}

export type GifReply = { bytes: Uint8Array<ArrayBuffer> } | { error: string };

const MAX_OPAQUE_COLORS = 127;
const MAX_SUM = 255 * 3;
const IS_LITTLE_ENDIAN = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;

interface PaletteMatcher {
  len: number;
  r: Int16Array;
  g: Int16Array;
  b: Int16Array;
  sum: Int16Array;
  origIndex: Uint8Array;
  sumStart: Uint8Array;
}

function buildPaletteMatcher(palette: readonly (readonly number[])[]): PaletteMatcher {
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
function nearestPaletteIndex(r: number, g: number, b: number, matcher: PaletteMatcher): number {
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

function mapFirstFrame(
  rgba: ArrayBuffer,
  pixelCount: number,
  displayed: Uint8Array,
  prevRgba32: Int32Array | undefined,
  rgbCache: Int32Array,
  matcher: PaletteMatcher,
): void {
  if (IS_LITTLE_ENDIAN && prevRgba32 !== undefined) {
    const pixels32 = new Int32Array(rgba, 0, pixelCount);
    prevRgba32.set(pixels32);
    for (let p = 0; p < pixelCount; p++) {
      const bgr = (pixels32[p] ?? 0) & 0x00ffffff;
      const slot = (Math.imul(bgr, 0x9e3779b1) >>> 16) & 0xfffe;
      const c0 = rgbCache[slot] ?? -1;
      if (c0 !== -1 && (c0 >>> 8) === bgr) {
        displayed[p] = c0 & 0xff;
      } else {
        const c1 = rgbCache[slot + 1] ?? -1;
        if (c1 !== -1 && (c1 >>> 8) === bgr) {
          displayed[p] = c1 & 0xff;
        } else {
          const index = nearestPaletteIndex(bgr & 255, (bgr >>> 8) & 255, bgr >>> 16, matcher);
          rgbCache[slot + 1] = c0;
          rgbCache[slot] = (bgr << 8) | index;
          displayed[p] = index;
        }
      }
    }
    return;
  }

  const pixels = new DataView(rgba);
  for (let p = 0; p < pixelCount; p++) {
    const rgb = pixels.getUint32(p * 4) >>> 8;
    const slot = (Math.imul(rgb, 0x9e3779b1) >>> 16) & 0xfffe;
    const c0 = rgbCache[slot] ?? -1;
    if (c0 !== -1 && (c0 >>> 8) === rgb) {
      displayed[p] = c0 & 0xff;
    } else {
      const c1 = rgbCache[slot + 1] ?? -1;
      if (c1 !== -1 && (c1 >>> 8) === rgb) {
        displayed[p] = c1 & 0xff;
      } else {
        const index = nearestPaletteIndex(rgb >>> 16, (rgb >>> 8) & 255, rgb & 255, matcher);
        rgbCache[slot + 1] = c0;
        rgbCache[slot] = (rgb << 8) | index;
        displayed[p] = index;
      }
    }
  }
}

interface DirtyRect {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

function resetDirtyUnchanged(unchanged: Uint8Array, width: number, height: number, rect: DirtyRect): void {
  const { minX, minY, maxX, maxY } = rect;
  if (maxX < minX) return;
  if (minX === 0 && minY === 0 && maxX === width - 1 && maxY === height - 1) {
    unchanged.fill(1);
    return;
  }
  const span = maxX - minX + 1;
  for (let y = minY; y <= maxY; y++) {
    const start = y * width + minX;
    unchanged.fill(1, start, start + span);
  }
}

function mapDeltaFrame(
  rgba: ArrayBuffer,
  width: number,
  height: number,
  displayed: Uint8Array,
  unchanged: Uint8Array,
  prevRgba32: Int32Array | undefined,
  rgbCache: Int32Array,
  matcher: PaletteMatcher,
  rect: DirtyRect,
): void {
  const pixelCount = width * height;
  let minX = width;
  let minY = height;
  let maxX = -1;
  let maxY = -1;

  if (IS_LITTLE_ENDIAN && prevRgba32 !== undefined) {
    resetDirtyUnchanged(unchanged, width, height, rect);
    const pixels32 = new Int32Array(rgba, 0, pixelCount);
    const limit4 = width - 3;
    for (let y = 0; y < height; y++) {
      const row = y * width;
      let rowMinX = -1;
      let rowMaxX = -1;
      let x = 0;
      while (x < width) {
        const p = row + x;
        const raw = pixels32[p] ?? 0;
        const prevRaw = prevRgba32[p] ?? 0;
        if (raw === prevRaw) {
          x++;
          while (x < limit4) {
            const q = row + x;
            if ((
              ((pixels32[q] ?? 0) ^ (prevRgba32[q] ?? 0)) |
              ((pixels32[q + 1] ?? 0) ^ (prevRgba32[q + 1] ?? 0)) |
              ((pixels32[q + 2] ?? 0) ^ (prevRgba32[q + 2] ?? 0)) |
              ((pixels32[q + 3] ?? 0) ^ (prevRgba32[q + 3] ?? 0))
            ) !== 0) break;
            x += 4;
          }
          continue;
        }
        prevRgba32[p] = raw;
        const bgr = raw & 0x00ffffff;
        if (bgr !== (prevRaw & 0x00ffffff)) {
          const slot = (Math.imul(bgr, 0x9e3779b1) >>> 16) & 0xfffe;
          const c0 = rgbCache[slot] ?? -1;
          let index: number;
          if (c0 !== -1 && (c0 >>> 8) === bgr) {
            index = c0 & 0xff;
          } else {
            const c1 = rgbCache[slot + 1] ?? -1;
            if (c1 !== -1 && (c1 >>> 8) === bgr) {
              index = c1 & 0xff;
            } else {
              index = nearestPaletteIndex(bgr & 255, (bgr >>> 8) & 255, bgr >>> 16, matcher);
              rgbCache[slot + 1] = c0;
              rgbCache[slot] = (bgr << 8) | index;
            }
          }
          if (index !== (displayed[p] ?? 0)) {
            displayed[p] = index;
            unchanged[p] = 0;
            if (rowMinX === -1) rowMinX = x;
            rowMaxX = x;
          }
        }
        x++;
      }
      if (rowMinX !== -1) {
        if (rowMinX < minX) minX = rowMinX;
        if (rowMaxX > maxX) maxX = rowMaxX;
        if (y < minY) minY = y;
        maxY = y;
      }
    }
  } else {
    const pixels = new DataView(rgba);
    for (let y = 0; y < height; y++) {
      const row = y * width;
      let rowMinX = -1;
      let rowMaxX = -1;
      for (let x = 0; x < width; x++) {
        const p = row + x;
        const rgb = pixels.getUint32(p * 4) >>> 8;
        const slot = (Math.imul(rgb, 0x9e3779b1) >>> 16) & 0xfffe;
        const c0 = rgbCache[slot] ?? -1;
        let index: number;
        if (c0 !== -1 && (c0 >>> 8) === rgb) {
          index = c0 & 0xff;
        } else {
          const c1 = rgbCache[slot + 1] ?? -1;
          if (c1 !== -1 && (c1 >>> 8) === rgb) {
            index = c1 & 0xff;
          } else {
            index = nearestPaletteIndex(rgb >>> 16, (rgb >>> 8) & 255, rgb & 255, matcher);
            rgbCache[slot + 1] = c0;
            rgbCache[slot] = (rgb << 8) | index;
          }
        }
        if (index === (displayed[p] ?? 0)) {
          unchanged[p] = 1;
        } else {
          displayed[p] = index;
          unchanged[p] = 0;
          if (rowMinX === -1) rowMinX = x;
          rowMaxX = x;
        }
      }
      if (rowMinX !== -1) {
        if (rowMinX < minX) minX = rowMinX;
        if (rowMaxX > maxX) maxX = rowMaxX;
        if (y < minY) minY = y;
        maxY = y;
      }
    }
  }
  rect.minX = minX;
  rect.minY = minY;
  rect.maxX = maxX;
  rect.maxY = maxY;
}

/** Quantize to a shared palette, then compress the indexed frames losslessly. */
export function createGifEncoder() {
  const out = new ByteStream(65_536);
  const lzw = new GifLzwEncoder();
  // 2-way set-associative RGB -> palette index cache (32,768 pairs = 256 KiB).
  const rgbCache = new Int32Array(65_536).fill(-1);
  const singleUnchanged = new Uint8Array([1]);
  const singleIndex = new Uint8Array(1);
  const dirtyRect: DirtyRect = { minX: 0, minY: 0, maxX: -1, maxY: -1 };

  let screenWidth = 0, screenHeight = 0, minCodeSize = 2, transparentIndex = 0;
  let matcher: PaletteMatcher | undefined;
  let displayed: Uint8Array | undefined, unchangedBuf: Uint8Array | undefined;
  let prevRgba32: Int32Array | undefined;
  let subIdxBuf: Uint8Array | undefined, subUnchBuf: Uint8Array | undefined;

  return (frame: GifFrame): Uint8Array<ArrayBuffer> => {
    const { width, height, delay } = frame;
    if (width <= 0 || height <= 0) throw new Error("GIF frames must have positive dimensions.");
    const pixelCount = width * height;
    if (frame.rgba.byteLength < pixelCount * 4) throw new Error("GIF frame buffer is smaller than its dimensions.");

    const isFirstFrame = displayed === undefined;
    if (isFirstFrame) {
      screenWidth = width; screenHeight = height;
      const sample = frame.paletteSample ?? new Uint8Array(frame.rgba);
      const quantized = quantize(sample, MAX_OPAQUE_COLORS);
      const palette = quantized.length > 0 ? quantized : [[0, 0, 0]];
      transparentIndex = palette.length;
      singleIndex[0] = transparentIndex;
      const gctBits = Math.max(1, Math.ceil(Math.log2(palette.length + 1)));
      minCodeSize = Math.max(2, gctBits);

      matcher = buildPaletteMatcher(palette);
      displayed = new Uint8Array(pixelCount);
      unchangedBuf = new Uint8Array(pixelCount).fill(1);
      if (IS_LITTLE_ENDIAN) prevRgba32 = new Int32Array(pixelCount);
      writeGifHeader(out, width, height, palette, gctBits);
    } else if (width !== screenWidth || height !== screenHeight) {
      throw new Error("All GIF frames must share the same dimensions.");
    }

    if (!matcher || !displayed || !unchangedBuf) {
      throw new Error("The GIF palette could not be prepared.");
    }

    const sharedFrame = { transparentIndex, minCodeSize, delay };

    if (isFirstFrame) {
      mapFirstFrame(frame.rgba, pixelCount, displayed, prevRgba32, rgbCache, matcher);
      lzw.writeFrame(out, {
        ...sharedFrame, left: 0, top: 0, width, height, transparent: false, indices: displayed, unchanged: null,
      });
    } else {
      mapDeltaFrame(
        frame.rgba, width, height, displayed, unchangedBuf, prevRgba32, rgbCache, matcher, dirtyRect,
      );
      const { minX, minY, maxX, maxY } = dirtyRect;

      if (maxX < minX) {
        lzw.writeFrame(out, {
          ...sharedFrame, left: 0, top: 0, width: 1, height: 1, transparent: true,
          indices: singleIndex, unchanged: singleUnchanged,
        });
      } else {
        const subW = maxX - minX + 1, subH = maxY - minY + 1;
        const fullRect = minX === 0 && minY === 0 && subW === width && subH === height;
        let subIdx = displayed, subUnch = unchangedBuf;

        if (!fullRect) {
          const subLen = subW * subH;
          if (!subIdxBuf || !subUnchBuf || subIdxBuf.length < subLen) {
            subIdxBuf = new Uint8Array(subLen);
            subUnchBuf = new Uint8Array(subLen);
          }
          subIdx = subIdxBuf.subarray(0, subLen);
          subUnch = subUnchBuf.subarray(0, subLen);
          for (let sy = 0; sy < subH; sy++) {
            const srcStart = (minY + sy) * width + minX, dstStart = sy * subW;
            subIdx.set(displayed.subarray(srcStart, srcStart + subW), dstStart);
            subUnch.set(unchangedBuf.subarray(srcStart, srcStart + subW), dstStart);
          }
        }

        lzw.writeFrame(out, {
          ...sharedFrame, left: minX, top: minY, width: subW, height: subH, transparent: true,
          indices: subIdx, unchanged: subUnch,
        });
      }
    }

    const bytes = out.bytes();
    out.reset();
    return bytes;
  };
}
