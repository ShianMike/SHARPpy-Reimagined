// Manual encoder timing, independent of map capture, worker transfer and browser scheduling.
import { Buffer } from "node:buffer";
import { createHash } from "node:crypto";
import catalog from "@contracts/public/map/catalog.json";
import fixture from "@contracts/public/map/field.shrf?url&inline";
import { expect, it } from "vitest";
import { parseFieldFrame } from "../../lib/contracts/frames";
import { parseMapCatalog } from "../../lib/contracts/map";
import { colourize } from "../../map/field/colourize";
import { createGifEncoder } from "./gifEncoder";

it("encodes a full frame, a changing field, a cropped update and a repeat", () => {
  const field = parseFieldFrame(Buffer.from(fixture.split(",")[1] ?? "", "base64"));
  const palette = parseMapCatalog(catalog).products.find((item) => item.key === field.product)?.palette;
  if (!palette) throw new Error("Missing fixture palette");
  const tile = new Uint32Array(colourize(field, palette).buffer);
  const width = 1920, height = 1080;
  const first = new Uint32Array(width * height);
  const next = new Uint32Array(first.length);
  for (let y = 0; y < height; y++) {
    const row = (y % field.height) * field.width;
    for (let x = 0; x < width; x++) {
      first[y * width + x] = tile[row + x % field.width] ?? 0;
      next[y * width + x] = tile[row + (x + 7) % field.width] ?? 0;
    }
  }
  const patch = next.slice();
  for (let y = 100; y < 200; y++) patch.fill(0xffffffff, y * width + 300, y * width + 500);
  const inputs = [first, next, patch, patch].map(({ buffer }) => ({ rgba: buffer, width, height, delay: 500 }));
  const samples = [];
  let reference: string | undefined;
  for (let iteration = -3; iteration < 11; iteration++) {
    const start = performance.now();
    const encode = createGifEncoder();
    const chunks = inputs.map(encode);
    const elapsed = performance.now() - start;
    const hash = createHash("sha256").update(Buffer.concat([...chunks, Uint8Array.of(0x3b)])).digest("hex");
    reference ??= hash;
    expect(hash).toBe(reference);
    if (iteration >= 0) samples.push(elapsed);
  }
  console.log("GIF_ENCODER_BENCHMARK " + JSON.stringify({ width, height, sha256: reference, encode_ms: samples }));
}, 30_000);
