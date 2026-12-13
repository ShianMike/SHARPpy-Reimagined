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
