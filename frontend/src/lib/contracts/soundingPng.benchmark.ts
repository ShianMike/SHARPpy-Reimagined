// Manual measurement of the PNG response types supported by the desktop transport.
import { Buffer } from "node:buffer";
import { versions } from "node:process";
import pngUrl from "@contracts/public/soundings/render.example.png?url&inline";
import { expect, it } from "vitest";
import { parsePng } from "./soundings";

it("measures PNG parsing and Blob creation from the bundled sounding", async () => {
  const png = Buffer.from(pngUrl.split(",")[1] ?? "", "base64");
  const bytes = Uint8Array.from(png);
  const padded = new Uint8Array(bytes.length + 17);
  padded.set(bytes, 9);
  const view = padded.subarray(9, 9 + bytes.length);
  for (const [input, value] of [["buffer", bytes.buffer], ["view", view]] as const) {
    const samples = [];
    for (let i = -5; i < 25; i++) {
      const start = performance.now();
      const image = parsePng(value);
      const elapsed = performance.now() - start;
      expect(Buffer.from(await image.arrayBuffer()).equals(png)).toBe(true);
      if (i >= 0) samples.push(elapsed);
    }
    console.log("PNG_BENCHMARK " + JSON.stringify({
      node: versions.node, png_bytes: png.length, input, parse_ms: samples,
    }));
  }
}, 30_000);
