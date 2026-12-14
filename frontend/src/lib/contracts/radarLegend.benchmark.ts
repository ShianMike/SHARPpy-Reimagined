// Opt-in, fixed response size with and without an embedded radar legend.
import { Buffer } from "node:buffer";
import radar from "@contracts/public/map/radar.shrf?url&inline";
import { expect, it } from "vitest";
import { encodeShrf, parseRadarFrame, parseShrf } from "./frames";

it("measures complete radar frame parsing with a PNG legend", async () => {
  const fixture = parseShrf(Buffer.from(radar.split(",")[1] ?? "", "base64"));
  // Repeat fixture bytes to test transport cost only. No PNG codec runs here.
  for (const size of [0, fixture.body.length, 16_384, 131_072]) {
    const legend = Buffer.alloc(size, fixture.body).toString("base64");
    const header = size === 0 ? fixture.header : { ...fixture.header, legendPngBase64: legend };
    const response = encodeShrf(header, fixture.body);
    const samples = [];
    for (let i = -4; i < 15; i++) {
      const start = performance.now();
      const frame = parseRadarFrame(response);
      const duration = performance.now() - start;
      expect(frame.legendPng).toBe(size === 0 ? null : "data:image/png;base64," + legend);
      expect(Buffer.from(await frame.png.arrayBuffer()).equals(fixture.body)).toBe(true);
      if (i >= 0) samples.push(duration);
    }
    console.log("LEGEND_BENCHMARK " + JSON.stringify({ bytes: size, parse_ms: samples }));
  }
});
