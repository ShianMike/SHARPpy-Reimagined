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
  for (let i = 0; i < count; i += 1) {
    const cell = binary.charCodeAt(i * 2) | (binary.charCodeAt(i * 2 + 1) << 8);
    if ((cell & mask) > max && cell !== missing) return "value";
    cells[i] = cell;
  }
  return cells;
}
