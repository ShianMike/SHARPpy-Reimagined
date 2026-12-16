const MAX_CODES = 4096;
const HASH_BITS = 14;
const HASH_SIZE = 1 << HASH_BITS;
const HASH_MASK = HASH_SIZE - 1;
const HASH_SHIFT = 32 - HASH_BITS;
const ROOT_PAIR_SIZE = 128 * 128;
const CLEAR_CHECK_INTERVAL = 256;
const CLEAR_RATIO_HYSTERESIS = 0.9;

export interface GifFrameWrite {
  left: number;
  top: number;
  width: number;
  height: number;
  delay: number;
  transparent: boolean;
  transparentIndex: number;
  minCodeSize: number;
  indices: Uint8Array;
  unchanged: Uint8Array | null;
}

export class ByteStream {
  private buf: Uint8Array<ArrayBuffer>;
  private length = 0;

  constructor(initialCapacity = 4096) {
    this.buf = new Uint8Array(initialCapacity);
  }

  private ensure(extra: number): void {
    const needed = this.length + extra;
    if (needed <= this.buf.length) return;
    let next = this.buf.length < 1_048_576 ? this.buf.length * 2 : this.buf.length + (this.buf.length >> 1);
    if (next < needed) next = needed;
    const grown = new Uint8Array(next);
    if (this.length > 0) grown.set(this.buf.subarray(0, this.length), 0);
    this.buf = grown;
  }

  writeByte(value: number): void {
    this.ensure(1);
    this.buf[this.length++] = value;
  }

  writeUint16(value: number): void {
    this.ensure(2);
    this.buf[this.length++] = value & 0xff;
    this.buf[this.length++] = (value >>> 8) & 0xff;
  }

  writeAscii(text: string): void {
    this.ensure(text.length);
    for (let i = 0; i < text.length; i++) this.buf[this.length++] = text.charCodeAt(i);
  }

  writeBytesView(source: Uint8Array, start: number, end: number): void {
    const count = end - start;
    this.ensure(count);
    this.buf.set(source.subarray(start, end), this.length);
    this.length += count;
  }

  writeSubBlock(block: Uint8Array, len: number): void {
    if (len === 0) return;
    this.ensure(len + 1);
    const dst = this.buf;
    let outPos = this.length;
    dst[outPos++] = len;
    if (len === block.length) {
      dst.set(block, outPos);
    } else {
      for (let i = 0; i < len; i++) dst[outPos + i] = block[i] ?? 0;
    }
    this.length = outPos + len;
  }

  bytes(): Uint8Array<ArrayBuffer> { return this.buf.slice(0, this.length); }
  reset(): void { this.length = 0; }
}

export function writeGifHeader(
  out: ByteStream,
  width: number,
  height: number,
  palette: readonly (readonly number[])[],
  gctBits: number,
): void {
  out.writeAscii("GIF89a");
  out.writeUint16(width);
  out.writeUint16(height);
  out.writeByte(0x80 | (7 << 4) | (gctBits - 1));
  out.writeByte(0);
  out.writeByte(0);
  const tableSlots = 1 << gctBits;
  for (let i = 0; i < tableSlots; i++) {
    const entry = palette[i];
    out.writeByte(entry?.[0] ?? 0);
    out.writeByte(entry?.[1] ?? 0);
    out.writeByte(entry?.[2] ?? 0);
  }
  out.writeByte(0x21);
  out.writeByte(0xff);
  out.writeByte(11);
  out.writeAscii("NETSCAPE2.0");
  out.writeByte(3);
  out.writeByte(1);
  out.writeUint16(0);
  out.writeByte(0);
}

/** Stateful GIF89a LZW encoder reusing dictionary storage across frames. */
export class GifLzwEncoder {
  // 32 KiB L1-resident direct table for (root < rootLimit, sym < 128) pairs.
  // Dictionary codes start above zero, so 0 unambiguously means empty.
  private readonly rootPairs = new Uint16Array(ROOT_PAIR_SIZE);
  // 8 KiB direct table mapping code -> child code for `transparentIndex` transitions.
  private readonly transChild = new Uint16Array(MAX_CODES);
  // Open-addressed hash table (64 KiB) for deeper non-transparent transitions.
  private readonly dictionary = new Uint32Array(HASH_SIZE);
  private readonly usedSlots = new Uint16Array(MAX_CODES);
  private usedCount = 0;
  // 4 KiB per-code non-zero flag indicating at least one child in `dictionary`.
  private readonly hasHashChild = new Uint8Array(MAX_CODES);
  private readonly block = new Uint8Array(255);

  private clearTables(clearTrans: boolean): void {
    const { dictionary, usedSlots } = this;
    for (let i = 0; i < this.usedCount; i++) {
      dictionary[usedSlots[i] ?? 0] = 0;
    }
    this.usedCount = 0;
    this.hasHashChild.fill(0);
    this.rootPairs.fill(0);
    if (clearTrans) this.transChild.fill(0);
  }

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
      this.encodeTransparent(out, indices, unchanged, len, minCodeSize, transparentIndex);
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
    const clearCode = 1 << minCodeSize;
    const eoiCode = clearCode + 1;
    const initialNextCode = eoiCode + 1;
    const initialCodeBits = minCodeSize + 1;
    const initialMaxCode = (1 << initialCodeBits) - 1;
    const rootLimit = clearCode < 128 ? clearCode : 128;

    let nextCode = initialNextCode;
    let codeBits = initialCodeBits;
    let maxCode = initialMaxCode;

    const { rootPairs, dictionary, usedSlots, hasHashChild, block } = this;
    this.clearTables(false);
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
        if (cur < rootLimit && sym1 < 128) {
          const code = rootPairs[(cur << 7) | sym1] ?? 0;
          if (code !== 0) {
            cur = code;
            p++;
            while (p < len && (hasHashChild[cur] ?? 0) !== 0) {
              const sym = indices[p] ?? 0;
              const key = (sym << 12) | cur;
              let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
              let found = -1;
              for (;;) {
                const entry = dictionary[slot] ?? 0;
                if (entry === 0) break;
                if ((entry >>> 12) === key) {
                  found = entry & 0xfff;
                  break;
                }
                slot = (slot + 1) & HASH_MASK;
              }
              if (found === -1) break;
              cur = found;
              p++;
            }
          }
        } else {
          while (p < len && (hasHashChild[cur] ?? 0) !== 0) {
            const sym = indices[p] ?? 0;
            const key = (sym << 12) | cur;
            let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
            let found = -1;
            for (;;) {
              const entry = dictionary[slot] ?? 0;
              if (entry === 0) break;
              if ((entry >>> 12) === key) {
                found = entry & 0xfff;
                break;
              }
              slot = (slot + 1) & HASH_MASK;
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
          let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
          for (;;) {
            const entry = dictionary[slot] ?? 0;
            if (entry === 0) {
              dictionary[slot] = (key << 12) | codeToAdd;
              usedSlots[used++] = slot;
              hasHashChild[prevCode] = 1;
              break;
            }
            if ((entry >>> 12) === key) break;
            slot = (slot + 1) & HASH_MASK;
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
          if (nextCode >= MAX_CODES) {
            full = true;
            codesSinceCheck = 0;
            pixelsSinceCheck = 0;
            bestRatio = 0;
          }
        } else if (++codesSinceCheck >= CLEAR_CHECK_INTERVAL) {
          const ratio = (pixelsSinceCheck + consumed) / codesSinceCheck;
          if (ratio > bestRatio) {
            bestRatio = ratio;
          } else if (ratio < bestRatio * CLEAR_RATIO_HYSTERESIS) {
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
            this.usedCount = used;
            this.clearTables(false);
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

    this.usedCount = used;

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

  private encodeTransparent(
    out: ByteStream,
    indices: Uint8Array,
    unchanged: Uint8Array,
    len: number,
    minCodeSize: number,
    transparentIndex: number,
  ): void {
    const clearCode = 1 << minCodeSize;
    const eoiCode = clearCode + 1;
    const initialNextCode = eoiCode + 1;
    const initialCodeBits = minCodeSize + 1;
    const initialMaxCode = (1 << initialCodeBits) - 1;
    const rootLimit = clearCode < 128 ? clearCode : 128;

    let nextCode = initialNextCode;
    let codeBits = initialCodeBits;
    let maxCode = initialMaxCode;

    const { rootPairs, transChild, dictionary, usedSlots, hasHashChild, block } = this;
    this.clearTables(true);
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

      if (startUnch) {
        let cT = transparentIndex;
        let pT = pos + 1;
        while (pT < len) {
          if (unchanged[pT] === 1) {
            const tc = transChild[cT] ?? 0;
            if (tc !== 0) {
              cT = tc;
              pT++;
              continue;
            }
          }
          const sym = indices[pT] ?? 0;
          if (sym === transparentIndex) {
            const tc = transChild[cT] ?? 0;
            if (tc !== 0) {
              cT = tc;
              pT++;
              continue;
            }
            break;
          }
          if (cT < rootLimit && sym < 128) {
            const code = rootPairs[(cT << 7) | sym] ?? 0;
            if (code === 0) break;
            cT = code;
            pT++;
            continue;
          }
          if ((hasHashChild[cT] ?? 0) === 0) break;
          const key = (sym << 12) | cT;
          let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
          let found = -1;
          for (;;) {
            const entry = dictionary[slot] ?? 0;
            if (entry === 0) break;
            if ((entry >>> 12) === key) { found = entry & 0xfff; break; }
            slot = (slot + 1) & HASH_MASK;
          }
          if (found === -1) break;
          cT = found;
          pT++;
        }

        if (pT - pos <= 2) {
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
              let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
              for (;;) {
                const entry = dictionary[slot] ?? 0;
                if (entry === 0) break;
                if ((entry >>> 12) === key) { found = entry & 0xfff; break; }
                slot = (slot + 1) & HASH_MASK;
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
          if (pA > pT) {
            cur = cA;
            firstSym = startActual;
            p = pA;
          } else {
            cur = cT;
            p = pT;
          }
        } else {
          cur = cT;
          p = pT;
        }
      } else {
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
          let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
          let found = -1;
          for (;;) {
            const entry = dictionary[slot] ?? 0;
            if (entry === 0) break;
            if ((entry >>> 12) === key) { found = entry & 0xfff; break; }
            slot = (slot + 1) & HASH_MASK;
          }
          if (found === -1) break;
          cur = found;
          p++;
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
          let slot = Math.imul(key, 0x9e3779b1) >>> HASH_SHIFT;
          for (;;) {
            const entry = dictionary[slot] ?? 0;
            if (entry === 0) {
              dictionary[slot] = (key << 12) | codeToAdd;
              usedSlots[used++] = slot;
              hasHashChild[prevCode] = 1;
              break;
            }
            if ((entry >>> 12) === key) break;
            slot = (slot + 1) & HASH_MASK;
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
          if (nextCode >= MAX_CODES) {
            full = true;
            codesSinceCheck = 0;
            pixelsSinceCheck = 0;
            bestRatio = 0;
          }
        } else if (++codesSinceCheck >= CLEAR_CHECK_INTERVAL) {
          const ratio = (pixelsSinceCheck + consumed) / codesSinceCheck;
          if (ratio > bestRatio) {
            bestRatio = ratio;
          } else if (ratio < bestRatio * CLEAR_RATIO_HYSTERESIS) {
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
            this.usedCount = used;
            this.clearTables(true);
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

    this.usedCount = used;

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
