// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { trackPopoverViewport } from "./popoverViewport";

afterEach(() => { vi.unstubAllGlobals(); });

it("tracks a panned keyboard viewport, leaves pinch zoom alone and detaches on close", () => {
  const viewport = Object.assign(new EventTarget(), { height: 800, offsetTop: 0, scale: 1 });
  vi.stubGlobal("visualViewport", viewport);
  const dialog = document.createElement("section");
  const place = vi.fn();
  const stop = trackPopoverViewport(dialog, place);
  expect(dialog.style.getPropertyValue("--viewport-height")).toBe("800px");
  viewport.height = 342;
  viewport.dispatchEvent(new Event("resize"));
  viewport.offsetTop = 38;
  viewport.dispatchEvent(new Event("scroll"));
  expect(dialog.style.getPropertyValue("--viewport-height")).toBe("342px");
  expect(dialog.style.getPropertyValue("--viewport-top")).toBe("38px");
  viewport.scale = 2;
  viewport.dispatchEvent(new Event("resize"));
  expect(dialog.style.getPropertyValue("--viewport-height")).toBe("");
  expect(dialog.style.getPropertyValue("--viewport-top")).toBe("");
  stop();
  place.mockClear();
  viewport.dispatchEvent(new Event("resize"));
  viewport.dispatchEvent(new Event("scroll"));
  window.dispatchEvent(new Event("resize"));
  expect(place).not.toHaveBeenCalled();
});
