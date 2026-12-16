import { applyPalette, GIFEncoder, quantize } from "gifenc";
import { expect, it } from "vitest";
import { createGifEncoder } from "./gifEncoder";
import { decodeGifAnimation } from "./test/decodeGifAnimation";

function makePatternFrame(width: number, height: number, patchX: number, patchY: number): Uint8Array {
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const o = (y * width + x) * 4, inPatch = x >= patchX && x < patchX + 12 && y >= patchY && y < patchY + 12;
      rgba[o] = inPatch ? 255 : (x < width / 2 ? 20 : 210);
      rgba[o + 1] = inPatch ? 60 : (y < height / 2 ? 40 : 190);
      rgba[o + 2] = inPatch ? 20 : 90; rgba[o + 3] = 255;
    }
  }
  return rgba;
}

it("writes one global color table, looping metadata and exactly the selected frames", () => {
  const encode = createGifEncoder();
  const bytes = Buffer.concat([
    encode({ rgba: new Uint8Array([255, 0, 0, 255, 0, 0, 255, 255]).buffer, width: 2, height: 1, delay: 750 }),
    encode({ rgba: new Uint8Array([0, 0, 255, 255, 255, 0, 0, 255]).buffer, width: 2, height: 1, delay: 500 }),
    new Uint8Array([0x3b]),
  ]);
  const { width, height, loop, frames } = decodeGifAnimation(bytes);
  expect([width, height, loop]).toEqual([2, 1, 0]);
  expect(frames.map(({ delay }) => delay)).toEqual([750, 500]);
});

it("uses the supplied whole-animation sample for the shared color table", () => {
  const encode = createGifEncoder();
  const first = new Uint8Array([0, 0, 255, 255]), allHours = new Uint8Array([0, 0, 255, 255, 255, 0, 0, 255]);
  const bytes = Buffer.from(encode({ rgba: first.buffer, width: 1, height: 1, delay: 750, paletteSample: allHours }));
  const count = 2 ** (((bytes[10] ?? 0) & 7) + 1);
  const colors = Array.from({ length: count }, (_, index) => [...bytes.subarray(13 + index * 3, 16 + index * 3)]);
  expect(colors.some(([red, , blue]) => (red ?? 0) > 200 && (blue ?? 255) < 30)).toBe(true);
  expect(colors.some(([red, , blue]) => (blue ?? 0) > 200 && (red ?? 255) < 30)).toBe(true);
});

it("crops later frames to their changed bounding box with transparency and shrinks delta GIFs", () => {
  const width = 128, height = 96;
  const f0 = makePatternFrame(width, height, 10, 10), f1 = makePatternFrame(width, height, 22, 16), f2 = makePatternFrame(width, height, 30, 20);
  const encode = createGifEncoder();
  const bytes = Buffer.concat([encode({ rgba: f0.slice().buffer, width, height, delay: 750 }),
    encode({ rgba: f1.slice().buffer, width, height, delay: 750 }), encode({ rgba: f2.slice().buffer, width, height, delay: 500 }), new Uint8Array([0x3b])]);

  const decoded = decodeGifAnimation(bytes);
  expect(decoded.loop).toBe(0);
  expect(decoded.frames).toHaveLength(3);
  expect(decoded.frames[0]).toMatchObject({ left: 0, top: 0, width, height, delay: 750, transparent: false });
  expect(decoded.frames[1]).toMatchObject({ left: 10, top: 10, width: 24, height: 18, delay: 750, transparent: true });
  expect(decoded.frames[2]).toMatchObject({ left: 22, top: 16, width: 20, height: 16, delay: 500, transparent: true });
  expect(decoded.frames[0]?.rgba).toEqual(f0); expect(decoded.frames[1]?.rgba).toEqual(f1); expect(decoded.frames[2]?.rgba).toEqual(f2);

  const naive = GIFEncoder({ auto: false }), pal = quantize(f0, 256);
  naive.writeHeader();
  for (const [i, frame] of [f0, f1, f2].entries()) {
    naive.writeFrame(applyPalette(frame, pal), width, height, { first: i === 0, ...(i === 0 ? { palette: pal } : {}), delay: 750, repeat: 0, dispose: 1 });
  }
  expect(bytes.length).toBeLessThan(naive.bytes().length + 1);
});

it.each([255, 0])("preserves timing when consecutive RGB values match and the next alpha is %i", (alpha) => {
  const width = 40, height = 30, f0 = makePatternFrame(width, height, 8, 8), encode = createGifEncoder();
  const repeat = f0.slice();
  repeat[3] = alpha;
  const bytes = Buffer.concat([encode({ rgba: f0.slice().buffer, width, height, delay: 750 }), encode({ rgba: repeat.buffer, width, height, delay: 250 }), new Uint8Array([0x3b])]);
  const decoded = decodeGifAnimation(bytes);
  expect(decoded.frames).toHaveLength(2);
  expect(decoded.frames[1]).toMatchObject({ left: 0, top: 0, width: 1, height: 1, delay: 250, transparent: true });
  expect(decoded.frames[1]?.rgba).toEqual(f0);
});

it("keeps dark basemap texture and low-contrast changes across composited frames", () => {
  const width = 192, height = 96;
  const terrain = [32, 40, 48, 255], texture = [40, 48, 56, 255];
  const boundary = [112, 128, 144, 255], station = [232, 72, 32, 255];
  const first = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const textured = x === 0 ? y % 2 === 1 : (((x * 13) ^ (y * 7)) & 15) < 4;
      let color = textured ? texture : terrain;
      if (x === 76 + Math.floor(y / 8) && y % 5 < 3) color = boundary;
      if ((x - 108) ** 2 + (y - 38) ** 2 <= 4) color = station;
      if (x >= width - 12 && y < 80) {
        const band = Math.floor(y / 4);
        color = [80 + 8 * (band % 10), 112 + 8 * Math.floor(band / 10), 160, 255];
      }
      first.set(color, (y * width + x) * 4);
    }
  }

  const updated = first.slice();
  for (let y = 20; y < 26; y++) {
    for (let x = 28; x < 34; x++) {
      const offset = (y * width + x) * 4;
      updated.set(first[offset] === terrain[0] ? texture : terrain, offset);
    }
  }

  const paletteSample = new Uint8Array(first.length + updated.length);
  paletteSample.set(first);
  paletteSample.set(updated, first.length);
  const sourceFrames = [first, updated, updated, first, first, updated];
  const encode = createGifEncoder();
  const chunks = sourceFrames.map((rgba, index) => encode({
    rgba: rgba.buffer, width, height, delay: 500, ...(index === 0 ? { paletteSample } : {}),
  }));
  const { frames } = decodeGifAnimation(Buffer.concat([...chunks, new Uint8Array([0x3b])]));

  expect(frames).toHaveLength(sourceFrames.length);
  const wrongPixels = frames.map(({ rgba }, index) => {
    const expected = sourceFrames[index];
    let count = 0;
    for (let offset = 0; offset < rgba.length; offset += 4) {
      if (rgba[offset] !== expected?.[offset] || rgba[offset + 1] !== expected?.[offset + 1]
          || rgba[offset + 2] !== expected?.[offset + 2] || rgba[offset + 3] !== expected?.[offset + 3]) count++;
    }
    return count;
  });
  expect(wrongPixels).toEqual([0, 0, 0, 0, 0, 0]);
  expect(frames[1]).toMatchObject({ left: 28, top: 20, width: 6, height: 6, transparent: true });
  expect(frames[2]).toMatchObject({ width: 1, height: 1, delay: 500, transparent: true });
  expect(frames[3]).toMatchObject({ left: 28, top: 20, width: 6, height: 6, transparent: true });
});

it("retains nearby dark shades when the global palette has room", () => {
  const width = 32, height = 2;
  const dark = [32, 40, 48, 255], lighter = [40, 44, 52, 255];
  const rgba = new Uint8Array(width * height * 4);
  for (let x = 0; x < width; x++) {
    rgba.set(x % 2 === 0 ? dark : lighter, x * 4);
    rgba.set([x * 8, 144, 184, 255], (width + x) * 4);
  }

  const encode = createGifEncoder();
  const bytes = Buffer.concat([encode({ rgba: rgba.buffer, width, height, delay: 500 }), new Uint8Array([0x3b])]);
  expect(decodeGifAnimation(bytes).frames[0]?.rgba).toEqual(rgba);
});

it("maps nearby source colors independently within the same RGB565 bin", () => {
  const dark = [31, 47, 63, 255], lighter = [40, 52, 64, 255];
  const paletteSample = new Uint8Array([...dark, ...lighter]);
  const first = new Uint8Array([32, 48, 64, 255, 39, 51, 64, 255]);
  const second = new Uint8Array([39, 51, 64, 255, 32, 48, 64, 255]);
  const encode = createGifEncoder();
  const bytes = Buffer.concat([
    encode({ rgba: first.buffer, width: 2, height: 1, delay: 500, paletteSample }),
    encode({ rgba: second.buffer, width: 2, height: 1, delay: 500 }),
    new Uint8Array([0x3b]),
  ]);
  const { frames } = decodeGifAnimation(bytes);
  expect(frames.map(({ rgba }) => rgba)).toEqual([
    new Uint8Array([...dark, ...lighter]),
    new Uint8Array([...lighter, ...dark]),
  ]);
});

it("decodes 12-bit LZW animations without trailing bytes after the trailer", () => {
  const width = 128, height = 96;
  const makeFrame = (seed: number): Uint8Array<ArrayBuffer> => {
    const rgba = new Uint8Array(width * height * 4);
    let random = seed;
    for (let offset = 0; offset < rgba.length; offset += 4) {
      random = (Math.imul(random, 1664525) + 1013904223) >>> 0;
      const color = random >>> 26;
      rgba.set([(color >>> 4) * 85, ((color >>> 2) & 3) * 85, (color & 3) * 85, 255], offset);
    }
    return rgba;
  };
  const sources = [makeFrame(0), makeFrame(1)], encode = createGifEncoder();
  const chunks = sources.map(({ buffer }) => encode({ rgba: buffer, width, height, delay: 500 }));
  const { frames } = decodeGifAnimation(Buffer.concat([...chunks, new Uint8Array([0x3b])]));
  expect(frames.map(({ maxCodeSize }) => maxCodeSize)).toEqual([12, 12]);
  expect(frames.map(({ transparent }) => transparent)).toEqual([false, true]);
  expect(frames.map(({ rgba }, index) => Buffer.from(rgba).equals(Buffer.from(sources[index] ?? [])))).toEqual([true, true]);
});

it("handles in-place buffer reuse, alpha-only mutations, narrow widths, and unaligned trailing bytes", () => {
  for (const width of [1, 2, 3, 17]) {
    const height = 5;
    const backing = new ArrayBuffer(width * height * 4 + 1);
    const view = new Uint8Array(backing, 0, width * height * 4);
    const cA = [20, 40, 200, 255] as const;
    const cB = [220, 180, 40, 255] as const;
    const cC = [40, 210, 90, 255] as const;
    const paletteSample = new Uint8Array([...cA, ...cB, ...cC]);

    const fillFrame = (colorAt: (x: number, y: number) => readonly [number, number, number, number]): Uint8Array => {
      for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
          view.set(colorAt(x, y), (y * width + x) * 4);
        }
      }
      return view.slice();
    };

    const encode = createGifEncoder();
    const expected: Uint8Array[] = [];
    const chunks: Uint8Array[] = [];

    // Frame 0: initial full frame
    const f0 = fillFrame((x, y) => ((x + y) % 2 === 0 ? cA : cB));
    expected.push(f0);
    chunks.push(encode({ rgba: backing, width, height, delay: 100, paletteSample }));

    // Frame 1: alpha-only mutation on same backing buffer -> treated as repeat (1x1 transparent)
    view[3] = 12;
    expected.push(f0.slice());
    chunks.push(encode({ rgba: backing, width, height, delay: 100 }));

    // Frame 2: single-pixel RGB update after alpha-only mutation
    view.set(cC, 0);
    const f2 = f0.slice();
    f2.set(cC, 0);
    expected.push(f2);
    chunks.push(encode({ rgba: backing, width, height, delay: 100 }));

    // Frame 3: full-frame inversion
    const f3 = fillFrame((x, y) => ((x + y) % 2 === 0 ? cB : cC));
    expected.push(f3);
    chunks.push(encode({ rgba: backing, width, height, delay: 100 }));

    // Frame 4: repeat of full-frame inversion
    expected.push(f3.slice());
    chunks.push(encode({ rgba: backing, width, height, delay: 100 }));

    // Frame 5: cropped update on last pixel only
    const lastOffset = (width * height - 1) * 4;
    view.set(cA, lastOffset);
    const f5 = f3.slice();
    f5.set(cA, lastOffset);
    expected.push(f5);
    chunks.push(encode({ rgba: backing, width, height, delay: 100 }));

    const { frames } = decodeGifAnimation(Buffer.concat([...chunks, new Uint8Array([0x3b])]));
    expect(frames).toHaveLength(expected.length);
    expect(frames[1]).toMatchObject({ width: 1, height: 1, transparent: true });
    expect(frames[2]).toMatchObject({ left: 0, top: 0, width: 1, height: 1, transparent: true });
    expect(frames[4]).toMatchObject({ width: 1, height: 1, transparent: true });
    expect(frames[5]).toMatchObject({ left: width - 1, top: height - 1, width: 1, height: 1, transparent: true });
    for (let i = 0; i < expected.length; i++) {
      expect(frames[i]?.rgba).toEqual(expected[i]);
    }
  }
});

it("matches brute-force lowest-index palette lookup across equidistant ties and cache collisions", () => {
  // Craft a palette with multiple equidistant colors at equal channel sums and different sums.
  const paletteColors: readonly (readonly [number, number, number, number])[] = [
    [10, 10, 10, 255],
    [100, 100, 100, 255],
    [100, 140, 100, 255],
    [140, 100, 100, 255],
    [100, 100, 140, 255],
    [200, 200, 200, 255],
    [250, 250, 250, 255],
  ];
  const paletteSample = new Uint8Array(paletteColors.flatMap((c) => [...c]));
  const width = 64, height = 64;
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const o = (y * width + x) * 4;
      rgba[o] = (x * 4) & 255;
      rgba[o + 1] = (y * 4) & 255;
      rgba[o + 2] = ((x + y) * 3) & 255;
      rgba[o + 3] = 255;
    }
  }
  const encode = createGifEncoder();
  const bytes = Buffer.concat([
    encode({ rgba: rgba.buffer, width, height, delay: 100, paletteSample }),
    new Uint8Array([0x3b]),
  ]);

  // Read the exact global color table emitted by the encoder, then compare every decoded pixel
  // against brute-force linear nearest-index search over the opaque palette entries.
  const gctSize = 2 ** (((bytes[10] ?? 0) & 7) + 1);
  const gct: [number, number, number][] = [];
  for (let i = 0; i < gctSize; i++) {
    gct.push([bytes[13 + i * 3] ?? 0, bytes[14 + i * 3] ?? 0, bytes[15 + i * 3] ?? 0]);
  }
  const opaqueCount = quantize(paletteSample, 127).length;
  const opaquePalette = gct.slice(0, opaqueCount);

  const decoded = decodeGifAnimation(bytes).frames[0]?.rgba;
  expect(decoded).toBeDefined();
  for (let p = 0; p < width * height; p++) {
    const o = p * 4;
    const r = rgba[o] ?? 0, g = rgba[o + 1] ?? 0, b = rgba[o + 2] ?? 0;
    let bestIdx = 0, bestDist = Infinity;
    for (let i = 0; i < opaquePalette.length; i++) {
      const entry = opaquePalette[i];
      const dr = (entry?.[0] ?? 0) - r, dg = (entry?.[1] ?? 0) - g, db = (entry?.[2] ?? 0) - b;
      const dist = dr * dr + dg * dg + db * db;
      if (dist < bestDist) { bestDist = dist; bestIdx = i; }
    }
    const want = opaquePalette[bestIdx];
    expect([decoded?.[o], decoded?.[o + 1], decoded?.[o + 2]]).toEqual(want);
  }
});
