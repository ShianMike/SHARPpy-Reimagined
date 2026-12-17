// @vitest-environment jsdom
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import outlookFixture from "@contracts/public/map/outlook.cat.json";
import { afterEach, expect, it, vi } from "vitest";
import { parseSpcOutlook } from "../../lib/contracts/map";
import { useAppStore } from "../../stores/appStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { useMapStore } from "../../stores/mapStore";
import tokensCss from "../../styles/tokens.css?raw";
import { cssTokenReader } from "../../test/cssTokens";
import { readCanvasTokens } from "../canvasTokens";
import { StationScene } from "./stationScene";

afterEach(() => {
  vi.unstubAllEnvs();
  useMapStore.setState(useMapStore.getInitialState(), true);
  useAppStore.setState(useAppStore.getInitialState(), true);
  useForecastDrawingStore.setState(useForecastDrawingStore.getInitialState(), true);
});

it("hides wpc-winter during forecast drawing and treats visible wpc-winter as shown weather", () => {
  vi.stubEnv("MODE", "fixture");
  useAppStore.getState().setActiveWorkspace("map");
  useMapStore.setState({ view: "map" });
  useMapStore.getState().setLayerVisible("wpc-winter", true);
  const read = cssTokenReader(tokensCss);
  const scene = new StationScene({ setProps: vi.fn() } as unknown as MapLibreOverlay,
    readCanvasTokens(read), read("--font-mono"), 0, vi.fn());
  const outlook = parseSpcOutlook(outlookFixture).outlook;
  if (outlook === null) throw new Error("Missing outlook fixture");
  scene.setData({ outlooks: { winter: outlook } });

  scene.render();
  expect(scene.shownLayerIds.some((id) => id.startsWith("wpc-winter"))).toBe(true);
  expect(scene.shownLayerIds).toContain("boundaries-coastline");

  useMapStore.getState().setLayerVisible("wpc-winter", false);
  scene.render();
  expect(scene.shownLayerIds).not.toContain("boundaries-coastline");

  useMapStore.getState().setLayerVisible("wpc-winter", true);
  useForecastDrawingStore.getState().setEnabled(true);
  scene.render();
  expect(scene.shownLayerIds.some((id) => id.startsWith("wpc-winter"))).toBe(false);
});
