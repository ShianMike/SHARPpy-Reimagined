import { expectArray, expectExactKeys, expectFiniteNumber, expectInteger, expectNullable, expectObject } from "../lib/contracts/guards";
import { decodePackedGrid } from "../lib/contracts/packedGrid";
import type { Bounds } from "../types/soundings";

export interface RadarValues {
  width: number;
  height: number;
  /** Unfiltered rows with a leading filter byte, empty when cells supplies the samples. */
  rows: Uint8Array;
  /** Optional 16-bit gate codes for sweeps with more than 254 distinct values. */
  cells?: Uint16Array;
  values: readonly (number | null)[];
  folded: number | null;
  lowerBounds: ReadonlySet<number>;
}

async function inflate(
  chunks: Uint8Array<ArrayBuffer>[],
  maxBytes: number,
  consume: (chunk: Uint8Array, offset: number) => void,
): Promise<number> {
  const reader = new Blob(chunks).stream().pipeThrough(new DecompressionStream("deflate")).getReader();
  let filled = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (filled + value.length > maxBytes) throw new Error("Radar pixels exceed their dimensions");
      consume(value, filled);
      filled += value.length;
    }
  } finally {
    await reader.cancel();
  }
  return filled;
}

const CHUNK_IDAT = 0x49444154;
const CHUNK_TEXT = 0x74455874;
const CHUNK_ZTXT = 0x7a545874;
const CHUNK_IEND = 0x49454e44;
const RADAR_KEYWORD = [115, 104, 97, 114, 112, 112, 121, 45, 114, 97, 100, 97, 114, 0] as const;

function hasRadarKeyword(data: Uint8Array): boolean {
  if (data.length < RADAR_KEYWORD.length) return false;
  for (let i = 0; i < RADAR_KEYWORD.length; i += 1) {
    if (data[i] !== RADAR_KEYWORD[i]) return false;
  }
  return true;
}

/** Read the native codes, never reverse a colour ramp or interpolate a measurement. */
export async function decodeRadarValues(png: Blob): Promise<RadarValues | null> {
  if (png.size > 32 * 1024 * 1024) throw new Error("Radar PNG is too large");
  const bytes = new Uint8Array(await png.arrayBuffer());
  if (bytes.length < 33 || [137, 80, 78, 71, 13, 10, 26, 10].some((value, i) => bytes[i] !== value)) return null;
  const view = new DataView(bytes.buffer);
  if (view.getUint32(8) !== 13 || view.getUint32(12) !== 0x49484452) return null;
  const width = view.getUint32(16), height = view.getUint32(20);
  // shortcut: our native radar renderer writes non-interlaced, 8-bit indexed PNGs; add other formats only when a numeric provider needs them.
  if (width < 1 || height < 1 || width > 4096 || height > 4096 || bytes[24] !== 8 || bytes[25] !== 3 || bytes[26] !== 0 || bytes[27] !== 0 || bytes[28] !== 0) return null;
  let metadata: unknown;
  let compressedMetadata: Uint8Array<ArrayBuffer> | undefined;
  const chunks: Uint8Array<ArrayBuffer>[] = [];
  let decoder: TextDecoder | undefined;
  let ended = false;
  for (let offset = 8; offset + 12 <= bytes.length;) {
    const length = view.getUint32(offset);
    if (length > bytes.length - offset - 12) throw new Error("Truncated radar PNG");
    const type = view.getUint32(offset + 4);
    if (type === CHUNK_IDAT) {
      chunks.push(bytes.subarray(offset + 8, offset + 8 + length));
    } else if (type === CHUNK_TEXT) {
      const data = bytes.subarray(offset + 8, offset + 8 + length);
      if (hasRadarKeyword(data)) {
        if (length > 16_384) throw new Error("Radar calibration is too large");
        decoder ??= new TextDecoder();
        metadata = JSON.parse(decoder.decode(data.subarray(14)));
      }
    } else if (type === CHUNK_ZTXT) {
      const data = bytes.subarray(offset + 8, offset + 8 + length);
      if (hasRadarKeyword(data)) {
        if (length < 16 || length > 4 * 1024 * 1024 || data[14] !== 0) throw new Error("Radar calibration is too large");
        compressedMetadata = data.subarray(15);
      }
    } else if (type === CHUNK_IEND) {
      ended = true;
      break;
    }
    offset += length + 12;
  }
  if (metadata === undefined && compressedMetadata !== undefined) {
    const text = new TextDecoder();
    let json = "";
    await inflate([compressedMetadata], 8 * 1024 * 1024, (chunk) => {
      json += text.decode(chunk, { stream: true });
    });
    metadata = JSON.parse(json + text.decode());
  }
  if (metadata === undefined) return null;
  if (!ended || chunks.length === 0) throw new Error("Incomplete radar PNG");
  const object = expectObject(metadata, "radar");
  const wide = object.codes !== undefined;
  expectExactKeys(object, "radar", wide ? ["values", "folded", "lowerBounds", "codes"] : ["values", "folded", "lowerBounds"]);
  if (!Array.isArray(object.values) || (wide ? object.values.length < 257 || object.values.length > 65_536 : object.values.length !== 256)) {
    throw new Error("Expected 256 radar gate values");
  }
  const rawValues: readonly unknown[] = object.values;
  const values = new Array<number | null>(rawValues.length);
  for (let i = 0; i < rawValues.length; i += 1) {
    const entry = rawValues[i];
    if (entry === null || (typeof entry === "number" && Number.isFinite(entry))) {
      values[i] = entry;
    } else {
      values[i] = expectNullable(entry, `radar.values[${String(i)}]`, expectFiniteNumber);
    }
  }
  const code = (value: unknown, path: string): number => expectInteger(value, path, { min: 0, max: values.length - 1 });
  const folded = expectNullable(object.folded, "radar.folded", (value, path) => expectInteger(value, path, { min: 1, max: 1 }));
  if (values[0] !== null || values[1] !== null) throw new Error("Missing radar gates must not have values");
  if (!Array.isArray(object.lowerBounds) || object.lowerBounds.length > 256) throw new Error("Invalid radar height flags");
  const lowerBounds = new Set(expectArray(object.lowerBounds, "radar.lowerBounds", code));
  const stride = width + 1;
  const expected = stride * height;
  const rows = new Uint8Array(wide ? 0 : expected);
  const filled = await inflate(chunks, expected, (chunk, offset) => {
    if (!wide) {
      rows.set(chunk, offset);
      return;
    }
    // Wide sweeps use the native codes for sampling. Validate the display PNG
    // even when a decompressed chunk starts partway through a scanline.
    const firstFilter = (stride - offset % stride) % stride;
    for (let i = firstFilter; i < chunk.length; i += stride) {
      if ((chunk[i] ?? 0) > 4) throw new Error("Unsupported radar PNG filter");
    }
  });
  if (filled !== expected) throw new Error("Truncated radar pixels");
  if (wide) {
    if (typeof object.codes !== "string") throw new Error("Invalid radar gate codes");
    const cells = decodePackedGrid(object.codes, width * height, { max: values.length - 1 });
    if (cells === "size") throw new Error("Radar gate codes do not match dimensions");
    if (cells === "value") throw new Error("Radar gate code out of range");
    return { width, height, rows, cells, values, folded, lowerBounds };
  }
  for (let row = 0; row < height; row += 1) {
    const first = row * stride + 1;
    const filter = rows[first - 1] ?? 0;
    const end = first + width;
    if (filter === 0 || (filter === 2 && row === 0)) continue;
    if (filter === 2) {
      for (let i = first; i < end; i += 1) rows[i] = ((rows[i] ?? 0) + (rows[i - stride] ?? 0)) & 255;
    } else if (filter === 1 || (filter === 4 && row === 0)) {
      // With no previous row Paeth always chooses the left pixel.
      let left = rows[first] ?? 0;
      for (let i = first + 1; i < end; i += 1) {
        left = (left + (rows[i] ?? 0)) & 255;
        rows[i] = left;
      }
    } else if (filter === 3) {
      let left = 0;
      if (row === 0) {
        for (let i = first; i < end; i += 1) {
          left = ((rows[i] ?? 0) + (left >>> 1)) & 255;
          rows[i] = left;
        }
      } else {
        for (let i = first; i < end; i += 1) {
          left = ((rows[i] ?? 0) + ((left + (rows[i - stride] ?? 0)) >>> 1)) & 255;
          rows[i] = left;
        }
      }
    } else if (filter === 4) {
      let left = 0, corner = 0;
      for (let i = first; i < end; i += 1) {
        const up = rows[i - stride] ?? 0;
        const pa = up - corner;
        const pb = left - corner;
        const pc = pa + pb;
        const a = pa < 0 ? -pa : pa;
        const b = pb < 0 ? -pb : pb;
        const c = pc < 0 ? -pc : pc;
        const pred = a <= b && a <= c ? left : b <= c ? up : corner;
        left = ((rows[i] ?? 0) + pred) & 255;
        rows[i] = left;
        corner = up;
      }
    } else {
      throw new Error("Unsupported radar PNG filter");
    }
  }
  return { width, height, rows, values, folded, lowerBounds };
}

export function radarCodeAt(samples: RadarValues, bounds: Bounds, longitude: number, latitude: number): number {
  const { west, east, south, north } = bounds;
  if (!(longitude >= west && longitude <= east && latitude >= south && latitude <= north)) return 0;
  const column = Math.min(samples.width - 1, Math.floor((longitude - west) / (east - west) * samples.width));
  const row = Math.min(samples.height - 1, Math.floor((north - latitude) / (north - south) * samples.height));
  if (samples.cells !== undefined) return samples.cells[row * samples.width + column] ?? 0;
  return samples.rows[row * (samples.width + 1) + column + 1] ?? 0;
}
