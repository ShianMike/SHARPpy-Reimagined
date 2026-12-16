import type { ByteStream } from "./gifStream";
import {
  CLEAR_CHECK_INTERVAL,
  CLEAR_RATIO_HYSTERESIS,
  HASH_MASK,
  HASH_SHIFT,
  type LzwTables,
  MAX_CODES,
} from "./gifLzwTables";

/** Encode a delta GIF frame where unchanged pixels may match either transparentIndex or their actual index. */
export function encodeTransparent(
  tables: LzwTables,
  out: ByteStream,
  indices: Uint8Array,
  unchanged: Uint8Array,
  len: number,
  minCodeSize: number,
  transparentIndex: number,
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

  const { rootPairs, transChild, dictionary, usedSlots, hasHashChild, block } = tables;
  tables.clear(true);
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
    const startUnch = unchanged[pos] === 1;
    const startActual = indices[pos] ?? 0;
    let cur = startUnch ? transparentIndex : startActual;
    let firstSym = cur;
    let p = pos + 1;

    while (p < len) {
      if (unchanged[p] === 1) {
        const tc = transChild[cur] ?? 0;
        if (tc !== 0) {
          cur = tc;
          p++;
          continue;
        }
      }
      const sym = indices[p] ?? 0;
      if (sym === transparentIndex) {
        const tc = transChild[cur] ?? 0;
        if (tc !== 0) {
          cur = tc;
          p++;
          continue;
        }
        break;
      }
      if (cur < rootLimit && sym < 128) {
        const code = rootPairs[(cur << 7) | sym] ?? 0;
        if (code === 0) break;
        cur = code;
        p++;
        continue;
      }
      if ((hasHashChild[cur] ?? 0) === 0) break;
      const key = (sym << 12) | cur;
      let slot = Math.imul(key, 0x9e3779b1) >>> hashShift;
      let found = -1;
      for (;;) {
        const entry = dictionary[slot] ?? 0;
        if (entry === 0) break;
        if ((entry >>> 12) === key) { found = entry & 0xfff; break; }
        slot = (slot + 1) & hashMask;
      }
      if (found === -1) break;
      cur = found;
      p++;
    }

    if (startUnch && p - pos <= 2) {
      let cA = startActual;
      let pA = pos + 1;
      while (pA < len) {
        const sym = indices[pA] ?? 0;
        let found = -1;
        if (sym === transparentIndex) {
          const tc = transChild[cA] ?? 0;
          if (tc !== 0) found = tc;
        } else if (cA < rootLimit && sym < 128) {
          const code = rootPairs[(cA << 7) | sym] ?? 0;
          if (code !== 0) found = code;
        } else if ((hasHashChild[cA] ?? 0) !== 0) {
          const key = (sym << 12) | cA;
          let slot = Math.imul(key, 0x9e3779b1) >>> hashShift;
          for (;;) {
            const entry = dictionary[slot] ?? 0;
            if (entry === 0) break;
            if ((entry >>> 12) === key) { found = entry & 0xfff; break; }
            slot = (slot + 1) & hashMask;
          }
        }
        if (found === -1 && unchanged[pA] === 1) {
          const tc = transChild[cA] ?? 0;
          if (tc !== 0) found = tc;
        }
        if (found === -1) break;
        cA = found;
        pA++;
      }
      if (pA > p) {
        cur = cA;
        firstSym = startActual;
        p = pA;
      }
    }

    if (prevCode !== -1 && !full) {
      const codeToAdd = nextCode++;
      if (firstSym === transparentIndex) {
        if ((transChild[prevCode] ?? 0) === 0) {
          transChild[prevCode] = codeToAdd;
        }
      } else if (prevCode < rootLimit && firstSym < 128) {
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
          tables.clear(true);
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
