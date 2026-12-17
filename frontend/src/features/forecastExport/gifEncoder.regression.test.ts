import { quantize } from "gifenc";
import { expect, it } from "vitest";
import { createGifEncoder } from "./gifEncoder";
import { decodeGifAnimation } from "./test/decodeGifAnimation";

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

it("matches pre-optimization delta-frame bytes when a cropped update leaves an interior pixel unchanged", () => {
  const cA = [20, 40, 200, 255] as const;
  const cB = [220, 180, 40, 255] as const;
  const cC = [40, 210, 90, 255] as const;
  const paletteSample = new Uint8Array([...cA, ...cB, ...cC]);
  const makeRow = (colors: readonly (readonly [number, number, number, number])[]): Uint8Array<ArrayBuffer> =>
    new Uint8Array(colors.flatMap((c) => [...c]));

  const encode = createGifEncoder();
  // Frame 0: initial 5-pixel row
  encode({ rgba: makeRow([cA, cB, cA, cB, cA]).buffer, width: 5, height: 1, delay: 100, paletteSample });
  // Frame 1: full-frame update (all 5 pixels change, clearing every dirty-mask bit to 0)
  encode({ rgba: makeRow([cB, cC, cB, cC, cB]).buffer, width: 5, height: 1, delay: 100 });
  // Frame 2: change pixels 0 and 2 while leaving interior pixel 1 (and 3, 4) unchanged -> 3x1 crop at x=0
  const croppedAfterFull = encode({ rgba: makeRow([cA, cC, cA, cC, cB]).buffer, width: 5, height: 1, delay: 100 });
  // Frame 3: change pixels 1 and 3 after the cropped update while leaving interior pixel 2 unchanged -> 3x1 crop at x=1
  const croppedAfterCrop = encode({ rgba: makeRow([cA, cB, cA, cA, cB]).buffer, width: 5, height: 1, delay: 100 });

  // Exact bytes emitted by the pre-optimization encoder (where interior unchanged pixels emit transparentIndex = 3
  // rather than retaining a stale unchanged=0 flag from the prior frame, which RGBA compositing alone would mask).
  expect(Array.from(croppedAfterFull)).toEqual([
    33, 249, 4, 5, 10, 0, 3, 0,
    44, 0, 0, 0, 0, 3, 0, 1, 0, 0,
    2, 2, 196, 80, 0,
  ]);
  expect(Array.from(croppedAfterCrop)).toEqual([
    33, 249, 4, 5, 10, 0, 3, 0,
    44, 1, 0, 0, 0, 3, 0, 1, 0, 0,
    2, 2, 212, 80, 0,
  ]);
});
