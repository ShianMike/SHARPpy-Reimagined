import type { ByteStream, GifFrameWrite } from "./gifStream";
import {
  CLEAR_CHECK_INTERVAL,
  CLEAR_RATIO_HYSTERESIS,
  HASH_MASK,
  HASH_SHIFT,
  LzwTables,
  MAX_CODES,
} from "./gifLzwTables";
import { encodeTransparent } from "./gifLzwTransparent";

export { ByteStream, writeGifHeader, type GifFrameWrite } from "./gifStream";

/** Stateful GIF89a LZW encoder reusing dictionary storage across frames. */
export class GifLzwEncoder {
  private readonly tables = new LzwTables();

  writeFrame(out: ByteStream, frame: GifFrameWrite): void {
    const {
      left, top, width, height, delay, transparent, transparentIndex, minCodeSize,
      indices, unchanged,
    } = frame;

    out.writeByte(0x21); out.writeByte(0xf9); out.writeByte(4);
    out.writeByte((1 << 2) | (transparent ? 1 : 0));
    out.writeUint16(Math.max(0, Math.min(0xffff, Math.round(delay / 10))));
    out.writeByte(transparent ? transparentIndex : 0); out.writeByte(0);

    out.writeByte(0x2c);
    out.writeUint16(left); out.writeUint16(top);
    out.writeUint16(width); out.writeUint16(height);
    out.writeByte(0);
    out.writeByte(minCodeSize);

    const len = width * height;
    if (transparent && unchanged !== null) {
      encodeTransparent(this.tables, out, indices, unchanged, len, minCodeSize, transparentIndex);
    } else {
      this.encodeOpaque(out, indices, len, minCodeSize);
    }
  }

  private encodeOpaque(
    out: ByteStream,
    indices: Uint8Array,
    len: number,
    minCodeSize: number,
  ): void {
    const maxCodes = MAX_CODES;
    const hashMask = HASH_MASK;
    const hashShift = HASH_SHIFT;
    const clearCheckInterval = CLEAR_CHECK_INTERVAL;
    const clearRatioHysteresis = CLEAR_RATIO_HYSTERESIS;
    const clearCode = 1 << minCodeSize;
    const eoiCode = clearCode + 1;
    const initialNextCode = eoiCode + 1;
    const initialCodeBits = minCodeSize + 1;
    const initialMaxCode = (1 << initialCodeBits) - 1;
    const rootLimit = clearCode < 128 ? clearCode : 128;

    let nextCode = initialNextCode;
    let codeBits = initialCodeBits;
    let maxCode = initialMaxCode;

    const { tables } = this;
    const { rootPairs, dictionary, usedSlots, hasHashChild, block } = tables;
    tables.clear(false);
    let used = 0;

    let bitBuf = clearCode;
    let bitCount = codeBits;
    let blockLen = 0;
    while (bitCount >= 8) {
      block[blockLen++] = bitBuf & 0xff;
      bitBuf >>>= 8;
      bitCount -= 8;
    }

    let full = false;
    let codesSinceCheck = 0;
    let pixelsSinceCheck = 0;
    let bestRatio = 0;

    let pos = 0;
    let prevCode = -1;

    while (pos < len) {
      const firstSym = indices[pos] ?? 0;
      let cur = firstSym;
      let p = pos + 1;

      if (p < len) {
        const sym1 = indices[p] ?? 0;
        let probeHash = true;
        if (cur < rootLimit && sym1 < 128) {
          const code = rootPairs[(cur << 7) | sym1] ?? 0;
          if (code !== 0) {
            cur = code;
            p++;
          } else {
            probeHash = false;
          }
        }
        if (probeHash) {
          while (p < len && (hasHashChild[cur] ?? 0) !== 0) {
            const sym = indices[p] ?? 0;
            const key = (sym << 12) | cur;
            let slot = Math.imul(key, 0x9e3779b1) >>> hashShift;
            let found = -1;
            for (;;) {
              const entry = dictionary[slot] ?? 0;
              if (entry === 0) break;
              if ((entry >>> 12) === key) {
                found = entry & 0xfff;
                break;
              }
              slot = (slot + 1) & hashMask;
            }
            if (found === -1) break;
            cur = found;
            p++;
          }
        }
      }

      if (prevCode !== -1 && !full) {
        const codeToAdd = nextCode++;
        if (prevCode < rootLimit && firstSym < 128) {
          const pairIdx = (prevCode << 7) | firstSym;
          if ((rootPairs[pairIdx] ?? 0) === 0) {
            rootPairs[pairIdx] = codeToAdd;
          }
        } else {
          const key = (firstSym << 12) | prevCode;
          let slot = Math.imul(key, 0x9e3779b1) >>> hashShift;
          for (;;) {
            const entry = dictionary[slot] ?? 0;
            if (entry === 0) {
              dictionary[slot] = (key << 12) | codeToAdd;
              usedSlots[used++] = slot;
              hasHashChild[prevCode] = 1;
              break;
            }
            if ((entry >>> 12) === key) break;
            slot = (slot + 1) & hashMask;
          }
        }
      }

      bitBuf |= cur << bitCount;
      bitCount += codeBits;
      if (blockLen < 253) {
        if (bitCount >= 8) {
          block[blockLen++] = bitBuf & 0xff;
          bitBuf >>>= 8;
          bitCount -= 8;
          if (bitCount >= 8) {
            block[blockLen++] = bitBuf & 0xff;
            bitBuf >>>= 8;
            bitCount -= 8;
          }
        }
      } else {
        while (bitCount >= 8) {
          block[blockLen++] = bitBuf & 0xff;
          bitBuf >>>= 8;
          bitCount -= 8;
          if (blockLen === 255) {
            out.writeSubBlock(block, 255);
            blockLen = 0;
          }
        }
      }
      if (nextCode > maxCode && codeBits < 12) {
        codeBits++;
        maxCode = (1 << codeBits) - 1;
      }

      const consumed = p - pos;
      pos = p;
      prevCode = cur;

      if (pos < len) {
        if (!full) {
          if (nextCode >= maxCodes) {
            full = true;
            codesSinceCheck = 0;
            pixelsSinceCheck = 0;
            bestRatio = 0;
          }
        } else if (++codesSinceCheck >= clearCheckInterval) {
          const ratio = (pixelsSinceCheck + consumed) / codesSinceCheck;
          if (ratio > bestRatio) {
            bestRatio = ratio;
          } else if (ratio < bestRatio * clearRatioHysteresis) {
            bitBuf |= clearCode << bitCount;
            bitCount += codeBits;
            while (bitCount >= 8) {
              block[blockLen++] = bitBuf & 0xff;
              bitBuf >>>= 8;
              bitCount -= 8;
              if (blockLen === 255) {
                out.writeSubBlock(block, 255);
                blockLen = 0;
              }
            }
            tables.usedCount = used;
            tables.clear(false);
            used = 0;
            nextCode = initialNextCode;
            codeBits = initialCodeBits;
            maxCode = initialMaxCode;
            full = false;
            bestRatio = 0;
            prevCode = -1;
          }
          codesSinceCheck = 0;
          pixelsSinceCheck = 0;
        } else {
          pixelsSinceCheck += consumed;
        }
      }
    }

    tables.usedCount = used;

    bitBuf |= eoiCode << bitCount;
    bitCount += codeBits;
    while (bitCount >= 8) {
      block[blockLen++] = bitBuf & 0xff;
      bitBuf >>>= 8;
      bitCount -= 8;
      if (blockLen === 255) {
        out.writeSubBlock(block, 255);
        blockLen = 0;
      }
    }
    if (bitCount > 0) {
      block[blockLen++] = bitBuf & 0xff;
      if (blockLen === 255) {
        out.writeSubBlock(block, 255);
        blockLen = 0;
      }
    }
    out.writeSubBlock(block, blockLen);
    out.writeByte(0);
  }
}
