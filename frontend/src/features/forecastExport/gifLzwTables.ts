export const MAX_CODES = 4096;
export const HASH_BITS = 14;
export const HASH_SIZE = 1 << HASH_BITS;
export const HASH_MASK = HASH_SIZE - 1;
export const HASH_SHIFT = 32 - HASH_BITS;
export const ROOT_PAIR_SIZE = 128 * 128;
export const CLEAR_CHECK_INTERVAL = 256;
export const CLEAR_RATIO_HYSTERESIS = 0.9;

/** Reusable dictionary and sub-block buffers shared by opaque and transparent LZW encoders. */
export class LzwTables {
  // 32 KiB L1-resident direct table for (root < rootLimit, sym < 128) pairs.
  // Dictionary codes start above zero, so 0 unambiguously means empty.
  readonly rootPairs = new Uint16Array(ROOT_PAIR_SIZE);
  // 8 KiB direct table mapping code -> child code for `transparentIndex` transitions.
  readonly transChild = new Uint16Array(MAX_CODES);
  // Open-addressed hash table (64 KiB) for deeper non-transparent transitions.
  readonly dictionary = new Uint32Array(HASH_SIZE);
  readonly usedSlots = new Uint16Array(MAX_CODES);
  usedCount = 0;
  // 4 KiB per-code non-zero flag indicating at least one child in `dictionary`.
  readonly hasHashChild = new Uint8Array(MAX_CODES);
  readonly block = new Uint8Array(255);

  clear(clearTrans: boolean): void {
    const { dictionary, usedSlots } = this;
    for (let i = 0; i < this.usedCount; i++) {
      dictionary[usedSlots[i] ?? 0] = 0;
    }
    this.usedCount = 0;
    this.hasHashChild.fill(0);
    this.rootPairs.fill(0);
    if (clearTrans) this.transChild.fill(0);
  }
}
