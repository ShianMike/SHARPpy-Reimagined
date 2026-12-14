import { crc32, deflateSync } from "node:zlib";
import { expect, it } from "vitest";
import { decodeRadarValues, radarCodeAt } from "./radarValues";

function chunk(name: string, data: Uint8Array): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(12 + data.length);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, data.length);
  bytes.set(new TextEncoder().encode(name), 4);
  bytes.set(data, 8);
  view.setUint32(8 + data.length, crc32(bytes.subarray(4, 8 + data.length)));
  return bytes;
}

function indexed(width: number, height: number, rows: number[]): Blob {
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header.set([8, 3], 8);
  const values = Array.from({ length: 256 }, (_, i) => i < 2 ? null : i / 2);
  const metadata = JSON.stringify({ values, folded: 1, lowerBounds: [2] });
  const pixels = deflateSync(new Uint8Array(rows));
  return new Blob([
    new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", header),
    chunk("PLTE", new Uint8Array(768)),
    chunk("tEXt", new TextEncoder().encode("sharppy-radar\0" + metadata)),
    chunk("IDAT", pixels.subarray(0, 3)),
    chunk("IDAT", pixels.subarray(3)),
    chunk("IEND", new Uint8Array()),
  ]);
}

it.each([1, 2, 3, 4, 5, 6, 7, 8, 17])("reconstructs all five filters at width %i without carrying across bytes", async width => {
  for (let first = 0; first <= 4; first++) {
    const encoded: number[] = [], expected: number[] = [];
    for (let row = 0; row < 11; row++) {
      const filter = (row + first) % 5;
      encoded.push(filter);
      expected.push(filter);
      for (let x = 0; x < width; x++) {
        const i = expected.length;
        const left = x ? expected[i - 1] ?? 0 : 0;
        const up = row ? expected[i - width - 1] ?? 0 : 0;
        const corner = row && x ? expected[i - width - 2] ?? 0 : 0;
        const prediction = left + up - corner;
        const neighbours = [left, up, corner];
        const nearest = neighbours.reduce((a, b) => Math.abs(a - prediction) <= Math.abs(b - prediction) ? a : b);
        const code = (255 - x * 91 + row * 137 + row * x * 11) & 255;
        encoded.push(code - ([0, left, up, Math.floor((left + up) / 2), nearest][filter] ?? 0));
        expected.push(code);
      }
    }
    const samples = await decodeRadarValues(indexed(width, 11, encoded));
    if (!samples) throw new Error("Expected numeric gates");
    expect([...samples.rows]).toEqual(expected);
    expect(radarCodeAt(samples, { west: 0, east: 1, south: 0, north: 1 }, 1, 0)).toBe(expected.at(-1));
  }
});

it("rejects unsupported filters and mismatched decoded lengths", async () => {
  await expect(decodeRadarValues(indexed(1, 1, [5, 7]))).rejects.toThrow("Unsupported radar PNG filter");
  await expect(decodeRadarValues(indexed(1, 1, [0]))).rejects.toThrow("Truncated radar pixels");
  await expect(decodeRadarValues(indexed(1, 1, [0, 1, 2]))).rejects.toThrow("Radar pixels exceed their dimensions");
});
