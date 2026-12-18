import { nearestPaletteIndex, type PaletteMatcher } from "./gifPalette";

export const IS_LITTLE_ENDIAN = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;

export interface DirtyRect {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export function mapFirstFrame(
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

export function mapDeltaFrame(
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
