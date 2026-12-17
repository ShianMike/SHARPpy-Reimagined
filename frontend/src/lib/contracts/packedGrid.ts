const littleEndian = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;

/** Packed map grids contain exactly two little-endian bytes per cell. */
export function decodePackedGrid(
  encoded: string,
  count: number,
  { max, mask = 0xffff, missing = -1 }: { max: number; mask?: number; missing?: number },
): Uint16Array | "size" | "value" {
  const bytes = Uint8Array as typeof Uint8Array & { fromBase64?: (text: string) => Uint8Array<ArrayBuffer> };
  let raw: Uint8Array | undefined;
  if (littleEndian && bytes.fromBase64) {
    try {
      raw = bytes.fromBase64(encoded);
    } catch (error) {
      // Let atob preserve its accepted syntax and InvalidCharacterError.
      if (!(error instanceof SyntaxError)) throw error;
    }
  }
  if (raw !== undefined) {
    if (raw.byteLength !== count * 2) return "size";
    const cells = new Uint16Array(raw.buffer, raw.byteOffset, count);
    if (mask === 0xffff) {
      if (max < 0xffff) {
        if (missing < 0) {
          for (let i = 0; i < count; i += 1) {
            if ((cells[i] ?? 0) > max) return "value";
          }
        } else {
          for (let i = 0; i < count; i += 1) {
            const cell = cells[i] ?? 0;
            if (cell > max && cell !== missing) return "value";
          }
        }
      }
      return cells;
    }
    for (let i = 0; i < count; i += 1) {
      const cell = cells[i] ?? 0;
      if ((cell & mask) > max && cell !== missing) return "value";
    }
    return cells;
  }
  // Fuse unpacking and validation on older engines and big-endian hosts.
  const binary = atob(encoded);
  if (binary.length !== count * 2) return "size";
  const cells = new Uint16Array(count);
  if (mask === 0xffff && missing < 0) {
    const end4 = count & ~3;
    let i = 0;
    let j = 0;
    if (max >= 0xffff) {
      for (; i < end4; i += 4, j += 8) {
        cells[i] = binary.charCodeAt(j) | (binary.charCodeAt(j + 1) << 8);
        cells[i + 1] = binary.charCodeAt(j + 2) | (binary.charCodeAt(j + 3) << 8);
        cells[i + 2] = binary.charCodeAt(j + 4) | (binary.charCodeAt(j + 5) << 8);
        cells[i + 3] = binary.charCodeAt(j + 6) | (binary.charCodeAt(j + 7) << 8);
      }
      for (; i < count; i += 1, j += 2) {
        cells[i] = binary.charCodeAt(j) | (binary.charCodeAt(j + 1) << 8);
      }
      return cells;
    }
    for (; i < end4; i += 4, j += 8) {
      const c0 = binary.charCodeAt(j) | (binary.charCodeAt(j + 1) << 8);
      const c1 = binary.charCodeAt(j + 2) | (binary.charCodeAt(j + 3) << 8);
      const c2 = binary.charCodeAt(j + 4) | (binary.charCodeAt(j + 5) << 8);
      const c3 = binary.charCodeAt(j + 6) | (binary.charCodeAt(j + 7) << 8);
      if (c0 > max || c1 > max || c2 > max || c3 > max) return "value";
      cells[i] = c0;
      cells[i + 1] = c1;
      cells[i + 2] = c2;
      cells[i + 3] = c3;
    }
    for (; i < count; i += 1, j += 2) {
      const cell = binary.charCodeAt(j) | (binary.charCodeAt(j + 1) << 8);
      if (cell > max) return "value";
      cells[i] = cell;
    }
    return cells;
  }
  for (let i = 0; i < count; i += 1) {
    const cell = binary.charCodeAt(i * 2) | (binary.charCodeAt(i * 2 + 1) << 8);
    if ((cell & mask) > max && cell !== missing) return "value";
    cells[i] = cell;
  }
  return cells;
}
