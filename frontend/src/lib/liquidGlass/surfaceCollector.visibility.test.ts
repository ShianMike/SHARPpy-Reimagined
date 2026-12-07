// @vitest-environment jsdom
import { expect, it } from "vitest";
import { collectLiquidPanels } from "./surfaceCollector";
import { registerGlassSurface } from "./surfaceRegistry";

function registerPanel(onCleanup: (cleanup: () => void) => void, rect: DOMRect) {
  const panel = document.createElement("div");
  panel.style.opacity = "1";
  panel.getBoundingClientRect = () => rect;
  document.body.appendChild(panel);
  const unregister = registerGlassSurface(panel, "floating");
  onCleanup(() => {
    unregister();
    panel.remove();
  });
  return panel;
}

it.for([
  { edge: "left", x: -20, y: 40, dx: 0.25, dy: 0 },
  { edge: "top", x: 40, y: -20, dx: 0, dy: 0.25 },
  { edge: "right", x: 120, y: 40, dx: -0.25, dy: 0 },
  { edge: "bottom", x: 40, y: 80, dx: 0, dy: -0.25 },
])("collects a panel after subpixel re-entry at the $edge edge", ({ x, y, dx, dy }, { onTestFinished }) => {
  const rect = new DOMRect(x, y, 20, 20);
  const panel = registerPanel(onTestFinished, rect);
  expect(collectLiquidPanels(true, 120, 80, 2).webglHidden).toEqual([panel]);

  rect.x += dx;
  rect.y += dy;
  expect(collectLiquidPanels(true, 120, 80, 2).base.map(({ element }) => element)).toEqual([panel]);

  panel.style.visibility = "hidden";
  expect(collectLiquidPanels(true, 120, 80, 2).base).toEqual([]);
});

it.for(["width", "height"] as const)("collects a panel as soon as its %s reaches the minimum", (dimension, { onTestFinished }) => {
  const rect = new DOMRect(40, 40, 20, 20);
  rect[dimension] = 1.75;
  const panel = registerPanel(onTestFinished, rect);
  expect(collectLiquidPanels(true, 120, 80, 2).webglHidden).toEqual([panel]);

  rect[dimension] = 2;
  expect(collectLiquidPanels(true, 120, 80, 2).base.map(({ element }) => element)).toEqual([panel]);
});
