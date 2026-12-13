// Manual CPU measurement of the fixture transport's complete view response.
import { Buffer } from "node:buffer";
import { versions } from "node:process";
import pngUrl from "@contracts/public/soundings/render.example.png?url&inline";
import view from "@contracts/public/soundings/view.example.json";
import { expect, it } from "vitest";
import { parseSoundingView } from "./soundingView";

it("measures interactive sounding response parsing with the bundled PNG", async () => {
  const image = pngUrl.split(",")[1] ?? "";
  const png = Buffer.from(image, "base64");
  const response = { ...view, image, width: png.readUInt32BE(16), height: png.readUInt32BE(20) };
  const samples = [];
  for (let i = -3; i < 15; i++) {
    const start = performance.now();
    const parsed = parseSoundingView(response);
    const elapsed = performance.now() - start;
    expect(Buffer.from(await parsed.image.arrayBuffer()).equals(png)).toBe(true);
    if (i >= 0) samples.push(elapsed);
  }
  console.log("SOUNDING_VIEW_BENCHMARK " + JSON.stringify({
    node: versions.node, png_bytes: png.length, warmups: 3, parse_ms: samples,
  }));
}, 30_000);
