import type { PickingInfo } from "@deck.gl/core";
import { useAppStore } from "../../stores/appStore";
import { useBoxSoundingStore } from "../../stores/boxSoundingStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { panelWeather, useMapStore } from "../../stores/mapStore";
import type { Station } from "../../types/contracts";
import type { RadarSite, ReportPoint } from "../../types/map";
import type { SpotterPosition } from "../../types/spotters";
import type { SurfacePlot } from "../../types/surface";
import { useHoverStore, type MapSelection } from "../hover/hoverStore";
import type { AlertShape } from "../layers/WeatherAlertLayer";
import type { AreaFill } from "../layers/SPCOutlookLayer";
import { SPOTTER_LAYER_ID } from "../layers/SpotterLayer";
import { RADAR_SITE_LABELS_LAYER_ID, STATIONS_LAYER_ID, STATION_LABELS_LAYER_ID } from "../layers/StationLayer";
import { REPORTS_LAYER_ID } from "../layers/StormReportLayer";
import { SURFACE_LAYER_ID, SURFACE_MARKERS_LAYER_ID, SURFACE_WIND_LAYER_ID, type MarkItem } from "../layers/SurfacePlotLayer";
import { panelRadar } from "../panelRadar";

function pickedStation(info: PickingInfo): Station | undefined {
  return info.layer?.id === STATIONS_LAYER_ID || info.layer?.id === STATION_LABELS_LAYER_ID ? (info.object ?? undefined) as Station | undefined : undefined;
}

function pickedDetails(info: PickingInfo, panel: number, live: boolean): MapSelection | null {
  const id = info.layer?.id;
  if (info.object == null) return null;
  if (live && /^(warnings|watches)(-|$)/u.test(id ?? "")) {
    const { alert } = info.object as AlertShape;
    const [lon, lat] = info.coordinate ?? [];
    return { kind: "alert", panel, id: alert.id, point: lon === undefined || lat === undefined ? null : [lon, lat] };
  }
  if (live && id === SPOTTER_LAYER_ID) return { kind: "spotter", panel, position: info.object as SpotterPosition };
  if (id === REPORTS_LAYER_ID || id === `${REPORTS_LAYER_ID}-captions`) return { kind: "storm", panel, report: info.object as ReportPoint };
  const plot = pickedSurfacePlot(info);
  return plot === undefined ? null : { kind: "surface", panel, plot };
}

function pickedSurfacePlot(info: PickingInfo): SurfacePlot | undefined {
  switch (info.layer?.id) {
    case SURFACE_MARKERS_LAYER_ID:
      return (info.object ?? undefined) as SurfacePlot | undefined;
    case SURFACE_LAYER_ID:
    case SURFACE_WIND_LAYER_ID:
      return (info.object as MarkItem | null)?.plot;
    default:
      return undefined;
  }
}

function pickedOutlook(info: PickingInfo): AreaFill | undefined {
  const id = info.layer?.id ?? "";
  return (id.startsWith("spc-") || id.startsWith("wpc-")) && id.endsWith("-fill")
    ? (info.object ?? undefined) as AreaFill | undefined : undefined;
}

/** deck.gl onHover: only the hover store changes. `origin` is the panel's viewport offset. */
export function hoverFromPick(info: PickingInfo, panel: number, origin: { left: number; top: number }): void {
  if (!useHoverStore.getState().inspecting) return;
  const x = origin.left + info.x;
  const y = origin.top + info.y;
  const station = pickedStation(info);
  const area = station === undefined ? pickedOutlook(info) : undefined;
  const at = info.coordinate;
  useHoverStore.setState({
    hovered: station === undefined ? null : { stationId: station.id, x, y },
    outlook: area === undefined ? null : { label: area.area.label, description: area.area.description, title: area.outlook.title, subtitle: area.outlook.subtitle, x, y },
    pointer: at === undefined || !Number.isFinite(at[0]) || !Number.isFinite(at[1]) ? null
      : { panel, longitude: at[0] ?? 0, latitude: at[1] ?? 0, x: info.x, y: info.y },
  });
}

/** Stations remain selectable; free points belong to Model Viewer. */
export function clickFromPick(info: PickingInfo, panel?: number): void {
  const map = useMapStore.getState();
  if (map.view === "map" && (useBoxSoundingStore.getState().mode === "box" || useForecastDrawingStore.getState().enabled)) return;
  const selection = pickedDetails(info, panel ?? map.activePanel, map.view === "live");
  const hover = useHoverStore.getState();
  if (selection !== null || hover.pinned?.kind === "spotter") hover.pin(selection);
  if (selection !== null) return;
  if (map.view === "live" && info.layer?.id === RADAR_SITE_LABELS_LAYER_ID && info.object != null) {
    const site = info.object as RadarSite;
    if (panel !== undefined && map.activePanel !== panel) map.setActivePanel(panel);
    const state = useMapStore.getState();
    if (panelWeather(state).radarScope !== "site") state.setRadarScope("site");
    state.setRadarSite(site.id);
    const weather = panelWeather(useMapStore.getState());
    const selection = panelRadar(weather, null, [site]);
    if (selection.product !== weather.radarProduct) state.setRadarProduct(selection.product);
    if (selection.tilt !== weather.radarTilt) state.setRadarTilt(selection.tilt);
    state.setLayerVisible("radar", true);
    return;
  }
  const station = pickedStation(info);
  if (station !== undefined) {
    useAppStore.getState().selectStation(station.id);
    return;
  }
  if (useMapStore.getState().view === "live") return;
  const at = info.coordinate;
  if (at !== undefined && Number.isFinite(at[0]) && Number.isFinite(at[1])) {
    useAppStore.getState().selectPoint({ longitude: at[0] ?? 0, latitude: at[1] ?? 0 });
  }
}
