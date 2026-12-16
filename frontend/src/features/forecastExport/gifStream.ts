export interface GifFrameWrite {
  left: number;
  top: number;
  width: number;
  height: number;
  delay: number;
  transparent: boolean;
  transparentIndex: number;
  minCodeSize: number;
  indices: Uint8Array;
  unchanged: Uint8Array | null;
}

export class ByteStream {
  private buf: Uint8Array<ArrayBuffer>;
  private length = 0;

  constructor(initialCapacity = 4096) {
    this.buf = new Uint8Array(initialCapacity);
  }

  private ensure(extra: number): void {
    const needed = this.length + extra;
    if (needed <= this.buf.length) return;
    let next = this.buf.length < 1_048_576 ? this.buf.length * 2 : this.buf.length + (this.buf.length >> 1);
    if (next < needed) next = needed;
    const grown = new Uint8Array(next);
    if (this.length > 0) grown.set(this.buf.subarray(0, this.length), 0);
    this.buf = grown;
  }

  writeByte(value: number): void {
    this.ensure(1);
    this.buf[this.length++] = value;
  }

  writeUint16(value: number): void {
    this.ensure(2);
    this.buf[this.length++] = value & 0xff;
    this.buf[this.length++] = (value >>> 8) & 0xff;
  }

  writeAscii(text: string): void {
    this.ensure(text.length);
    for (let i = 0; i < text.length; i++) this.buf[this.length++] = text.charCodeAt(i);
  }

  writeBytesView(source: Uint8Array, start: number, end: number): void {
    const count = end - start;
    this.ensure(count);
    this.buf.set(source.subarray(start, end), this.length);
    this.length += count;
  }

  writeSubBlock(block: Uint8Array, len: number): void {
    if (len === 0) return;
    this.ensure(len + 1);
    const dst = this.buf;
    let outPos = this.length;
    dst[outPos++] = len;
    if (len === block.length) {
      dst.set(block, outPos);
    } else {
      for (let i = 0; i < len; i++) dst[outPos + i] = block[i] ?? 0;
    }
    this.length = outPos + len;
  }

  bytes(): Uint8Array<ArrayBuffer> { return this.buf.slice(0, this.length); }
  reset(): void { this.length = 0; }
}

export function writeGifHeader(
  out: ByteStream,
  width: number,
  height: number,
  palette: readonly (readonly number[])[],
  gctBits: number,
): void {
  out.writeAscii("GIF89a");
  out.writeUint16(width);
  out.writeUint16(height);
  out.writeByte(0x80 | (7 << 4) | (gctBits - 1));
  out.writeByte(0);
  out.writeByte(0);
  const tableSlots = 1 << gctBits;
  for (let i = 0; i < tableSlots; i++) {
    const entry = palette[i];
    out.writeByte(entry?.[0] ?? 0);
    out.writeByte(entry?.[1] ?? 0);
    out.writeByte(entry?.[2] ?? 0);
  }
  out.writeByte(0x21);
  out.writeByte(0xff);
  out.writeByte(11);
  out.writeAscii("NETSCAPE2.0");
  out.writeByte(3);
  out.writeByte(1);
  out.writeUint16(0);
  out.writeByte(0);
}
