// @vitest-environment jsdom
import fixture from "@contracts/public/map/alerts.json";
import type { PickingInfo } from "@deck.gl/core";
import { afterEach, expect, it } from "vitest";
import { parseWeatherAlerts } from "../../lib/contracts/weatherAlerts";
import { useMapStore } from "../../stores/mapStore";
import { useHoverStore } from "../hover/hoverStore";
import { clickFromPick, hoverFromPick } from "../runtime/stationScene";
import { layerInView, LAYER_IDS, type LayerBuildContext } from "./registry";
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
  const context = { alerts: parseWeatherAlerts(fixture).alerts } as LayerBuildContext;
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

it.each(["warning", "watch"] as const)("only pins a %s on click and keeps radar hover available", (kind) => {
  useMapStore.setState({ view: "live" });
  const alert = parseWeatherAlerts(fixture).alerts.find((item) => item.kind === kind);
  const layer = kind === "warning" ? "warnings" : "watches";
  for (const id of [layer, `${layer}-fill`, `${layer}-stroke`]) {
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
