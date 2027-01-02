// @vitest-environment jsdom
import fixture from "@contracts/public/map/alerts.json";
import { WebMercatorViewport, type PickingInfo } from "@deck.gl/core";
import { afterEach, expect, it } from "vitest";
import { parseWeatherAlerts } from "../../lib/contracts/weatherAlerts";
import { useMapStore } from "../../stores/mapStore";
import { useHoverStore } from "../hover/hoverStore";
import { clickFromPick, hoverFromPick } from "../runtime/stationScene";
import { layerInView, LAYER_IDS } from "./registry";
import { buildAlertLayers, type AlertShape } from "./WeatherAlertLayer";

afterEach(() => {
  useHoverStore.setState(useHoverStore.getInitialState(), true);
  useMapStore.setState(useMapStore.getInitialState(), true);
});

it("keeps forecast context separate from live layers even with old saved visibility", () => {
  for (const id of LAYER_IDS) {
    if (["warnings", "watches", "radar", "satellite", "spotter-network"].includes(id)) {
      expect(layerInView(id, "live")).toBe(true);
      expect(layerInView(id, "map")).toBe(false);
    } else if (id.startsWith("spc-") || id === "wpc-ero" || id === "model-field") {
      expect(layerInView(id, "map")).toBe(true);
      expect(layerInView(id, "live")).toBe(false);
    } else if (id === "storm-reports" || id === "surface-plots") {
      expect(layerInView(id, "map")).toBe(true);
      expect(layerInView(id, "live")).toBe(true);
    }
  }
});

it("preserves official polygons and colours and shares buffers", () => {
  const context = { alerts: parseWeatherAlerts(fixture).alerts };
  const [warning] = buildAlertLayers("warning", context, { visible: true, opacity: 0.7 });
  const [watch] = buildAlertLayers("watch", context, { visible: false, opacity: 1 });
  const [again] = buildAlertLayers("warning", context, { visible: false, opacity: 0.2 });
  expect(warning?.props.opacity).toBe(0.7);
  expect(watch?.props.visible).toBe(false);
  expect(warning?.props.data).toBe(again?.props.data);
  const shape = (warning?.props.data as AlertShape[])[0];
  expect(shape?.colour).toEqual([255, 0, 0, 255]);
  expect(shape?.polygon).toEqual(fixture.alerts[0]?.polygons[0]);
});

it("skips distant regions for drawing and clicking and restores them as the camera moves", () => {
  const source = parseWeatherAlerts(fixture).alerts[0];
  if (!source) throw new Error("Missing warning fixture");
  const alertAt = (id: string, x: number) => ({ ...source, id, polygons: [[[[x, 38], [x + 1, 38], [x, 39], [x, 38]]]] as const });
  const west = alertAt("west", -122), east = alertAt("east", -72), overlap = alertAt("overlap", -122);
  const alerts = [west, east, overlap];
  const layers = buildAlertLayers("warning", { alerts }, { visible: true, opacity: 1 });
  const visible = (longitude: number, isPicking = false) => {
    const viewport = new WebMercatorViewport({ width: 800, height: 600, longitude, latitude: 38, zoom: 6 });
    return layers.filter((layer) => layer.filterSubLayer({ viewport, layer, isPicking, renderPass: isPicking ? "picking:query" : "screen" }))
      .flatMap((layer) => (layer.props.data as AlertShape[]).map(({ alert }) => alert.id));
  };
  expect(visible(-122)).toEqual(["west", "overlap"]);
  expect(visible(-72, true)).toEqual(["east"]);
  expect(visible(238)).toEqual(["west", "overlap"]);
  expect(visible(-96)).toEqual([]);
});

it("retains buffers across unchanged minutes and only rebuilds the affected region on an update", () => {
  const source = parseWeatherAlerts(fixture).alerts[0];
  if (!source) throw new Error("Missing warning fixture");
  const other = { ...source, id: "island", polygons: [[[[-155, 19], [-154, 19], [-155, 20], [-155, 19]]]] as const };
  const data = (island = other) => buildAlertLayers("warning", { alerts: [{ ...source }, island] }, { visible: true, opacity: 1 })
    .map((layer) => layer.props.data as AlertShape[]);
  const initial = data();
  expect(initial).toHaveLength(2);
  data({ ...other }).forEach((batch, index) => { expect(batch).toBe(initial[index]); });
  const next = data({ ...other, colour: "#00FF00" });
  const region = next.findIndex((batch) => batch[0]?.alert.id === "island");
  expect(next[region]).not.toBe(initial[region]);
  expect(next[region]?.[0]?.colour).toEqual([0, 255, 0, 255]);
  expect(next[1 - region]).toBe(initial[1 - region]);
});

it.each(["warning", "watch"] as const)("only pins a %s on click and keeps radar hover available", (kind) => {
  useMapStore.setState({ view: "live" });
  const alert = parseWeatherAlerts(fixture).alerts.find((item) => item.kind === kind);
  const layer = kind === "warning" ? "warnings" : "watches";
  for (const id of [layer, `${layer}-fill`, `${layer}-stroke`, `${layer}-2-fill`, `${layer}-2-stroke`]) {
    const pick = { layer: { id }, object: { alert }, x: 100, y: 50, coordinate: [-97, 35] } as unknown as PickingInfo;
    hoverFromPick(pick, 1, { left: 20, top: 10 });
    expect(useHoverStore.getState()).toMatchObject({ outlook: null, pinned: null, pointer: { longitude: -97, latitude: 35 } });
    clickFromPick(pick, 1);
    useHoverStore.getState().clear(true);
    expect(useHoverStore.getState()).toMatchObject({ pinned: { kind: "alert", panel: 1, id: alert?.id, point: [-97, 35] }, pointer: null });
    clickFromPick({ object: null } as PickingInfo, 1);
    expect(useHoverStore.getState().pinned?.kind).toBe("alert");
    useHoverStore.getState().pin(null);
  }
});
