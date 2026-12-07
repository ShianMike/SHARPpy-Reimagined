// Map state (DESIGN-frontend F3, REQUEST §14 and §18): each panel's layer
// visibility, opacity, and field product, the weather layers' stacking order,
// the layout (1, 2, or 4 synchronized panels) and the panel the layer panel
// edits, the radar product, the station-availability time, the layer panel's
// collapsed state, the persisted camera snapshot, and focus requests. Panel 0
// is the single map's state (`layers`, `productKey`); panels 1 to 3 keep their
// own. Time, model, and run are shared and live in forecastStore.

import { create } from "zustand";
import { subscribeWithSelector } from "zustand/middleware";
import { RADAR_TILTABLE_PRODUCTS, type RadarTilt, type WpcOutlookDayMode, type WpcWinterProduct } from "../types/map";
import type { CameraSnapshot } from "../map/runtime/camera";
import { useLiveTrackingStore } from "./liveTrackingStore";
import {
  clampOpacity,
  defaultLayerStates,
  layerInView,
  moveInOrder,
  ORDERABLE_LAYER_IDS,
  type LayerId,
  type LayerState,
  type OrderableLayerId,
} from "../map/layers/registry";

/** A request to fly to a station; seq changes even when the station repeats. */
export interface FocusRequest {
  stationId: string;
  seq: number;
  position?: { latitude: number; longitude: number };
}

export const PANEL_LAYOUTS = [1, 2, 4] as const;
export type PanelLayout = (typeof PANEL_LAYOUTS)[number];
export const MAX_PANELS = 4;

/** Panels 1 to 3: their own field product and layers. */
export interface PanelState extends ReportSettings {
  /** Null until chosen: the panel then takes a default product. */
  productKey: string | null;
  layers: Record<LayerId, LayerState>;
}

export interface WeatherOptions {
  radarTilt: RadarTilt;
  radarProduct: string | null;
  radarScope: "mosaic" | "site";
  radarSite: string | null;
  satelliteChannel: "infrared" | "visible";
}
export interface ReportSettings {
  reportWindowS: number;
  reportFilter: string;
}
export const DEFAULT_REPORT_SETTINGS: ReportSettings = { reportWindowS: 21600, reportFilter: "all" };
export interface LivePanelState extends WeatherOptions, ReportSettings { layers: Record<LayerId, LayerState>; }

export interface MapState {
  radarTilt: RadarTilt;
  view: "map" | "live";
  livePanels: LivePanelState[];
  /** Panel 0's layers. */
  layers: Record<LayerId, LayerState>;
  /** Panel 0's field product; null takes the catalogue's default. */
  productKey: string | null;
  panels: PanelState[];
  comparisonLayers: Record<LayerId, LayerState>[] | null;
  panelLayout: PanelLayout;
  projection: "mercator" | "globe";
  /** The panel the layer panel edits, 0 to 3. */
  activePanel: number;
  /** Bottom first. */
  layerOrder: OrderableLayerId[];
  /** Null takes the backend's default radar product. */
  radarProduct: string | null;
  /** Which radar the layer draws: the national mosaic, or one antenna's own imagery. */
  radarScope: "mosaic" | "site";
  /** The pinned radar antenna; null follows the map centre. */
  radarSite: string | null;
  /** The imagery channel the GOES layer renders from. */
  satelliteChannel: "infrared" | "visible";
  /** Auto time-match or pinned Day 1-3 for the WPC ERO map overlay. */
  wpcOutlookDay: WpcOutlookDayMode;
  /** Auto time-match or pinned Day 1-3 for the WPC winter weather map overlay. */
  wpcWinterDay: WpcOutlookDayMode;
  /** WSSI component layer for the WPC winter weather map overlay. */
  wpcWinterProduct: WpcWinterProduct;
  /** The total query span of the storm reports window, in seconds. */
  reportWindowS: number;
  /** The provider's hazard-filter key for the storm reports. */
  reportFilter: string;
  /** Explicit UWyo launch, or null to follow the observed sounding form. */
  availabilityTime: string | null;
  layerPanelCollapsed: boolean;
  layerPanelGroup: "weather" | "legend" | "map";
  /** For persistence only; written on moveend. */
  cameraSnapshot: CameraSnapshot | null;
  focusRequest: FocusRequest | null;
  /** Visibility of a layer in the active panel. */
  setLayerVisible: (id: LayerId, visible: boolean) => void;
  /** Opacity of a layer in the active panel, clamped to [0, 1]. */
  setLayerOpacity: (id: LayerId, opacity: number) => void;
  setFieldSmoothing: (smoothing: boolean) => void;
  /** The field product of the active panel. */
  setProduct: (key: string) => void;
  setComparingRuns: (enabled: boolean) => void;
  setPanelLayout: (layout: PanelLayout) => void;
  setProjection: (projection: MapState["projection"]) => void;
  setActivePanel: (panel: number) => void;
  moveLayer: (id: OrderableLayerId, direction: 1 | -1) => void;
  setRadarProduct: (key: string | null) => void;
  setRadarTilt: (tilt: RadarTilt) => void;
  setRadarScope: (scope: "mosaic" | "site") => void;
  setRadarSite: (site: string | null) => void;
  setSatelliteChannel: (channel: "infrared" | "visible") => void;
  setWpcOutlookDay: (day: WpcOutlookDayMode) => void;
  setWpcWinterDay: (day: WpcOutlookDayMode) => void;
  setWpcWinterProduct: (product: WpcWinterProduct) => void;
  setReportWindowS: (windowS: number) => void;
  setReportFilter: (filter: string) => void;
  setAvailabilityTime: (time: string | null) => void;
  setLayerPanelCollapsed: (collapsed: boolean) => void;
  setLayerPanelGroup: (group: MapState["layerPanelGroup"]) => void;
  setCameraSnapshot: (snapshot: CameraSnapshot) => void;
  requestFocus: (stationId: string, position?: FocusRequest["position"]) => void;
}

function modelViewerLayers(): Record<LayerId, LayerState> {
  const layers = defaultLayerStates();
  layers.roads.visible = false;
  layers.rivers.visible = false;
  return layers;
}

function extraPanel(): PanelState {
  const layers = modelViewerLayers();
  // A panel opened to compare fields shows its field from the start.
  layers["model-field"] = { ...layers["model-field"], visible: true };
  return { productKey: null, layers, ...DEFAULT_REPORT_SETTINGS };
}

function livePanel(): LivePanelState {
  const layers = defaultLayerStates();
  layers.radar = { ...layers.radar, visible: true };
  layers["model-domain"] = { ...layers["model-domain"], visible: false };
  return { layers, radarProduct: null, radarScope: "mosaic", radarSite: null, radarTilt: "0", satelliteChannel: "infrared", ...DEFAULT_REPORT_SETTINGS };
}

/** Live Tracking stays flat without changing the saved Model Viewer projection. */
export function mapProjection(state: Pick<MapState, "view" | "projection">): MapState["projection"] {
  return state.view === "live" ? "mercator" : state.projection;
}

/** The layers a panel shows. */
export function panelLayers(state: Pick<MapState, "layers" | "panels"> & Partial<Pick<MapState, "view" | "livePanels" | "comparisonLayers">>, panel: number): Record<LayerId, LayerState> {
  if (state.view === "live") return state.livePanels?.[panel]?.layers ?? state.layers;
  return state.comparisonLayers?.[panel] ?? (panel === 0 ? state.layers : (state.panels[panel - 1]?.layers ?? state.layers));
}

export function panelWeather(state: MapState, panel = state.activePanel): WeatherOptions {
  return state.view === "live" ? state.livePanels[panel] ?? state : state;
}

/** Storm report choices belong to one panel in each workspace. */
export function panelReports(state: MapState, panel = state.activePanel): ReportSettings {
  return state.view === "live" ? state.livePanels[panel] ?? state
    : panel === 0 ? state : state.panels[panel - 1] ?? state;
}

function patchReports(state: MapState, patch: Partial<ReportSettings>): Partial<MapState> {
  if (state.view === "live") return { livePanels: state.livePanels.map((panel, index) => index === state.activePanel ? { ...panel, ...patch } : panel) };
  return state.activePanel === 0 ? patch : { panels: state.panels.map((panel, index) => index === state.activePanel - 1 ? { ...panel, ...patch } : panel) };
}

function patchWeather(state: MapState, patch: Partial<WeatherOptions>): Partial<MapState> {
  return state.view === "live" ? { livePanels: state.livePanels.map((panel, index) => index === state.activePanel ? { ...panel, ...patch } : panel) } : patch;
}

/** The field product a panel chose, or null for its default. */
export function panelProduct(state: Pick<MapState, "productKey" | "panels">, panel: number): string | null {
  return panel === 0 ? state.productKey : (state.panels[panel - 1]?.productKey ?? null);
}

type LayerPatch = (layer: LayerState) => LayerState;

/** The state change that patches one layer of the active panel. */
function patchLayer(state: MapState, id: LayerId, patch: LayerPatch): Partial<MapState> {
  if (state.view === "live") return { livePanels: state.livePanels.map((panel, index) => index === state.activePanel ? { ...panel, layers: { ...panel.layers, [id]: patch(panel.layers[id]) } } : panel) };
  if (state.comparisonLayers !== null) return { comparisonLayers: state.comparisonLayers.map((layers, panel) =>
    panel === state.activePanel ? { ...layers, [id]: patch(layers[id]) } : layers) };
  if (state.activePanel === 0) {
    return { layers: { ...state.layers, [id]: patch(state.layers[id]) } };
  }
  const index = state.activePanel - 1;
  const panels = state.panels.map((panel, i) =>
    i === index ? { ...panel, layers: { ...panel.layers, [id]: patch(panel.layers[id]) } } : panel,
  );
  return { panels };
}

export const useMapStore = create<MapState>()(
  subscribeWithSelector((set) => ({
    view: "map",
    livePanels: Array.from({ length: MAX_PANELS }, livePanel),
    layers: modelViewerLayers(),
    productKey: null,
    panels: [extraPanel(), extraPanel(), extraPanel()],
    comparisonLayers: null,
    panelLayout: 1,
    projection: "mercator",
    activePanel: 0,
    layerOrder: [...ORDERABLE_LAYER_IDS],
    radarProduct: null,
    radarTilt: "0",
    radarScope: "mosaic",
    radarSite: null,
    satelliteChannel: "infrared",
    wpcOutlookDay: "auto",
    wpcWinterDay: "auto",
    wpcWinterProduct: "winter-overall",
    ...DEFAULT_REPORT_SETTINGS,
    availabilityTime: null,
    layerPanelCollapsed: false,
    layerPanelGroup: "weather",
    cameraSnapshot: null,
    focusRequest: null,
    setLayerVisible: (id, visible) => { set((state) => patchLayer(state, id, (layer) => ({ ...layer, visible }))); },
    setLayerOpacity: (id, opacity) => { set((state) => patchLayer(state, id, (layer) => ({ ...layer, opacity: clampOpacity(opacity) }))); },
    setFieldSmoothing: (smoothing) => { set((state) => patchLayer(state, "model-field", (layer) => ({ ...layer, smoothing }))); },
    setProduct: (key) => {
      set((state) => state.activePanel === 0 ? { productKey: key } : { panels: state.panels.map((panel, i) => (i === state.activePanel - 1 ? { ...panel, productKey: key } : panel)) });
    },
    setComparingRuns: (enabled) => { set((state) => {
      if (enabled === (state.comparisonLayers !== null)) return state;
      if (!enabled) return { comparisonLayers: null };
      // Match the active map's field rendering without changing the saved layout.
      const layer = { ...panelLayers(state, state.activePanel)["model-field"], visible: true };
      return { comparisonLayers: Array.from({ length: MAX_PANELS }, (_, panel) => ({
        ...panelLayers(state, panel), "model-field": layer,
      })) };
    }); },
    setPanelLayout: (layout) => { set((state) => ({ panelLayout: layout, activePanel: state.activePanel < layout ? state.activePanel : 0 })); },
    setProjection: (projection) => { set((state) => state.view === "live" ? state : { projection }); },
    setActivePanel: (panel) => { set((state) => (panel >= 0 && panel < state.panelLayout ? { activePanel: panel } : {})); },
    moveLayer: (id, direction) => {
      set((state) => {
        const layers = panelLayers(state, state.activePanel);
        const visible = new Set(state.layerOrder.filter((layer) => layers[layer].visible && layerInView(layer, state.view)));
        const moved = moveInOrder([...visible], id, direction);
        let index = 0;
        return { layerOrder: state.layerOrder.map((layer) => visible.has(layer) ? moved[index++] ?? layer : layer) };
      });
    },
    setRadarProduct: (key) => {
      set((state) => patchWeather(state, { radarProduct: key, ...(RADAR_TILTABLE_PRODUCTS.some((product) => product === key) ? {} : { radarTilt: "0" }) }));
    },
    setRadarTilt: (radarTilt) => { set((state) => patchWeather(state, { radarTilt })); },
    setRadarScope: (scope) => {
      // Switching clears product choice so each scope takes its own default.
      const state = useMapStore.getState();
      if (state.view === "live" && panelWeather(state).radarScope !== scope) {
        useLiveTrackingStore.getState().tick();
        useLiveTrackingStore.getState().setPlaying(false);
        useLiveTrackingStore.getState().selectTime(null);
      }
      set((current) => patchWeather(current, { radarScope: scope, radarProduct: null, radarTilt: "0" }));
    },
    setRadarSite: (site) => {
      const state = useMapStore.getState();
      if (state.view === "live" && panelWeather(state).radarSite !== site) {
        useLiveTrackingStore.getState().tick();
        useLiveTrackingStore.getState().setPlaying(false);
        useLiveTrackingStore.getState().selectTime(null);
      }
      set((state) => patchWeather(state, { radarSite: site }));
    },
    setSatelliteChannel: (channel) => { set((state) => patchWeather(state, { satelliteChannel: channel })); },
    setWpcOutlookDay: (wpcOutlookDay) => { set({ wpcOutlookDay }); },
    setWpcWinterDay: (wpcWinterDay) => { set({ wpcWinterDay }); },
    setWpcWinterProduct: (wpcWinterProduct) => { set({ wpcWinterProduct }); },
    setReportWindowS: (windowS) => { set((state) => patchReports(state, { reportWindowS: windowS })); },
    setReportFilter: (filter) => { set((state) => patchReports(state, { reportFilter: filter })); },
    setAvailabilityTime: (availabilityTime) => { set({ availabilityTime }); },
    setLayerPanelCollapsed: (layerPanelCollapsed) => { set({ layerPanelCollapsed }); },
    setLayerPanelGroup: (layerPanelGroup) => { set({ layerPanelGroup }); },
    setCameraSnapshot: (snapshot) => { set({ cameraSnapshot: { center: [snapshot.center[0], snapshot.center[1]], zoom: snapshot.zoom } }); },
    requestFocus: (stationId, position) => {
      set((state) => ({ focusRequest: { stationId, seq: (state.focusRequest?.seq ?? 0) + 1, ...(position === undefined ? {} : { position }) } }));
    },
  })),
);
