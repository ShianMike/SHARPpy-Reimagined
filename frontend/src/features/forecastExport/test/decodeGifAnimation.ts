import { expect } from "vitest";

interface DecodedGifFrame {
  left: number; top: number; width: number; height: number; delay: number; transparent: boolean;
  minCodeSize: number; maxCodeSize: number; rgba: Uint8Array;
}

export function decodeGifAnimation(bytes: Uint8Array): { width: number; height: number; loop: number; frames: DecodedGifFrame[] } {
  const sig = Buffer.from(bytes.subarray(0, 6)).toString("ascii");
  if (sig !== "GIF89a") throw new Error(`Expected GIF89a header, got ${sig}`);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const width = view.getUint16(6, true), height = view.getUint16(8, true), packed = bytes[10] ?? 0;
  if ((packed & 0x80) === 0) throw new Error("Expected global color table");
  const gctSize = 1 << ((packed & 7) + 1);
  let pos = 13;
  const gct: [number, number, number][] = [];
  for (let i = 0; i < gctSize; i++) gct.push([bytes[pos++] ?? 0, bytes[pos++] ?? 0, bytes[pos++] ?? 0]);

  let loop = -1, pendingDelay = 0, pendingTrans = false, pendingTransIndex = 0, pendingDispose = 0;
  const canvas = new Uint8Array(width * height * 4);
  const frames: DecodedGifFrame[] = [];
  const readSubBlocks = (): Uint8Array => {
    const chunks: Uint8Array[] = [];
    for (let len = bytes[pos++] ?? 0; len !== 0; len = bytes[pos++] ?? 0) {
      if (pos + len > bytes.length) throw new Error("Truncated GIF sub-block");
      chunks.push(bytes.subarray(pos, pos + len));
      pos += len;
    }
    return Buffer.concat(chunks);
  };

  while (pos < bytes.length) {
    const block = bytes[pos++];
    if (block === 0x3b) {
      if (pos !== bytes.length) throw new Error("Trailing bytes after GIF trailer");
      return { width, height, loop, frames };
    }
    if (block === 0x21) {
      const label = bytes[pos++];
      if (label === 0xf9) {
        if (bytes[pos++] !== 4) throw new Error("Invalid GCE length");
        const gcePacked = bytes[pos++] ?? 0;
        pendingDispose = (gcePacked >> 2) & 7;
        pendingTrans = (gcePacked & 1) !== 0;
        pendingDelay = view.getUint16(pos, true) * 10; pos += 2;
        pendingTransIndex = bytes[pos++] ?? 0;
        if (bytes[pos++] !== 0) throw new Error("Invalid GCE terminator");
      } else if (label === 0xff) {
        const sub = readSubBlocks();
        if (Buffer.from(sub.subarray(0, 11)).toString("ascii") === "NETSCAPE2.0") loop = (sub[12] ?? 0) | ((sub[13] ?? 0) << 8);
      } else readSubBlocks();
      continue;
    }
    if (block !== 0x2c) throw new Error(`Unexpected GIF block at ${String(pos - 1)}`);

    const left = view.getUint16(pos, true), top = view.getUint16(pos + 2, true);
    const fw = view.getUint16(pos + 4, true), fh = view.getUint16(pos + 6, true);
    const imgPacked = bytes[pos + 8] ?? 0; pos += 9;
    expect(imgPacked & 0x80).toBe(0);
    expect(fw).toBeGreaterThan(0); expect(fh).toBeGreaterThan(0);
    expect(left + fw).toBeLessThanOrEqual(width); expect(top + fh).toBeLessThanOrEqual(height);

    const minCodeSize = bytes[pos++] ?? 0;
    expect(minCodeSize).toBeGreaterThanOrEqual(2); expect(minCodeSize).toBeLessThanOrEqual(8);
    const data = readSubBlocks();
    expect(data.length).toBeGreaterThan(0);

    const clearCode = 1 << minCodeSize, eoiCode = clearCode + 1;
    let nextCode = eoiCode + 1, codeSize = minCodeSize + 1, maxCodeSize = codeSize, bitPos = 0;
    const dict: number[][] = [];
    const reset = (): void => {
      dict.length = 0;
      for (let i = 0; i < clearCode; i++) dict[i] = [i];
      dict[clearCode] = []; dict[eoiCode] = [];
      nextCode = eoiCode + 1; codeSize = minCodeSize + 1;
    };
    const nextBits = (): number => {
      let code = 0;
      for (let b = 0; b < codeSize; b++) {
        const byteIdx = bitPos >> 3;
        if (byteIdx >= data.length) throw new Error("LZW bitstream overrun");
        code |= (((data[byteIdx] ?? 0) >> (bitPos & 7)) & 1) << b;
        bitPos++;
      }
      return code;
    };

    reset();
    const out: number[] = [];
    let prevEntry: number[] | null = null;
    for (let code = nextBits(); code !== eoiCode; code = nextBits()) {
      if (code === clearCode) { reset(); prevEntry = null; continue; }
      let entry: number[];
      if (code < dict.length) {
        const existing = dict[code];
        if (existing === undefined) throw new Error(`Missing dictionary entry ${String(code)}`);
        entry = existing;
      } else if (code === nextCode && prevEntry !== null) entry = [...prevEntry, prevEntry[0] ?? 0];
      else throw new Error(`Invalid LZW code ${String(code)} (nextCode=${String(nextCode)})`);
      for (const value of entry) out.push(value);
      if (prevEntry !== null && nextCode < 4096) {
        dict[nextCode++] = [...prevEntry, entry[0] ?? 0];
        if (nextCode === (1 << codeSize) && codeSize < 12) maxCodeSize = Math.max(maxCodeSize, ++codeSize);
      }
      prevEntry = entry;
    }

    expect(out).toHaveLength(fw * fh);
    expect(pendingDispose).toBe(1);
    for (let y = 0; y < fh; y++) {
      for (let x = 0; x < fw; x++) {
        const colorIndex = out[y * fw + x] ?? 0;
        if (pendingTrans && colorIndex === pendingTransIndex) continue;
        const rgb = gct[colorIndex];
        if (rgb === undefined) throw new Error(`Color index ${String(colorIndex)} outside palette`);
        const dst = ((top + y) * width + (left + x)) * 4;
        canvas[dst] = rgb[0]; canvas[dst + 1] = rgb[1]; canvas[dst + 2] = rgb[2]; canvas[dst + 3] = 255;
      }
    }
    frames.push({ left, top, width: fw, height: fh, delay: pendingDelay, transparent: pendingTrans, minCodeSize, maxCodeSize, rgba: canvas.slice() });
  }
  throw new Error("Missing GIF trailer");
}
