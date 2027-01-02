// @vitest-environment jsdom
import type { FilterSpecification, LayerSpecification, LineLayerSpecification, Map as MapLibreMap, StyleSpecification } from "maplibre-gl";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import tokensCss from "../../styles/tokens.css?raw";
import { cssTokenReader } from "../../test/cssTokens";
import { readCanvasTokens } from "../canvasTokens";
import { LAYER_REGISTRY } from "../layers/descriptors";
import { applyStyleLayers, defaultLayerStates } from "../layers/registry";
import { applyBasemapLabels, applyBasemapState, applyRoadNetworkState, prepareBasemap, updateCountryLabelZoom } from "./basemapLayers";
import { basemapSourceUrl, basemapStyle, MAP_STYLE_URLS } from "./basemapStyle";
import { CONUS_BOUNDS } from "../runtime/camera";

const tokens = readCanvasTokens(cssTokenReader(tokensCss));
const style = document.createElement("style");
style.textContent = tokensCss;
beforeEach(() => { document.head.append(style); });
afterEach(() => {
  style.remove();
  vi.unstubAllEnvs();
  delete document.documentElement.dataset.theme;
  window.history.replaceState(null, "", "/");
});

it("uses SoundScopepy's original style for the resolved light and dark themes", () => {
  vi.stubEnv("MODE", "live");
  document.documentElement.dataset.theme = "light";
  expect(basemapStyle(tokens)).toBe(MAP_STYLE_URLS.light);
  document.documentElement.dataset.theme = "dark";
  expect(basemapStyle(tokens)).toBe(MAP_STYLE_URLS.dark);
});

it("keeps offline and missing-source geometry confined to fixtures", () => {
  vi.stubEnv("MODE", "fixture");
  window.history.replaceState(null, "", "/?scenario=basemap-missing");
  expect((basemapStyle(tokens) as StyleSpecification).sources.states).toMatchObject({
    type: "geojson", data: "/geo/missing-states.geojson",
  });
  vi.stubEnv("MODE", "live");
  expect(basemapSourceUrl("states")).toBe("/geo/states.geojson");
  expect(typeof basemapStyle(tokens)).toBe("string");
});

it.each(["light", "dark"])("keeps political borders over weather and inland water underneath in %s, respecting basemap opacity", (theme) => {
  document.documentElement.dataset.theme = theme;
  const canvas = document.createElement("canvas");
  const setLayoutProperty = vi.fn();
  const setPaintProperty = vi.fn();
  const layout = new Map<string, string>();
  const borderOpacity: NonNullable<LineLayerSpecification["paint"]>["line-opacity"] = ["interpolate", ["linear"], ["zoom"], 0, 0.4, 4, 1];
  const layers: LayerSpecification[] = [
    { id: "background", type: "background", paint: { "background-color": "#f8f4f0" } },
    { id: "water", type: "fill", source: "openmaptiles", "source-layer": "water", filter: ["!=", ["get", "brunnel"], "tunnel"], paint: { "fill-color": "#9ebdff" } },
    { id: "river", type: "line", source: "openmaptiles", "source-layer": "waterway", paint: { "line-opacity": 0.7 } },
    { id: "park", type: "fill", source: "openmaptiles", paint: {} },
    { id: "city", type: "symbol", source: "openmaptiles", "source-layer": "place", paint: { "icon-opacity": 0.5 } },
    { id: "boundary_state", type: "line", source: "openmaptiles", "source-layer": "boundary", filter: ["==", ["get", "admin_level"], 4], paint: { "line-width": 1, "line-color": "#aaa" } },
    { id: "boundary", type: "line", source: "openmaptiles", "source-layer": "boundary", paint: { "line-opacity": borderOpacity } },
    { id: "road-casing", type: "line", source: "openmaptiles", "source-layer": "transportation", paint: { "line-opacity": 1, "line-width": 0.5 } },
    { id: "highway_motorway_subtle", type: "line", source: "openmaptiles", "source-layer": "transportation", paint: { "line-color": "#181818", "line-width": 2 } },
    { id: "highway_name_motorway", type: "symbol", source: "openmaptiles", "source-layer": "transportation_name" },
  ];
  const paints = new Map<string, unknown>();
  setLayoutProperty.mockImplementation((id: string, _property: string, value: string) => { layout.set(id, value); });
  setPaintProperty.mockImplementation((id: string, property: string, value: unknown) => {
    paints.set(`${id}:${property}`, value);
    const layer = layers.find((item) => item.id === id);
    if (layer !== undefined) layer.paint = { ...layer.paint, [property]: value };
  });
  const addLayer = vi.fn((layer: LayerSpecification, beforeId?: string) => {
    if (beforeId === undefined) layers.push(layer);
    else layers.splice(layers.findIndex((item) => item.id === beforeId), 0, layer);
  });
  const setFilter = vi.fn((id: string, filter: NonNullable<LineLayerSpecification["filter"]>) => {
    const layer = layers.find((item): item is LineLayerSpecification => item.id === id && item.type === "line");
    if (layer !== undefined) layer.filter = filter;
  });
  const map = {
    getSource: () => ({}), getCanvas: () => canvas,
    getStyle: () => ({ layers: structuredClone(layers) }),
    moveLayer: (id: string) => {
      const index = layers.findIndex((item) => item.id === id);
      if (index < 0) throw new Error(`Cannot move missing layer ${id}`);
      const [layer] = layers.splice(index, 1); if (layer !== undefined) layers.push(layer);
    },
    getLayer: (id: string) => layers.find((item) => item.id === id),
    removeLayer: (id: string) => { layers.splice(layers.findIndex((layer) => layer.id === id), 1); },
    getLayoutProperty: (id: string) => layout.get(id),
    getPaintProperty: (id: string, property: string) => paints.get(`${id}:${property}`) ?? (layers.find((layer) => layer.id === id)?.paint as Record<string, unknown> | undefined)?.[property],
    addLayer, setFilter, setLayoutProperty, setPaintProperty,
  } as unknown as MapLibreMap;
  expect(prepareBasemap(map)).toBe("geography-shoreline");
  const order = layers.map((layer) => layer.id);
  expect(order).toContain("road-casing");
  expect(order).toContain("highway_motorway_subtle");
  expect(order).toContain("highway_name_motorway");
  expect(order.indexOf("highway_motorway_subtle")).toBeLessThan(order.indexOf("geography-shoreline"));
  expect(layers.find((layer) => layer.id === "highway_motorway_subtle")).toMatchObject({
    paint: { "line-color": theme === "dark" ? "#607584" : "#181818", "line-width": 2 },
  });
  expect(paints.get("road-casing:line-color")).toBe(theme === "dark" ? "#2c3b48" : undefined);
  expect(order.indexOf("river")).toBeLessThan(order.indexOf("geography-boundary_state-halo"));
  expect(order.indexOf("geography-boundary-halo")).toBeLessThan(order.indexOf("boundary"));
  expect(order.indexOf("boundary")).toBeLessThan(order.indexOf("city"));
  expect(layers.find((layer) => layer.id === "geography-shoreline")).toMatchObject({
    type: "line", source: "openmaptiles", "source-layer": "water",
    filter: ["all", ["!=", ["get", "brunnel"], "tunnel"], ["==", ["get", "class"], "ocean"]],
    layout: { "line-cap": "round", "line-join": "round" },
    paint: { "line-color": "#aea89c", "line-width": 2.4 },
  });
  expect(order.indexOf("geography-shoreline")).toBeLessThan(order.indexOf("geography-boundary_state-halo"));
  expect(layers.filter((layer) => layer.type === "line" && layer.id.startsWith("geography-") && ["water", "waterway"].includes(layer["source-layer"] ?? "")).map((layer) => layer.id)).toEqual(["geography-shoreline"]);
  expect(layers.find((layer) => layer.id === "geography-boundary-halo")).toMatchObject({ paint: { "line-color": theme === "dark" ? "#101e2d" : "#fffaf3" } });
  const landFilter = ["all", ["==", ["get", "admin_level"], 4], ["!=", ["get", "maritime"], 1]];
  expect(layers.find((layer) => layer.id === "boundary_state")).toMatchObject({ filter: landFilter });
  expect(layers.find((layer) => layer.id === "geography-boundary_state-halo")).toMatchObject({ filter: landFilter });
  expect(layers.find((layer) => layer.id === "boundary")).toMatchObject({ filter: ["all", true, ["!=", ["get", "maritime"], 1]] });
  expect(paints.get("boundary_state:line-width")).toEqual(["interpolate", ["linear"], ["zoom"], 3, 1.25, 8, 1.6, 14, 2]);
  expect(paints.get("background:background-color")).toBe(theme === "dark" ? "#202d38" : undefined);
  expect(paints.get("water:fill-color")).toBe(theme === "dark" ? "#101e2d" : undefined);
  if (theme === "dark") {
    expect(layers.find((layer) => layer.id === "geography-relief")).toMatchObject({ type: "raster", source: "ne2_shaded", paint: { "raster-saturation": -1, "raster-brightness-max": 0.3 } });
    expect(order.indexOf("geography-relief")).toBeLessThan(order.indexOf("water"));
  } else expect(order).not.toContain("geography-relief");
  expect(order.some((id) => id.includes("road") && id.endsWith("-halo"))).toBe(false);
  prepareBasemap(map);
  expect(setFilter).toHaveBeenCalledTimes(2);
  expect(addLayer).toHaveBeenCalledTimes(theme === "dark" ? 4 : 3);
  applyBasemapState(map, { visible: false, opacity: 0.6 });
  expect(paints.get("river:line-opacity")).toBe(0);
  expect(paints.get("geography-boundary-halo:line-opacity")).toEqual(["interpolate", ["linear"], ["zoom"], 0, ["*", 0.4, 0], 4, ["*", 1, 0]]);
  applyBasemapState(map, { visible: true, opacity: 0.6 });
  expect(canvas.style.opacity).toBe("");
  expect(paints.get("river:line-opacity")).toBe(0.42);
  expect(paints.get("city:icon-opacity")).toBe(0.3);
  expect(paints.get("boundary:line-opacity")).toEqual(["interpolate", ["linear"], ["zoom"], 0, ["*", 0.4, 0.6], 4, ["*", 1, 0.6]]);
  applyBasemapState(map, { visible: true, opacity: 1 });
  expect(paints.get("river:line-opacity")).toBe(0.7);
  expect(paints.get("boundary:line-opacity")).toEqual(borderOpacity);
  const changes = setPaintProperty.mock.calls.length;
  applyBasemapState(map, { visible: true, opacity: 1 });
  expect(setPaintProperty).toHaveBeenCalledTimes(changes);
  expect(setLayoutProperty).toHaveBeenLastCalledWith("park", "visibility", "none");
  expect(setLayoutProperty).toHaveBeenCalledTimes(1);
  expect(layers.filter((layer) => "source-layer" in layer && ["transportation", "transportation_name"].includes(layer["source-layer"] ?? ""))).toHaveLength(3);
  expect(paints.get("road-casing:line-opacity")).toBe(1);
});

it.each([
  { id: "label_country_3", type: "mercator", minzoom: 2, tinyLimit: 2 },
  { id: "place_country_major", type: "mercator", minzoom: 0, tinyLimit: 1.01 },
  { id: "place_country_major", type: "globe", minzoom: 0, tinyLimit: 0.88 },
])("limits $id to the $type panel's default view as it resizes", ({ id, type, minzoom, tinyLimit }) => {
  const country = { id, type: "symbol", source: "openmaptiles", "source-layer": "place", minzoom, maxzoom: 6 };
  const layers = [country, { ...country, id: "place_city" }, { ...country, id: "label_state" },
    { ...country, id: "label_other" }, { ...country, id: "place_country_other", source: "weather" }];
  const cameraForBounds = vi.fn(() => ({ zoom: 4.12 }));
  const setLayerZoomRange = vi.fn((_id: string, _min: number, max: number) => { country.maxzoom = max; });
  const map = {
    getStyle: () => ({ layers: structuredClone(layers) }), getSource: () => undefined, moveLayer: vi.fn(),
    getProjection: () => ({ type }), cameraForBounds, setLayerZoomRange,
  } as unknown as MapLibreMap;
  prepareBasemap(map);
  expect(cameraForBounds).toHaveBeenCalledWith(CONUS_BOUNDS);
  expect(setLayerZoomRange).toHaveBeenCalledExactlyOnceWith(id, minzoom, expect.any(Number));
  expect(country.maxzoom).toBeGreaterThan(4.12);
  expect(country.maxzoom).toBeLessThan(4.15);
  cameraForBounds.mockReturnValue({ zoom: 3.12 });
  updateCountryLabelZoom(map);
  expect(country.maxzoom).toBeGreaterThan(3.12);
  expect(country.maxzoom).toBeLessThan(3.15);
  cameraForBounds.mockReturnValue({ zoom: 0.87 });
  updateCountryLabelZoom(map);
  expect(country.maxzoom).toBeCloseTo(tinyLimit);
  cameraForBounds.mockReturnValue({ zoom: 6.4 });
  updateCountryLabelZoom(map);
  expect(country.maxzoom).toBe(6);
});

it("toggles native labels without changing weather or the style's label opacity", () => {
  const setLayoutProperty = vi.fn();
  const setPaintProperty = vi.fn();
  const layout = new Map<string, string>();
  setLayoutProperty.mockImplementation((id: string, _property: string, value: string) => { layout.set(id, value); });
  const map = {
    getStyle: () => ({ layers: [
      { id: "city", type: "symbol", source: "openmaptiles", "source-layer": "place" },
      { id: "road", type: "symbol", source: "openmaptiles", "source-layer": "transportation_name" },
      { id: "weather", type: "raster", source: "weather" },
    ] }),
    getLayoutProperty: (id: string) => layout.get(id),
    setLayoutProperty, setPaintProperty,
  } as unknown as MapLibreMap;
  applyBasemapLabels(map, { visible: true, opacity: 1 }, true);
  expect(setLayoutProperty).not.toHaveBeenCalled();
  applyBasemapLabels(map, { visible: false, opacity: 1 }, true);
  expect(setLayoutProperty.mock.calls).toEqual([["city", "visibility", "none"]]);
  applyBasemapLabels(map, { visible: false, opacity: 0.5 }, true);
  expect(setLayoutProperty).toHaveBeenCalledTimes(1);
  applyBasemapLabels(map, { visible: true, opacity: 1 }, true);
  expect(setLayoutProperty.mock.calls.slice(1)).toEqual([["city", "visibility", "visible"]]);
  expect(setPaintProperty).not.toHaveBeenCalled();
});

it("toggles native road lines and names independently of place names and preserves provider-hidden layers", () => {
  const layers: LayerSpecification[] = [
    { id: "road", type: "line", source: "openmaptiles", "source-layer": "transportation" },
    { id: "road-name", type: "symbol", source: "openmaptiles", "source-layer": "transportation_name" },
    { id: "road-direction", type: "symbol", source: "openmaptiles", "source-layer": "transportation" },
    { id: "hidden-road", type: "line", source: "openmaptiles", "source-layer": "transportation", layout: { visibility: "none" } },
    { id: "city", type: "symbol", source: "openmaptiles", "source-layer": "place" },
    { id: "water", type: "fill", source: "openmaptiles", "source-layer": "water" },
    { id: "weather-road", type: "line", source: "weather", "source-layer": "transportation" },
  ];
  const layout = new Map<string, string>([["hidden-road", "none"]]);
  const setLayoutProperty = vi.fn((id: string, _property: string, value: string) => { layout.set(id, value); });
  const setPaintProperty = vi.fn();
  const map = {
    getStyle: () => ({ layers }), getLayoutProperty: (id: string) => layout.get(id),
    setLayoutProperty, setPaintProperty,
  } as unknown as MapLibreMap;
  applyRoadNetworkState(map, { visible: false, opacity: 1 });
  expect(setLayoutProperty.mock.calls).toEqual(["road", "road-name", "road-direction"].map((id) => [id, "visibility", "none"]));
  applyRoadNetworkState(map, { visible: false, opacity: 1 });
  expect(setLayoutProperty).toHaveBeenCalledTimes(3);
  applyBasemapLabels(map, { visible: false, opacity: 1 }, true);
  applyRoadNetworkState(map, { visible: true, opacity: 1 });
  for (const id of ["road", "road-name", "road-direction"]) expect(layout.get(id)).toBe("visible");
  expect(layout.get("hidden-road")).toBe("none");
  expect(layout.get("city")).toBe("none");
  applyBasemapLabels(map, { visible: true, opacity: 1 }, true);
  applyRoadNetworkState(map, { visible: false, opacity: 1 });
  expect(layout.get("road-name")).toBe("none");
  expect(layout.get("city")).toBe("visible");
  expect(layout.has("water")).toBe(false);
  expect(layout.has("weather-road")).toBe(false);
  expect(setPaintProperty).not.toHaveBeenCalled();
});

it.each(["liberty", "dark"])("toggles the provider's river lines, fills and labels in %s", (styleName) => {
  const liberty = styleName === "liberty";
  const lines = liberty ? ["waterway_tunnel", "waterway_river", "waterway_other"] : ["waterway"];
  const riverLabels = liberty ? ["waterway_line_label"] : [];
  const aboveGround: FilterSpecification = ["!=", ["get", "brunnel"], "tunnel"];
  const waterFilter: FilterSpecification = liberty ? aboveGround
    : ["all", ["match", ["geometry-type"], ["MultiPolygon", "Polygon"], true, false], aboveGround];
  const shorelineFilter: FilterSpecification = ["all", waterFilter, ["==", ["get", "class"], "ocean"]];
  const layers: LayerSpecification[] = [
    { id: "water", type: "fill", source: "openmaptiles", "source-layer": "water" },
    { id: "geography-shoreline", type: "line", source: "openmaptiles", "source-layer": "water" },
    ...lines.map((id): LayerSpecification => ({ id, type: "line", source: "openmaptiles", "source-layer": "waterway" })),
    ...riverLabels.map((id): LayerSpecification => ({ id, type: "symbol", source: "openmaptiles", "source-layer": "waterway", minzoom: 10 })),
    { id: "hidden-waterway", type: "line", source: "openmaptiles", "source-layer": "waterway" },
    { id: "water-name", type: "symbol", source: "openmaptiles", "source-layer": "water_name" },
    { id: "city", type: "symbol", source: "openmaptiles", "source-layer": "place" },
    { id: "road", type: "line", source: "openmaptiles", "source-layer": "transportation" },
    { id: "weather-line", type: "line", source: "weather", "source-layer": "waterway" },
  ];
  const visibility = new Map<string, "visible" | "none">([["hidden-waterway", "none"]]);
  const filters = new Map<string, FilterSpecification | undefined>([["water", waterFilter], ["geography-shoreline", shorelineFilter]]);
  const setLayoutProperty = vi.fn((id: string, _property: string, value: "visible" | "none") => { visibility.set(id, value); });
  const setFilter = vi.fn((id: string, filter: FilterSpecification | undefined) => { filters.set(id, filter); });
  const setPaintProperty = vi.fn();
  const map = {
    getStyle: () => ({ layers: layers.map((layer) => ({ ...layer, filter: filters.get(layer.id), layout: { visibility: visibility.get(layer.id) } })) }),
    getSource: () => ({}), getLayer: (id: string) => layers.find((layer) => layer.id === id),
    getLayoutProperty: (id: string) => visibility.get(id),
    getPaintProperty: () => undefined, setLayoutProperty, setFilter, setPaintProperty,
  } as unknown as MapLibreMap;
  const states = defaultLayerStates();
  const apply = () => {
    applyStyleLayers(map, LAYER_REGISTRY, states);
    applyBasemapLabels(map, states["place-labels"], states.rivers.visible);
  };
  apply();
  expect(setLayoutProperty).not.toHaveBeenCalled();
  expect(filters.get("water")).toEqual(waterFilter);

  states.rivers.visible = false;
  apply();
  expect(setLayoutProperty.mock.calls).toEqual([...lines, ...riverLabels].map((id) => [id, "visibility", "none"]));
  expect(filters.get("water")).toEqual(["all", waterFilter, ["!=", ["get", "class"], "river"]]);
  expect(filters.get("geography-shoreline")).toEqual(shorelineFilter);
  expect(new Set(setFilter.mock.calls.map(([id]) => id))).toEqual(new Set(["water"]));

  states["place-labels"].visible = false;
  apply();
  states.rivers.visible = true;
  apply();
  expect(filters.get("water")).toEqual(waterFilter);
  for (const id of lines) expect(visibility.get(id)).toBe("visible");
  for (const id of ["hidden-waterway", "water-name", "city", ...riverLabels]) expect(visibility.get(id)).toBe("none");
  states["place-labels"].visible = true;
  apply();
  for (const id of ["water-name", "city", ...riverLabels]) expect(visibility.get(id)).toBe("visible");
  expect(setPaintProperty).not.toHaveBeenCalled();
});
