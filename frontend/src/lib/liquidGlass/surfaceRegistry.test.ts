// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { registerGlassSurface, subscribeSurfaceRegistry } from "./surfaceRegistry";

afterEach(() => { vi.unstubAllGlobals(); });

it("refreshes resized popovers and observes only the current registrations while glass is active", () => {
  const observe = vi.fn(), unobserve = vi.fn(), disconnect = vi.fn();
  let resize: (() => void) | undefined;
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: () => void) { resize = callback; }
    observe = observe;
    unobserve = unobserve;
    disconnect = disconnect;
  });
  const preview = document.createElement("section"), menu = document.createElement("div");
  const previous = registerGlassSurface(preview, "popover");
  const render = vi.fn(), stop = subscribeSurfaceRegistry(render);
  const current = registerGlassSurface(preview, "popover");
  const close = registerGlassSurface(menu, "popover");
  try {
    expect(observe.mock.calls).toEqual([[preview, { box: "border-box" }], [menu, { box: "border-box" }]]);
    previous();
    expect(unobserve).not.toHaveBeenCalled();
    render.mockClear();
    preview.textContent = "A longer forecast description wraps to another line";
    resize?.();
    expect(render).toHaveBeenCalledOnce();
    current();
    expect(unobserve).toHaveBeenCalledWith(preview);
    stop();
    expect(disconnect).toHaveBeenCalledOnce();
    resize?.();
    expect(render).toHaveBeenCalledTimes(2);
  } finally {
    stop();
    current();
    close();
  }
});
