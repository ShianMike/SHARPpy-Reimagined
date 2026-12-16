import { quantize } from "gifenc";
import { IS_LITTLE_ENDIAN, mapDeltaFrame, mapFirstFrame, type DirtyRect } from "./gifFrameMap";
import { ByteStream, GifLzwEncoder, writeGifHeader } from "./gifLzw";
import { buildPaletteMatcher, type PaletteMatcher } from "./gifPalette";

export interface GifFrame {
  rgba: ArrayBuffer;
  width: number;
  height: number;
  delay: number;
  paletteSample?: Uint8Array;
}

export type GifReply = { bytes: Uint8Array<ArrayBuffer> } | { error: string };

const MAX_OPAQUE_COLORS = 127;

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
