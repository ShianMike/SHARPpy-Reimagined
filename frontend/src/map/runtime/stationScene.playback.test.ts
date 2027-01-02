// @vitest-environment jsdom
import type { Layer } from "@deck.gl/core";
import { BitmapLayer } from "@deck.gl/layers";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import { afterEach, expect, it, vi } from "vitest";
import { useMapStore } from "../../stores/mapStore";
import tokensCss from "../../styles/tokens.css?raw";
import { cssTokenReader } from "../../test/cssTokens";
import { readCanvasTokens } from "../canvasTokens";
import type { FieldImage } from "../layers/registry";
import { StationScene } from "./stationScene";

afterEach(() => { useMapStore.setState(useMapStore.getInitialState(), true); });

it("reuses the outgoing bitmap ID for each blend and releases only the old frame", () => {
  useMapStore.getState().setLayerVisible("model-field", true);
  const read = cssTokenReader(tokensCss);
  const submit = vi.fn<(props: { layers: Layer[] }) => void>();
  const scene = new StationScene({ setProps: submit } as unknown as MapLibreOverlay,
    readCanvasTokens(read), read("--font-mono"), 0, vi.fn());
  const nextFrame = (forecastHour: number) => ({
    frame: { forecastHour }, image: { width: 2, height: 2, close: vi.fn() },
    palette: { units: "flag" }, bounds: { west: -100, east: -90, north: 40, south: 30 },
  } as unknown as FieldImage);
  const draw = () => {
    scene.render();
    return submit.mock.lastCall?.[0].layers.filter((layer): layer is BitmapLayer => layer instanceof BitmapLayer)
      .map((layer) => ({ id: layer.id, image: layer.props.image })) ?? [];
  };
  let field = nextFrame(0);
  scene.setData({ field });
  let visible = draw();
  expect(visible).toHaveLength(1);
  for (const hour of [1, 2, 3]) {
    const previousField = field;
    field = nextFrame(hour);
    scene.setData({ field, previousField, fieldMix: 0 });
    const blend = draw();
    expect(blend).toHaveLength(2);
    expect(blend[0]).toEqual(visible[0]);
    expect(blend[0]?.id).not.toEqual(blend[1]?.id);
    expect(blend[1]?.image).toBe(field.image);
    scene.setData({ fieldMix: 0.5 });
    expect(draw()).toEqual(blend);
    scene.setData({ previousField: null, fieldMix: 1 });
    visible = draw();
    expect(visible).toEqual([blend[1]]);
  }
});
