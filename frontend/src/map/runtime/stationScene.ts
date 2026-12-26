// The deck.gl scene of one map panel (DESIGN-frontend F4, F5): the station
// array, the scene data WeatherMap hands in (field, radar, outlooks, domain,
// places), the label subsets chosen on moveend, and the setProps call that
// hands the registry's layers to the overlay. Data keeps stable references,
// so a rebuild never re-uploads a buffer that did not change.

import type { Layer } from "@deck.gl/core";
import { IconLayer, TextLayer } from "@deck.gl/layers";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import type { Map as MapLibreMap } from "maplibre-gl";
import { useAppStore } from "../../stores/appStore";
import { useGraphicsStore } from "../../stores/graphicsStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { mapProjection, panelLayers, panelWeather, useMapStore } from "../../stores/mapStore";
import { stationIndex } from "../../stations/stationIndex";
import type { Station } from "../../types/contracts";
import { OUTLOOK_KEYS, type Place, type RadarSite } from "../../types/map";
import type { CanvasTokens } from "../canvasTokens";
import { declutter } from "../labels/declutter";
import { declutterCellFor, equivalentSpan, labelTierFor, longitudeSpan } from "../labels/labelPolicy";
import { selectPlaceLabels } from "../labels/placeLabels";
import { projectMapPoint, selectSurfaceDetails, SURFACE_DETAIL_MIN_ZOOM } from "../labels/surfacePlotLayout";
import { LAYER_REGISTRY } from "../layers/descriptors";
import { forecastDrawingLayers } from "../forecastDrawing/forecastDrawingLayers";
import { buildDeckLayers, layerInView, NO_SCENE_DATA, type LabelSelection, type LayerBuildContext, type LayerId, type LayerState, type SceneData } from "../layers/registry";
import { SURFACE_LAYER_ID, SURFACE_MARKERS_LAYER_ID, withGlobeHorizon } from "../layers/SurfacePlotLayer";
import { selectWindBarbs, type WindBarb } from "../layers/WindBarbLayer";
import { radarSiteCode } from "../panelRadar";
import type { WindBarbGrid } from "../../types/map";
import type { SurfacePlot } from "../../types/surface";
import type { FrameRequest } from "../mapQueries";
import { flatProjectionKey } from "./camera";

const NO_STATIONS: readonly Station[] = [];
const NO_PLACES: readonly Place[] = [];
const NO_SURFACE_DETAILS: readonly SurfacePlot[] = [];
const DRAWING_HIDDEN_LAYERS = new Set<LayerId>([
  "stations", "station-labels", "selection", SURFACE_LAYER_ID, "wpc-ero", "wpc-winter",
  ...OUTLOOK_KEYS.map((key) => `spc-${key}` as const),
]);

/** A weather layer is drawn, so the boundaries go over it. */
function weatherShown(layers: Readonly<Record<LayerId, LayerState>>, data: SceneData): boolean {
  return (layers["model-field"].visible && data.field !== null) || (layers.satellite.visible && data.satellite !== null)
    || (layers.radar.visible && data.radar !== null)
    || (data.alerts?.some((alert) => layers[alert.kind === "warning" ? "warnings" : "watches"].visible) ?? false)
    || (layers["wpc-ero"].visible && data.outlooks.ero !== undefined) || (layers["wpc-winter"].visible && data.outlooks.winter !== undefined)
    || OUTLOOK_KEYS.some((key) => layers[`spc-${key}` as const].visible && data.outlooks[key] !== undefined);
}

export class StationScene {
  private stations: readonly Station[] = NO_STATIONS;
  private labels: LabelSelection | null = null;
  private placeLabels: readonly Place[] = NO_PLACES;
  private radarSiteLabels: readonly RadarSite[] = [];
  private surfaceDetails = NO_SURFACE_DETAILS;
  private surfaceDetailSource: SceneData["surfacePlots"] = null;
  private windBarbs: readonly WindBarb[] = [];
  private windGrid: WindBarbGrid | null = null;
  private windView = "";
  private labelView = "";
  private labelInputs: readonly unknown[] = [];
  private data: SceneData = NO_SCENE_DATA;
  /** The view's longitude span from the last moveend; full-world before it. */
  private span = 360;
  private weatherBeforeId: string | undefined;
  private outlookLabelLayout: LayerBuildContext["outlookLabelLayout"];
  /** The ids of the deck layers last submitted visible; the fixture probe reads them. */
  shownLayerIds: readonly string[] = [];
  private renderedLayers: readonly Layer[] = [];
  private hasComplexPickableLayer = false;
  private stationsPickable = false;
  private stationLabelsVisible = false;
  private radarLabelsPickable = false;

  matchesField(request: FrameRequest): boolean {
    const frame = this.data.field?.frame;
    return frame?.product === request.product && frame.runTime === request.runTime && frame.forecastHour === request.forecastHour
      && this.data.captureTime !== null && Date.parse(this.data.captureTime) === Date.parse(frame.validTime)
      && this.readyForCapture();
  }

  readyForCapture(): boolean {
    return this.data.captureReady && this.data.previousField === null && this.renderedLayers.every((layer) => layer.isLoaded);
  }

  /** False only when the pointer cannot be near any pickable station or radar label. */
  needsGpuHoverPick(map: MapLibreMap, x: number, y: number, radius: number): boolean {
    if (this.hasComplexPickableLayer) return true;
    if (!this.stationsPickable && !this.radarLabelsPickable) return false;
    const wide = this.stationLabelsVisible || this.radarLabelsPickable;
    const padX = wide ? 56 : radius + this.tokens.lengths.stationRadius + 10;
    const padY = wide ? 40 : radius + this.tokens.lengths.stationRadius + 10;
    const ne = map.unproject([x + padX, y - padY]);
    const sw = map.unproject([x - padX, y + padY]);
    if (![ne.lng, ne.lat, sw.lng, sw.lat].every(Number.isFinite) || sw.lng > ne.lng) return true;
    const hit = (lng: number, lat: number): boolean => lng >= sw.lng && lng <= ne.lng && lat >= sw.lat && lat <= ne.lat;
    return (this.stationsPickable && this.stations.some((station) => hit(station.longitude, station.latitude)))
      || (this.radarLabelsPickable && this.radarSiteLabels.some((site) => hit(site.longitude, site.latitude)));
  }

  constructor(
    private readonly overlay: MapLibreOverlay,
    private tokens: CanvasTokens,
    private readonly labelFont: string,
    /** The panel this scene draws: 0 to 3. */
    readonly panel: number,
    /** Called after each setProps: true when a visible, non-empty station layer went out. */
    private readonly onSubmitted: (stationsShown: boolean) => void,
  ) {}

  setTokens(tokens: CanvasTokens): void {
    this.tokens = tokens;
  }

  setWeatherBeforeId(id: string | undefined): void {
    this.weatherBeforeId = id;
    this.render();
  }

  /** Returns false when the array is the one already shown. */
  setStations(stations: readonly Station[]): boolean {
    if (stations === this.stations) {
      return false;
    }
    this.stations = stations;
    return true;
  }

  /** Merges scene data and reports which inputs changed. */
  setData(patch: Partial<SceneData>): (keyof SceneData)[] {
    const changed = (Object.keys(patch) as (keyof SceneData)[]).filter((key) => patch[key] !== this.data[key]);
    if (changed.length > 0) {
      this.data = { ...this.data, ...patch };
    }
    return changed;
  }

  station(id: string): Station | undefined {
    return stationIndex(this.stations).get(id);
  }

  labelCount(): number {
    return this.labels?.stations.length ?? 0;
  }

  /** The label tier in use, or null when no labels are shown. */
  labelTier(): LabelSelection["tier"] | null {
    return this.labels?.tier ?? null;
  }

  /** The station label tier and subset for the view, then the place names around them. */
  updateLabels(map: MapLibreMap): void {
    const profile = useGraphicsStore.getState().effective.profile;
    const bounds = map.getBounds();
    const canvas = map.getCanvas();
    const viewport = { width: canvas.clientWidth, height: canvas.clientHeight };
    // The tiers follow the zoom, not the panel: a narrow panel takes the span
    // the window-wide single map shows at this zoom, so labels do not crowd.
    const span = equivalentSpan(longitudeSpan(bounds.getWest(), bounds.getEast()), viewport.width, window.innerWidth);
    this.span = span;
    const tier = labelTierFor(profile, span);
    const state = useMapStore.getState();
    const globe = mapProjection(state) === "globe";
    const project = (lon: number, lat: number) => projectMapPoint(map, lon, lat, globe) ?? { x: Number.NaN, y: Number.NaN };
    const wind = this.data.contours?.wind ?? null;
    const zoom = map.getZoom();
    const view = [bounds.getWest(), bounds.getEast(), bounds.getSouth(), bounds.getNorth(), viewport.width, viewport.height,
      zoom, map.getBearing(), map.getPitch(), profile].join();
    if (wind !== this.windGrid || view !== this.windView) {
      this.windGrid = wind;
      this.windView = view;
      this.windBarbs = wind === null ? [] : selectWindBarbs(wind, map, profile === "low" ? 88 : 64);
    }
    const layers = panelLayers(state, this.panel);
    const weather = panelWeather(state, this.panel);
    const plots = this.data.surfacePlots;
    const globeCenter = globe ? map.getCenter() : null;
    const radarId = weather.radarScope === "site" ? weather.radarSite ?? this.data.selectedRadarSite ?? null : null;
    const labelView = [view, window.innerWidth, state.view, globe, globeCenter?.lng, globeCenter?.lat, useAppStore.getState().selectedStationId,
      layers.stations.visible, layers["station-labels"].visible, layers["place-labels"].visible, weather.radarScope, this.data.selectedRadarSite, radarId].join();
    const inputs = [this.stations, this.data.radarSites, plots, this.data.places];
    if (labelView === this.labelView && inputs.every((input, index) => input === this.labelInputs[index])) return;
    this.labelView = labelView;
    this.labelInputs = inputs;
    const radarLabels = [...this.data.radarSites];
    const pinned = radarLabels.findIndex((site) => site.id === radarId);
    if (pinned > 0) radarLabels.unshift(...radarLabels.splice(pinned, 1));
    const { labelSize, stationRadius } = this.tokens.lengths;
    const occupied: { x: number; y: number; halfWidth: number }[] = [];
    this.radarSiteLabels = radarLabels.filter((site) => {
      const { x, y } = project(site.longitude, site.latitude);
      if (!(x >= 0 && x <= viewport.width && y >= 0 && y <= viewport.height)) return false;
      const halfWidth = Math.max(2.5, radarSiteCode(site.id).length * 0.35) * labelSize + 2 * stationRadius;
      if (occupied.some((label) => Math.abs(y - label.y) < 2 * labelSize && Math.abs(x - label.x) < halfWidth + label.halfWidth)) return false;
      occupied.push({ x, y, halfWidth });
      return true;
    });
    const details = plots === null || zoom < SURFACE_DETAIL_MIN_ZOOM
      ? [] : selectSurfaceDetails(plots, map, bounds, viewport, labelSize, globe);
    if (details.length !== this.surfaceDetails.length || details.some(({ plot }, index) => plot !== this.surfaceDetails[index])) {
      this.surfaceDetails = details.map(({ plot }) => plot);
    }
    this.surfaceDetailSource = plots;
    this.outlookLabelLayout = {
      ...viewport, project: ([lon, lat]) => project(lon, lat), reportCaptionView: () => flatProjectionKey(map),
      occupied: details.map(({ plot, point }) => ({
        x: point.x + 12, y: point.y - 4, width: Math.max(84, plot.id.length * 8 + 40), height: 64,
      })),
    };
    if (tier === null || this.stations.length === 0) {
      this.labels = null;
    } else {
      const stations = declutter(this.stations, {
        project: (station) => project(station.longitude, station.latitude),
        viewport,
        // shortcut: reserve the longest ID for every label; use per-label bounds if density becomes limiting.
        cell: Math.max(declutterCellFor(profile), ...this.stations.map((station) => (station.id.length + 1) * this.tokens.lengths.labelSize)),
        selectedId: useAppStore.getState().selectedStationId,
      });
      this.labels = { stations, tier };
    }
    if (import.meta.env.MODE !== "fixture" || !layers["place-labels"].visible || this.data.places.length === 0) {
      this.placeLabels = NO_PLACES;
      return;
    }
    const showsStationLabels = layers["station-labels"].visible && layers.stations.visible;
    this.placeLabels = selectPlaceLabels({
      places: this.data.places,
      bounds: { west: bounds.getWest(), east: bounds.getEast(), south: bounds.getSouth(), north: bounds.getNorth() },
      span,
      project: (place) => project(place.longitude, place.latitude),
      viewport,
      cell: 2 * declutterCellFor(profile),
      reserved: showsStationLabels ? (this.labels?.stations ?? []).map((s) => project(s.longitude, s.latitude)) : [],
      reservedCell: declutterCellFor(profile),
    });
  }

  render(): void {
    const mapState = useMapStore.getState();
    const layers = panelLayers(mapState, this.panel);
    const weather = panelWeather(mapState, this.panel);
    const app = useAppStore.getState();
    const drawing = mapState.view === "map" && app.activeWorkspace === "map" && useForecastDrawingStore.getState().enabled;
    const selectedId = app.selectedStationId;
    const currentSurfaceLayout = this.surfaceDetailSource === this.data.surfacePlots;
    const outlookLabelLayout = this.outlookLabelLayout === undefined ? undefined : {
      ...this.outlookLabelLayout,
      occupied: currentSurfaceLayout && !drawing && layers[SURFACE_LAYER_ID].visible ? [...this.outlookLabelLayout.occupied] : [],
    };
    const built: Layer[] = buildDeckLayers(
      LAYER_REGISTRY.filter(({ id }) => layerInView(id, mapState.view) && (!drawing || !DRAWING_HIDDEN_LAYERS.has(id))),
      layers,
      {
        ...this.data,
        surfacePresentation: {
          details: currentSurfaceLayout ? this.surfaceDetails : NO_SURFACE_DETAILS,
          markers: true,
        },
        windBarbs: this.windBarbs,
        point: mapState.view === "live" ? null : app.selectedPoint,
        stations: this.stations,
        labels: this.labels,
        selected: selectedId === null ? null : (this.station(selectedId) ?? null),
        tokens: this.tokens,
        labelFont: this.labelFont,
        placeLabels: this.placeLabels,
        radarSites: this.radarSiteLabels,
        selectedRadarSite: mapState.view === "live" && weather.radarScope === "site" ? weather.radarSite ?? this.data.selectedRadarSite ?? null : null,
        span: this.span,
        basemap: layers.basemap,
        weatherShown: weatherShown(layers, this.data),
        weatherBeforeId: this.weatherBeforeId,
        outlookLabelLayout,
      },
      mapState.layerOrder,
    );
    if (drawing) built.push(...forecastDrawingLayers(this.tokens, outlookLabelLayout));
    // Globe geometry can slice through screen-facing marks and hide far-side features unless clipped at the horizon.
    const rendered = mapProjection(mapState) === "globe"
      ? built.map((layer): Layer => layer instanceof TextLayer || layer instanceof IconLayer
        || layer.id === SURFACE_MARKERS_LAYER_ID || layer.id === "stations" || layer.id === "stations-selected"
        ? withGlobeHorizon(layer) : layer) : built;
    this.overlay.setProps({ layers: rendered });
    this.shownLayerIds = built.filter((layer) => layer.props.visible).map((layer) => layer.id);
    this.renderedLayers = rendered;
    const pickable = rendered.filter((layer) => layer.props.visible && layer.props.pickable);
    const isPickable = (id: string): boolean => pickable.some((layer) => layer.id === id);
    // Reports, observations and alerts are click-only. Only outlook fills need area hover picks.
    this.hasComplexPickableLayer = pickable.some((layer) => /^(spc|wpc)-.*-fill$/u.test(layer.id));
    this.stationLabelsVisible = rendered.some((layer) => layer.id === "station-labels" && layer.props.visible);
    this.stationsPickable = this.stations.length > 0 && (isPickable("stations") || isPickable("station-labels"));
    this.radarLabelsPickable = this.radarSiteLabels.length > 0 && isPickable("radar-site-labels");
    this.onSubmitted(!drawing && this.stations.length > 0 && layers.stations.visible);
  }
}

export { clickFromPick, hoverFromPick } from "./stationPicking";
