// @vitest-environment jsdom
import { Buffer } from "node:buffer";
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { fileToBase64, MAX_FILE_BYTES } from "./FileForm";

it("measures sounding file encoding for the bridge", async () => {
  const sounding = readFileSync("../examples/soundings/hrrr_kbvo_20260625_06z.buf");
  for (const size of [sounding.length, MAX_FILE_BYTES]) {
    const bytes = Buffer.alloc(size, sounding);
    const file = new File([bytes], "forecast.buf", { type: "application/octet-stream" });
    const reference = bytes.toString("base64");
    const samples = [];
    for (let i = -2; i < 9; i++) {
      const start = performance.now();
      const encoded = await fileToBase64(file);
      const duration = performance.now() - start;
      expect(encoded).toBe(reference);
      if (i >= 0) samples.push(duration);
    }
    console.log("FILE_BENCHMARK " + JSON.stringify({ bytes: size, encode_ms: samples }));
  }
}, 60_000);
