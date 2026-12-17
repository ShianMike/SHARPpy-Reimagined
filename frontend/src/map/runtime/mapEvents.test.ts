import type { Map as MapLibreMap } from "maplibre-gl";
import { describe, expect, it, vi } from "vitest";
import { attachMapEvents } from "./mapEvents";

describe("attachMapEvents", () => {
  const noopHandlers = () => ({
    loaded: vi.fn(),
    styleLoaded: vi.fn(),
    sourceLoaded: vi.fn(),
    contextLost: vi.fn(),
    dragStart: vi.fn(),
    dragEnd: vi.fn(),
    error: vi.fn(),
  });

  it("resolves missing sprites via setMissingStyleImageResolver before styleimagemissing", () => {
    const handlers = new Map<string, (event: unknown) => void>();
    const existing = new Set<string>();
    const addImage = vi.fn((id: string) => { existing.add(id); });
    let resolver: ((id: string) => void | Promise<void>) | null = null;
    const setMissingStyleImageResolver = vi.fn((next: ((id: string) => void | Promise<void>) | null) => {
      resolver = next;
    });
    const fakeMap = {
      on: (event: string, listener: (payload: unknown) => void) => { handlers.set(event, listener); },
      hasImage: vi.fn((id: string) => existing.has(id)),
      addImage,
      setMissingStyleImageResolver,
    } as unknown as MapLibreMap;

    attachMapEvents(fakeMap, noopHandlers());

    expect(setMissingStyleImageResolver).toHaveBeenCalledTimes(1);
    const activeResolver = resolver as ((id: string) => void) | null;
    activeResolver?.("circle-11");
    handlers.get("styleimagemissing")?.({ id: "circle-11" });
    activeResolver?.("");
    expect(addImage).toHaveBeenCalledTimes(1);
    expect(addImage).toHaveBeenCalledWith("circle-11", {
      width: 1,
      height: 1,
      data: new Uint8Array(4),
    });
  });

  it("registers a 1x1 transparent fallback image once for missing sprites on styleimagemissing", () => {
    const handlers = new Map<string, (event: unknown) => void>();
    const existing = new Set<string>();
    const addImage = vi.fn((id: string) => { existing.add(id); });
    const fakeMap = {
      on: (event: string, listener: (payload: unknown) => void) => { handlers.set(event, listener); },
      hasImage: vi.fn((id: string) => existing.has(id)),
      addImage,
    } as unknown as MapLibreMap;

    attachMapEvents(fakeMap, noopHandlers());

    const missing = handlers.get("styleimagemissing");
    expect(missing).toBeDefined();
    missing?.({ id: "circle-11" });
    missing?.({ id: "circle-11" });
    missing?.({ id: "" });
    expect(addImage).toHaveBeenCalledTimes(1);
    expect(addImage).toHaveBeenCalledWith("circle-11", {
      width: 1,
      height: 1,
      data: new Uint8Array(4),
    });
  });
});
