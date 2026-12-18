import { afterEach, describe, expect, it, vi } from "vitest";
import { decodePackedGrid } from "./packedGrid";

const wind = { max: 359, mask: 511, missing: 65535 };

afterEach(() => { vi.unstubAllGlobals(); });

describe.each([true, false])("packed grids with native decoding %s", (native) => {
  it("retains speed bits, the missing sentinel and little-endian cell order", () => {
    const raw = new Uint8Array([103, 255, 255, 255, 0, 1]);
    const fromBase64 = vi.fn(() => raw);
    vi.stubGlobal("Uint8Array", class extends Uint8Array {
      static fromBase64 = native ? fromBase64 : undefined;
    });
    const values = decodePackedGrid(btoa(String.fromCharCode(...raw)), 3, wind);
    expect(values).toEqual(new Uint16Array([0xff67, 0xffff, 256]));
    if (native && new Uint8Array(new Uint16Array([1]).buffer)[0] === 1) {
      expect(values instanceof Uint16Array && values.buffer).toBe(raw.buffer);
      expect(fromBase64).toHaveBeenCalledOnce();
    }
  });

  it("rejects partial words, invalid directions and codes past the palette", () => {
    const fromBase64 = (text: string) => {
      if (text === "!bad") throw new SyntaxError();
      return Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    };
    vi.stubGlobal("Uint8Array", class extends Uint8Array {
      static fromBase64 = native ? fromBase64 : undefined;
    });
    expect(decodePackedGrid("AA==", 1, wind)).toBe("size");
    expect(decodePackedGrid("aAE=", 1, wind)).toBe("value");
    expect(decodePackedGrid("//8=", 1, { max: 65534 })).toBe("value");
    expect(decodePackedGrid("//8=", 1, { max: 65535 })).toEqual(new Uint16Array([65535]));
    expect(() => decodePackedGrid("!bad", 1, wind)).toThrow(expect.objectContaining({ name: "InvalidCharacterError" }));

    // Exercise both the 4-cell unrolled path and trailing cells (count = 7) with valid and out-of-range codes.
    const seven = new Uint16Array([0, 10, 20, 30, 40, 50, 511]);
    const sevenB64 = btoa(String.fromCharCode(...new Uint8Array(seven.buffer)));
    expect(decodePackedGrid(sevenB64, 7, { max: 511 })).toEqual(seven);
    expect(decodePackedGrid(sevenB64, 7, { max: 65535 })).toEqual(seven);
    expect(decodePackedGrid(sevenB64, 7, { max: 510 })).toBe("value");
    const badEarly = new Uint16Array([0, 512, 20, 30, 40, 50, 60]);
    expect(decodePackedGrid(btoa(String.fromCharCode(...new Uint8Array(badEarly.buffer))), 7, { max: 511 })).toBe("value");
  });
});
