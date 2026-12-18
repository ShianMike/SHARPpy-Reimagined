// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { LiquidGlassRenderer } from "./renderer";
import { classifyMutation, isGeometryTransition, isRelevantMotionTarget } from "./motionTargets";
import { PanelFingerprint } from "./panelFingerprint";
import { collectLiquidPanels, panelGeometryStale } from "./surfaceCollector";
import type { LiquidPanelSnapshot } from "./surfaceCollector";
import { registerGlassSurface } from "./surfaceRegistry";

function snapshot(overrides: Partial<LiquidPanelSnapshot> = {}): LiquidPanelSnapshot {
  return {
    element: document.createElement("div"),
    layer: "base",
    cx: 100,
    cy: 200,
    halfW: 50,
    halfH: 30,
    radius: 18,
    opacity: 0.8,
    elevation: 1,
    ...overrides,
  };
}

describe("PanelFingerprint", () => {
  it("matches identical panels and detects geometry, opacity, elevation, and count changes", () => {
    const fp = new PanelFingerprint();
    const panels = [snapshot(), snapshot({ cx: 400.25, elevation: 2 })];
    fp.update(panels);
    expect(fp.matches(panels)).toBe(true);
    expect(fp.matches([snapshot(), snapshot({ cx: 400.25, elevation: 2 })])).toBe(true);

    expect(fp.matches([snapshot({ cx: 100.02 }), snapshot({ cx: 400.25, elevation: 2 })])).toBe(false);
    expect(fp.matches([snapshot(), snapshot({ cx: 400.25, elevation: 1 })])).toBe(false);
    expect(fp.matches([snapshot(), snapshot({ cx: 400.25, opacity: 0.8001, elevation: 2 })])).toBe(false);
    expect(fp.matches([snapshot()])).toBe(false);
    expect(fp.matches([snapshot(), snapshot({ cx: 400.25, elevation: 2 }), snapshot()])).toBe(false);

    fp.reset();
    expect(fp.matches(panels)).toBe(false);
  });

  it("keeps sub-quantum drift stable like the previous fixed-decimal keys", () => {
    const fp = new PanelFingerprint();
    fp.update([snapshot({ cx: 100.004 })]);
    expect(fp.matches([snapshot({ cx: 100.0049 })])).toBe(true);
    expect(fp.matches([snapshot({ cx: 100.02 })])).toBe(false);
    fp.update([snapshot({ opacity: 0.80004 })]);
    expect(fp.matches([snapshot({ opacity: 0.800049 })])).toBe(true);
    expect(fp.matches([snapshot({ opacity: 0.8001 })])).toBe(false);
  });
});

describe("isRelevantMotionTarget", () => {
  const cleanups: (() => void)[] = [];

  afterEach(() => {
    while (cleanups.length > 0) cleanups.pop()?.();
  });

  it("accepts registered surfaces, glass ancestors, and glass descendants but filters unrelated paint work", () => {
    const surface = document.createElement("div");
    document.body.appendChild(surface);
    const unregister = registerGlassSurface(surface, "floating");
    cleanups.push(() => { unregister(); surface.remove(); });

    expect(isRelevantMotionTarget(surface)).toBe(true);

    const ancestor = document.createElement("div");
    ancestor.appendChild(surface);
    document.body.appendChild(ancestor);
    cleanups.push(() => { ancestor.remove(); });
    expect(isRelevantMotionTarget(ancestor)).toBe(true);

    const glass = document.createElement("div");
    glass.setAttribute("data-material", "glass");
    document.body.appendChild(glass);
    cleanups.push(() => { glass.remove(); });
    const child = document.createElement("span");
    glass.appendChild(child);
    expect(isRelevantMotionTarget(child)).toBe(true);

    const unrelated = document.createElement("div");
    document.body.appendChild(unrelated);
    cleanups.push(() => { unrelated.remove(); });
    expect(isRelevantMotionTarget(unrelated)).toBe(false);

    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    document.body.appendChild(svg);
    cleanups.push(() => { svg.remove(); });
    expect(isRelevantMotionTarget(svg)).toBe(false);
    expect(isRelevantMotionTarget(document.createTextNode(""))).toBe(false);

    const tooltip = document.createElement("div");
    tooltip.setAttribute("role", "tooltip");
    tooltip.style.opacity = "1";
    tooltip.getBoundingClientRect = () => new DOMRect(10, 10, 100, 40);
    document.body.appendChild(tooltip);
    const unregTooltip = registerGlassSurface(tooltip, "popover");
    cleanups.push(() => { unregTooltip(); tooltip.remove(); });
    expect(isRelevantMotionTarget(tooltip)).toBe(false);
    expect(collectLiquidPanels(true, 1280, 800, 1).cssOnly).toContain(tooltip);

    const paintEvent = Object.assign(new Event("transitionrun"), { propertyName: "background-color" });
    Object.defineProperty(paintEvent, "target", { value: child });
    expect(isGeometryTransition(paintEvent)).toBe(false);

    const childOpacityEvent = Object.assign(new Event("transitionrun"), { propertyName: "opacity" });
    Object.defineProperty(childOpacityEvent, "target", { value: child });
    expect(isGeometryTransition(childOpacityEvent)).toBe(false);

    const rootWidthEvent = Object.assign(new Event("transitionrun"), { propertyName: "width" });
    Object.defineProperty(rootWidthEvent, "target", { value: glass });
    expect(isGeometryTransition(rootWidthEvent)).toBe(true);

    expect(classifyMutation({ type: "attributes", target: child } as unknown as MutationRecord)).toBe("probe");
    expect(classifyMutation({ type: "attributes", target: glass } as unknown as MutationRecord)).toBe("dirty");
  });
});

describe("panelGeometryStale", () => {
  it("detects panel movement but tolerates sub-pixel drift", () => {
    const makeCollected = (left: number, top: number) => {
      const element = document.createElement("div");
      element.getBoundingClientRect = () => new DOMRect(left, top, 120, 80);
      const panel = snapshot({ element, cx: 520, cy: 720, halfW: 120, halfH: 80 });
      return { base: [panel], overlay: [], webglHidden: [], hiddenRects: new Map(), cssOnly: [], hasActiveAnimations: false };
    };
    expect(panelGeometryStale(makeCollected(200, 400), 1280, 800, 2)).toBe(false);
    expect(panelGeometryStale(makeCollected(200.4, 400.3), 1280, 800, 2)).toBe(false);
    expect(panelGeometryStale(makeCollected(210, 400), 1280, 800, 2)).toBe(true);
    expect(panelGeometryStale(makeCollected(200, 380), 1280, 800, 2)).toBe(true);
  });

  it("flags a hidden panel that moved back into the viewport", () => {
    const hiddenCollected = (recordedLeft: number, recordedTop: number, nowLeft: number, nowTop: number) => {
      const element = document.createElement("div");
      element.getBoundingClientRect = () => new DOMRect(nowLeft, nowTop, 120, 80);
      const hiddenRects = new Map([[element, { left: recordedLeft, top: recordedTop, width: 120, height: 80 }]]);
      return { base: [], overlay: [], webglHidden: [element], hiddenRects, cssOnly: [], hasActiveAnimations: false };
    };
    expect(panelGeometryStale(hiddenCollected(-200, -200, -200, -200), 1280, 800, 2)).toBe(false);
    expect(panelGeometryStale(hiddenCollected(100, 100, 100, 100), 1280, 800, 2)).toBe(false);
    expect(panelGeometryStale(hiddenCollected(-200, -200, 100, 100), 1280, 800, 2)).toBe(true);
    expect(panelGeometryStale(hiddenCollected(100, 100, 110, 100), 1280, 800, 2)).toBe(true);
    expect(panelGeometryStale(hiddenCollected(-120, 100, -119.25, 100), 1280, 800, 2)).toBe(true);
    expect(panelGeometryStale(hiddenCollected(100, -80, 100, -79.25), 1280, 800, 2)).toBe(true);
    expect(panelGeometryStale(hiddenCollected(-130, 100, -129.5, 100), 1280, 800, 2)).toBe(false);
  });

  it("clears the 2D overlay canvas on context loss or empty panels", () => {
    const base = document.createElement("canvas");
    const overlay = document.createElement("canvas");
    overlay.width = 400; overlay.height = 300;
    const clearRect = vi.fn();
    const gl = {
      isContextLost: () => false,
      createProgram: () => ({}), createShader: () => ({}), shaderSource: () => undefined,
      compileShader: () => undefined, getShaderParameter: () => true, attachShader: () => undefined,
      linkProgram: () => undefined, getProgramParameter: () => true, deleteShader: () => undefined,
      getUniformLocation: () => ({}), createVertexArray: () => ({}), createTexture: () => ({}),
      bindTexture: () => undefined, texParameteri: () => undefined, deleteTexture: () => undefined,
      createFramebuffer: () => ({}), deleteFramebuffer: () => undefined,
      deleteProgram: () => undefined, deleteVertexArray: () => undefined,
    } as unknown as WebGL2RenderingContext;
    vi.spyOn(base, "getContext").mockReturnValue(gl);
    vi.spyOn(overlay, "getContext").mockReturnValue({ clearRect } as unknown as CanvasRenderingContext2D);
    const renderer = new LiquidGlassRenderer(base);
    renderer.resize(400, 300);
    expect(renderer.renderFrame([], [], overlay, { dpr: 1, darkMode: true, quality: 1, keyFillAngle: 0, mapBgRgb: [0, 0, 0] })).toBe(false);
    expect(clearRect).toHaveBeenCalledWith(0, 0, 400, 300);
    renderer.dispose();
    vi.restoreAllMocks();
  });
});
