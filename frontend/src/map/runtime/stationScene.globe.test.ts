// @vitest-environment jsdom
import type { Layer } from "@deck.gl/core";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import stationFixture from "@contracts/public/stations.catalog.full.json";
import { useAppStore } from "../../stores/appStore";
import { useMapStore } from "../../stores/mapStore";
import tokensCss from "../../styles/tokens.css?raw";
import { cssTokenReader } from "../../test/cssTokens";
import type { Station } from "../../types/contracts";
import type { ContourLines } from "../../types/map";
import { readCanvasTokens } from "../canvasTokens";
import { StationScene } from "./stationScene";
import { ScatterplotLayer } from "@deck.gl/layers";
import type { Map as MapLibreMap } from "maplibre-gl";
import { afterEach, expect, it, vi } from "vitest";
import { projectMapPoint } from "../labels/surfacePlotLayout";
import { withGlobeHorizon } from "../layers/SurfacePlotLayer";

afterEach(() => {
  useMapStore.setState(useMapStore.getInitialState(), true);
  useAppStore.setState(useAppStore.getInitialState(), true);
});

it("rejects far-side points that round-trip to another location on a globe projection", () => {
  const map = {
    project: ([lon]: [number, number]) => lon > 0 ? { x: 250, y: 200 } : { x: 100, y: 120 },
    unproject: ({ x }: { x: number; y: number }) => x === 250 ? { lng: -95, lat: 35 } : { lng: -97, lat: 35 },
  } as unknown as MapLibreMap;

  expect(projectMapPoint(map, -97, 35, true)).toEqual({ x: 100, y: 120 });
  expect(projectMapPoint(map, 85, -35, true)).toBeNull();
  expect(projectMapPoint(map, 85, -35, false)).toEqual({ x: 250, y: 200 });
});

it("adds the globe horizon extension and depth overrides once per layer", () => {
  const base = new ScatterplotLayer({ id: "stations", data: [] });
  const wrapped = withGlobeHorizon(base);
  const rewrapped = withGlobeHorizon(wrapped);

  expect(wrapped.props.extensions).toHaveLength(1);
  expect(wrapped.props.parameters).toEqual({ cullMode: "none", depthCompare: "always", depthWriteEnabled: false });
  expect(rewrapped.props.extensions).toHaveLength(1);
});

it.each(["mercator", "globe"] as const)("clips station and selection marks by their centers only on the globe (%s)", (projection) => {
  useMapStore.setState({ projection });
  useMapStore.getState().setLayerVisible("stations", true);
  useAppStore.getState().setActiveWorkspace("map");
  const station = stationFixture.stations[0] as Station;
  const submit = vi.fn<(props: { layers: Layer[] }) => void>();
  const read = cssTokenReader(tokensCss);
  const scene = new StationScene({ setProps: submit } as unknown as MapLibreOverlay,
    readCanvasTokens(read), read("--font-mono"), 0, vi.fn());
  scene.setStations([station]);
  const check = (...ids: string[]) => {
    scene.render();
    const layers = submit.mock.lastCall?.[0].layers ?? [];
    for (const id of ids) {
      const mark = layers.find((layer) => layer.id === id);
      expect(mark).toBeInstanceOf(ScatterplotLayer);
      if (projection === "globe") {
        expect(mark?.props).toMatchObject({ billboard: true });
        expect(mark?.props.extensions).toHaveLength(1);
      } else {
        expect(mark?.props.extensions).toHaveLength(0);
      }
    }
  };
  useAppStore.getState().selectStation(station.id);
  check("stations", "selection-marker", "selection-halo");
  useAppStore.getState().selectPoint({ latitude: 42, longitude: 6 });
  check("selection-point");
});

it("resamples the visible wind grid when a globe turns inside unchanged geographic bounds", () => {
  const read = cssTokenReader(tokensCss);
  const scene = new StationScene({ setProps: vi.fn() } as unknown as MapLibreOverlay,
    readCanvasTokens(read), read("--font-mono"), 0, vi.fn());
  useMapStore.setState({ projection: "globe", view: "map" });
  const project = vi.fn(() => ({ x: 200, y: 200 }));
  let lng = 0;
  const map = { getBounds: () => ({ getWest: () => -180, getEast: () => 180, getSouth: () => -60, getNorth: () => 90 }),
    getCanvas: () => ({ clientWidth: 800, clientHeight: 600 }), getZoom: () => 2, getBearing: () => 0, getPitch: () => 0,
    getCenter: () => ({ lng, lat: 65 }), project } as unknown as MapLibreMap;
  const wind = { width: 1, height: 1, bounds: { west: 0, east: 1, south: 60, north: 61 }, data: new Uint16Array(1) };
  scene.setData({ contours: { wind, segments: [] } as unknown as ContourLines });
  scene.updateLabels(map);
  project.mockClear();
  scene.updateLabels(map);
  expect(project).not.toHaveBeenCalled();
  lng = 35;
  scene.updateLabels(map);
  expect(project).toHaveBeenCalled();
});
