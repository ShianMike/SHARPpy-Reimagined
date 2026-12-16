import { createHash } from "node:crypto";
import { expect, it } from "vitest";
import { ByteStream, GifLzwEncoder } from "./gifLzw";

it("preserves GIF codes across collisions, resets and transparent runs", () => {
  const width = 256, height = 192;
  const indices = new Uint8Array(width * height);
  const unchanged = new Uint8Array(indices.length);
  const encoder = new GifLzwEncoder();
  const stream = new ByteStream();
  let seed = 23;
  for (let i = 0; i < indices.length; i++) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    indices[i] = (seed >>> 16) % 255;
    unchanged[i] = (seed & 7) === 0 ? 0 : 1;
  }
  // Long runs exercise the zero prefix and symbol key. High symbols use bit 31.
  indices.fill(0, 0, 8192);
  const frame = { left: 0, top: 0, width, height, delay: 50, minCodeSize: 8, transparentIndex: 255, indices };
  for (const transparent of [false, true, false]) {
    encoder.writeFrame(stream, { ...frame, transparent, unchanged: transparent ? unchanged : null });
  }
  // Reference bytes from the original two-table encoder.
  expect(createHash("sha256").update(stream.bytes()).digest("hex")).toBe(
    "b2d0aa6850225961fccc80c52e6619cceff256e035af9ea680647d7d04c74b22",
  );
});

it("decodes cleanly across all minCodeSize values (2..8), repeated root pairs, and transparent indices", () => {
  const decodeLzw = (bytes: Uint8Array, minCodeSize: number): number[] => {
    const clearCode = 1 << minCodeSize;
    const eoiCode = clearCode + 1;
    // Skip 8-byte GCE + 10-byte image descriptor + 1-byte minCodeSize = 19 bytes.
    let pos = 19;
    const payload: number[] = [];
    while (pos < bytes.length) {
      const len = bytes[pos++] ?? 0;
      if (len === 0) break;
      for (let i = 0; i < len; i++) payload.push(bytes[pos++] ?? 0);
    }

    let bitPos = 0;
    const readCode = (bits: number): number => {
      let val = 0;
      for (let i = 0; i < bits; i++) {
        const byte = payload[bitPos >> 3] ?? 0;
        val |= ((byte >>> (bitPos & 7)) & 1) << i;
        bitPos++;
      }
      return val;
    };

    let codeBits = minCodeSize + 1;
    let nextCode = eoiCode + 1;
    let maxCode = (1 << codeBits) - 1;
    const prefix = new Int32Array(4096);
    const suffix = new Uint8Array(4096);
    const firstChar = new Uint8Array(4096);
    const stack = new Uint8Array(4096);
    const reset = (): void => {
      codeBits = minCodeSize + 1;
      nextCode = eoiCode + 1;
      maxCode = (1 << codeBits) - 1;
      for (let i = 0; i < clearCode; i++) {
        prefix[i] = -1;
        suffix[i] = i;
        firstChar[i] = i;
      }
    };
    reset();

    const out: number[] = [];
    let prev = -1;
    for (;;) {
      const code = readCode(codeBits);
      if (code === clearCode) {
        reset();
        prev = -1;
        continue;
      }
      if (code === eoiCode) break;

      let sp = 0;
      let cur = code;
      if (cur === nextCode && prev !== -1) {
        stack[sp++] = firstChar[prev] ?? 0;
        cur = prev;
      }
      while (cur >= clearCode) {
        stack[sp++] = suffix[cur] ?? 0;
        cur = prefix[cur] ?? 0;
      }
      const first = suffix[cur] ?? 0;
      stack[sp++] = first;
      while (sp > 0) out.push(stack[--sp] ?? 0);

      if (prev !== -1 && nextCode < 4096) {
        prefix[nextCode] = prev;
        suffix[nextCode] = first;
        firstChar[nextCode] = firstChar[prev] ?? 0;
        nextCode++;
        if (nextCode > maxCode && codeBits < 12) {
          codeBits++;
          maxCode = (1 << codeBits) - 1;
        }
      }
      prev = code;
    }
    return out;
  };

  const encoder = new GifLzwEncoder();
  const stream = new ByteStream();
  for (const minCodeSize of [2, 3, 4, 5, 6, 7, 8]) {
    const clearCode = 1 << minCodeSize;
    const transparentIndex = clearCode - 1;
    const width = 96, height = 64, len = width * height;
    const indices = new Uint8Array(len);
    const unchanged = new Uint8Array(len);
    // Start with long runs of repeated symbols (triggers duplicate root-pair insertion), then mix.
    let seed = 101 + minCodeSize;
    for (let i = 0; i < len; i++) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      if (i < 32) {
        indices[i] = i < 16 ? 0 : 1;
      } else {
        indices[i] = (seed >>> 16) % clearCode;
      }
      unchanged[i] = (i >= 16 && i < 48) || (seed & 3) !== 0 ? 1 : 0;
    }

    stream.reset();
    encoder.writeFrame(stream, {
      left: 0, top: 0, width, height, delay: 100, transparent: false,
      transparentIndex, minCodeSize, indices, unchanged: null,
    });
    expect(decodeLzw(stream.bytes(), minCodeSize)).toEqual(Array.from(indices));

    stream.reset();
    encoder.writeFrame(stream, {
      left: 0, top: 0, width, height, delay: 100, transparent: true,
      transparentIndex, minCodeSize, indices, unchanged,
    });
    const decodedTrans = decodeLzw(stream.bytes(), minCodeSize);
    expect(decodedTrans).toHaveLength(len);
    for (let i = 0; i < len; i++) {
      const got = decodedTrans[i];
      if (unchanged[i] === 1) {
        expect(got === transparentIndex || got === indices[i]).toBe(true);
      } else {
        expect(got).toBe(indices[i]);
      }
    }
  }
});
