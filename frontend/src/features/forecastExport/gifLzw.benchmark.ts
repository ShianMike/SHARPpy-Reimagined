// Opt-in timing of GIF sub-block compression on fixed indexed frames.
import { createHash } from "node:crypto";
import { expect, it } from "vitest";
import { ByteStream, GifLzwEncoder } from "./gifLzw";

it("compresses opaque, transparent and high-entropy frames", () => {
  const width = 1920, height = 1080;
  const indices = new Uint8Array(width * height);
  const unchanged = new Uint8Array(indices.length);
  let seed = 11;
  for (let i = 0; i < indices.length; i++) {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
    indices[i] = (Math.floor(i / width / 7) * 3 + Math.floor(i % width / 16) + (seed % 73 === 0 ? 7 : 0)) % 126;
    unchanged[i] = (seed >>> 26) > 8 ? 1 : 0;
  }
  const encoder = new GifLzwEncoder();
  const stream = new ByteStream();
  const frame = { width, height, delay: 100, left: 0, top: 0, minCodeSize: 7, transparentIndex: 127, indices };
  for (const mode of ["opaque", "delta", "noise"]) {
    if (mode === "noise") {
      for (let i = 0; i < indices.length; i++) {
        seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
        indices[i] = seed >>> 25;
      }
    }
    const transparent = mode === "delta";
    const input = { ...frame, transparent, unchanged: transparent ? unchanged : null };
    const samples = [];
    let reference: string | undefined;
    for (let n = -4; n < 11; n++) {
      stream.reset();
      const start = performance.now();
      encoder.writeFrame(stream, input);
      const elapsed = performance.now() - start;
      const digest = createHash("sha256").update(stream.bytes()).digest("hex");
      reference ??= digest;
      expect(digest).toBe(reference);
      if (n >= 0) samples.push(elapsed);
    }
    console.log("LZW_BENCHMARK " + JSON.stringify({ mode, sha256: reference, encode_ms: samples }));
  }
}, 30_000);
