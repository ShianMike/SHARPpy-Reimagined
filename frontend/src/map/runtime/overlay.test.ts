// @vitest-environment jsdom
import type { MapLibreOverlayProps } from "@deck.gl/maplibre";
import type { Device } from "@luma.gl/core";
import type { Map as MapLibreMap } from "maplibre-gl";
import { afterEach, expect, it, vi } from "vitest";
import { useMapStore } from "../../stores/mapStore";
import { createOverlay } from "./overlay";

const mock = vi.hoisted(() => {
  const props: MapLibreOverlayProps = {};
  return { props, remove: vi.fn(), pickObject: vi.fn<(params: unknown) => unknown>(), setProps: vi.fn() };
});
vi.mock("@deck.gl/maplibre", () => ({ MapLibreOverlay: class {
  constructor(props: MapLibreOverlayProps) { mock.props = props; }
  onRemove(map: MapLibreMap) { mock.remove(map); }
  pickObject(params: unknown): unknown { return mock.pickObject(params); }
  setProps(props: MapLibreOverlayProps) { mock.setProps(props); }
} }));

const saved = useMapStore.getState();
afterEach(() => { useMapStore.setState(saved, true); mock.remove.mockReset(); mock.pickObject.mockReset(); mock.setProps.mockReset(); });

it.each(["mercator", "globe"] as const)("keeps the %s framebuffer synchronized with MapLibre's drawing buffer", (projection) => {
  useMapStore.setState({ projection, view: "map" });
  const canvas = { width: 1543, height: 1049 };
  const context = { canvas, setDrawingBufferSize: vi.fn() };
  createOverlay({ pickingRadius: 6, useDevicePixels: 1 }, {
    onHover: vi.fn(), onClick: vi.fn(), onAfterRender: vi.fn(), onError: vi.fn(),
  });
  const device = { getDefaultCanvasContext: () => context } as unknown as Device;
  mock.props.onDeviceInitialized?.(device);
  const render = { device, gl: {} as WebGL2RenderingContext };
  mock.props.onBeforeRender?.(render);
  // Export raises pixel density without a CSS resize; the old width must not clip the weather.
  canvas.width = 1920; canvas.height = 1305;
  mock.props.onBeforeRender?.(render);
  canvas.width = 1543; canvas.height = 1049;
  mock.props.onBeforeRender?.(render);
  expect(context.setDrawingBufferSize.mock.calls).toEqual(projection === "mercator"
    ? [[1543, 1049], [1920, 1305], [1543, 1049]] : []);
});

it.each(["mercator", "globe"] as const)("releases the %s canvas observers after layers, even when removal fails", (projection) => {
  useMapStore.setState({ projection, view: "map" });
  const calls: string[] = [];
  const canvas = { destroy: vi.fn(() => { calls.push("canvas observers stopped"); }) };
  const overlay = createOverlay({ pickingRadius: 6, useDevicePixels: 1 }, {
    onHover: vi.fn(), onClick: vi.fn(), onAfterRender: vi.fn(), onError: vi.fn(),
  });
  expect(mock.props.interleaved).toBe(projection === "mercator");
  expect(mock.props.onDeviceInitialized).toBeTypeOf("function");
  mock.props.onDeviceInitialized?.({ getDefaultCanvasContext: () => canvas } as unknown as Device);
  const map = { getCanvas: () => canvas } as unknown as MapLibreMap;
  mock.remove.mockImplementation(() => { calls.push("layers finalized"); });
  overlay.onRemove(map);
  expect(mock.remove).toHaveBeenCalledWith(map);
  expect(calls).toEqual(["layers finalized", "canvas observers stopped"]);
  overlay.onRemove(map);
  expect(canvas.destroy).toHaveBeenCalledTimes(1);

  // A partly removed control must not leave its media-query listener retaining the old map.
  mock.props.onDeviceInitialized?.({ getDefaultCanvasContext: () => canvas } as unknown as Device);
  mock.remove.mockImplementation(() => { throw new Error("layer cleanup failed"); });
  expect(() => { overlay.onRemove(map); }).toThrow("layer cleanup failed");
  expect(canvas.destroy).toHaveBeenCalledTimes(2);
});

it("toggles deckPicker._pickable without calling overlay.setProps when deckPicker exists, falling back when absent", () => {
  useMapStore.setState({ projection: "mercator", view: "map" });
  const overlay = createOverlay({ pickingRadius: 6, useDevicePixels: 1 }, {
    onHover: vi.fn(), onClick: vi.fn(), onAfterRender: vi.fn(), onError: vi.fn(),
  });
  const deckPickerSetProps = vi.fn();
  const order: string[] = [];
  mock.pickObject.mockImplementation(() => { order.push("pick"); return { index: 1 }; });
  deckPickerSetProps.mockImplementation((props: { _pickable: boolean }) => { order.push(`picker:${String(props._pickable)}`); });
  mock.setProps.mockImplementation((props: { _pickable?: boolean }) => { order.push(`overlay:${String(props._pickable)}`); });

  (overlay as unknown as { _deck?: { deckPicker?: { setProps: typeof deckPickerSetProps } } })._deck = {
    deckPicker: { setProps: deckPickerSetProps },
  };
  expect(overlay.pickObject({ x: 10, y: 20 })).toEqual({ index: 1 });
  expect(order).toEqual(["picker:true", "pick", "picker:false"]);
  expect(mock.setProps).not.toHaveBeenCalled();

  order.length = 0;
  delete (overlay as unknown as { _deck?: unknown })._deck;
  overlay.pickObject({ x: 15, y: 25 });
  expect(order).toEqual(["overlay:true", "pick", "overlay:false"]);
});
