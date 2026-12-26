// What one map panel draws, from the queries to its runtime (REQUEST §7 to
// §11): the stations, the coloured field, the SPC outlooks of the forecast
// valid time, the radar mosaic, the model domain, and the place names. Shared
// layers come from shared queries, so four panels fetch each thing once.

import { useEffect, useMemo, useState } from "react";
import type { UseQueryResult } from "@tanstack/react-query";
import { useShallow } from "zustand/react/shallow";
import { useForecastContext } from "../features/forecast/useForecast";
import { formatUtc } from "../features/sounding/soundingTime";
import { useWeatherTime } from "../features/tracking/useWeatherTime";
import { liveTimestamp, useLiveTrackingStore } from "../stores/liveTrackingStore";
import { useStationCatalog } from "../stations/stationQueries";
import { panelLayers, panelWeather, panelReports, useMapStore } from "../stores/mapStore";
import type { Station } from "../types/contracts";
import type { WeatherAlert } from "../types/weatherAlerts";
import { OUTLOOK_KEYS, type FieldFrame, type Outlook, type OutlookLayerKey, type Palette, type Place, type RadarFrame, type RadarSite } from "../types/map";
import type { ForecastModel } from "../types/soundings";
import { fieldImage } from "./fieldImages";
import type { FieldImage, RasterImage } from "./layers/registry";
import { useFieldContours } from "./contourQueries";
import { usePanelRadar, usePlaceLabels, useRadarFrame, useRadarSiteFrame, useRadarSites, useSatelliteFrame, useStormReports, useSpcOutlooks, useWpcOutlook } from "./mapQueries";
import { useSurfaceLayer } from "./surfaceQueries";
import { useSpotterPositions } from "./spotterQueries";
import { fieldAuxiliaries, usePanelField, type PanelField } from "./panelField";
import type { MapRuntime } from "./runtime/MapRuntime";
import { useFieldTransition } from "./useFieldTransition";
import { useWeatherAlerts } from "./weatherAlertsQuery";
import { cachedPng, decodePng } from "./pngImages";
import { useActiveRadarFailure, useUnavailableRadarSites } from "./radarSiteAvailability";
import { mapKeys } from "../lib/backend/queryOptions";

const NO_STATIONS: readonly Station[] = [];
const NO_PLACES: readonly Place[] = [];
const NO_RADAR_SITES: readonly RadarSite[] = [];
type Path = readonly (readonly [number, number])[];

const domains = new WeakMap<ForecastModel, Path | null>();

/** The model's grid perimeter, closed; its bounds when only those are known; null for a global model. */
export function domainPath(model: ForecastModel): Path | null {
  if (domains.has(model)) {
    return domains.get(model) ?? null;
  }
  const { outline, bounds } = model;
  const first = outline[0];
  let path: Path | null = null;
  if (outline.length >= 3 && first !== undefined) {
    const last = outline.at(-1);
    path = last?.[0] === first[0] && last[1] === first[1] ? outline : [...outline, first];
  } else if (bounds.east - bounds.west < 359) {
    const { west, east, south, north } = bounds;
    path = [[west, south], [east, south], [east, north], [west, north], [west, south]];
  }
  domains.set(model, path);
  return path;
}

/** Share a frame; colour it only if Sharp uses it, then release it with the query's frame. */
export function useFieldImage(frame: FieldFrame | undefined, palette: Palette | undefined): FieldImage | null {
  return useMemo(() => frame === undefined || palette === undefined ? null : fieldImage(frame, palette), [frame, palette]);
}

/** Any backend frame that arrives as one PNG over lon/lat bounds. */
type PngFrame = Pick<RadarFrame, "png" | "bounds" | "validTime">;

/** Decode once across panels; keep this query's last good image during refresh errors. */
export function usePngImage(query: Pick<UseQueryResult<PngFrame>, "data" | "isError" | "refetch">, enabled: boolean, source: string, retainEarlier = true) {
  const frame = enabled ? query.data : undefined;
  const [decoded, setDecoded] = useState<{ frame: PngFrame; source: string; image: RasterImage } | null>(null);
  const [failure, setFailure] = useState<PngFrame | null>(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (frame === undefined) {
      return;
    }
    const display = new AbortController();
    decodePng(frame.png, display.signal).then(
      (image) => {
        if (!display.signal.aborted) {
          setDecoded({ frame, source, image: { image, bounds: frame.bounds } });
          setFailure(null);
        }
      },
      (error: unknown) => {
        if (!display.signal.aborted) {
          setFailure(frame);
          console.warn("[map] the frame could not be decoded", error);
        }
      },
    );
    return () => { display.abort(); };
  }, [frame, source, attempt]);
  const ready = frame === undefined ? undefined : cachedPng(frame.png);
  const image = useMemo(() => {
    if (frame === undefined) return null;
    if (ready !== undefined) return { image: ready, bounds: frame.bounds };
    const age = Date.parse(frame.validTime ?? "") - Date.parse(decoded?.frame.validTime ?? "");
    return decoded?.source === source && (decoded.frame === frame || retainEarlier && age >= 0 && age <= 10 * 60_000) ? decoded.image : null;
  }, [frame, ready, decoded, source, retainEarlier]);
  const failed = enabled && (query.isError || frame !== undefined && failure === frame);
  const issue = failed ? `${query.isError ? "Imagery could not be loaded" : "Imagery could not be decoded"}.${image !== null && decoded !== null ? ` Showing the earlier image from ${decoded.frame.validTime ?? "an unknown time"}.` : " No image is shown."}` : null;
  const decodedCurrent = frame !== undefined && (ready !== undefined || decoded?.frame === frame && failure !== frame);
  return { image, issue, decodedCurrent, retry: () => { if (enabled) { setAttempt((value) => value + 1); void query.refetch(); } } };
}

/** The outlooks this panel has loaded, keyed by product; a stable object while they do not change. */
function useOutlooks(panel: number, validTime: string | null): { outlooks: Readonly<Partial<Record<OutlookLayerKey, Outlook>>>; ready: boolean } {
  const live = useMapStore((state) => state.view === "live");
  const wpcDay = useMapStore((state) => state.wpcOutlookDay);
  const wpcWinterDay = useMapStore((state) => state.wpcWinterDay);
  const wpcWinterProduct = useMapStore((state) => state.wpcWinterProduct);
  const visible = useMapStore((state) => {
    const layers = panelLayers(state, panel);
    return [...OUTLOOK_KEYS.map((key) => layers[`spc-${key}` as const].visible), layers["wpc-ero"].visible, layers["wpc-winter"].visible].join();
  });
  const flags = visible.split(",").map((flag) => flag === "true");
  const queries = useSpcOutlooks(OUTLOOK_KEYS.map((_, i) => flags[i] === true && validTime !== null), validTime);
  const wpcVisible = !live && flags[OUTLOOK_KEYS.length] === true;
  const winterVisible = !live && flags[OUTLOOK_KEYS.length + 1] === true;
  const wpcQuery = useWpcOutlook(wpcVisible, validTime, wpcDay, "ero");
  const winterQuery = useWpcOutlook(winterVisible, validTime, wpcWinterDay, wpcWinterProduct);
  const ready = queries.every((query, index) => flags[index] !== true || validTime !== null && query.isSuccess && !query.isFetching)
    && (!wpcVisible || (wpcDay !== "auto" || validTime !== null) && wpcQuery.isSuccess && !wpcQuery.isFetching)
    && (!winterVisible || (wpcWinterDay !== "auto" || validTime !== null) && winterQuery.isSuccess && !winterQuery.isFetching);
  const [cat, torn, wind, hail] = queries.map((query) =>
    validTime !== null && !query.isError && query.data?.outlook?.covers === true ? query.data.outlook : undefined,
  );
  const wpcOutlook = wpcVisible && !wpcQuery.isError ? wpcQuery.data?.outlook ?? undefined : undefined;
  const ero = wpcOutlook !== undefined && (wpcDay !== "auto" || wpcOutlook.covers) ? wpcOutlook : undefined;
  const winterRaw = winterVisible && !winterQuery.isError ? winterQuery.data?.outlook ?? undefined : undefined;
  const winter = winterRaw !== undefined && (wpcWinterDay !== "auto" || winterRaw.covers) ? winterRaw : undefined;
  return useMemo(() => {
    const out: Partial<Record<OutlookLayerKey, Outlook>> = {};
    for (const [key, outlook] of [["cat", cat], ["torn", torn], ["wind", wind], ["hail", hail], ["ero", ero], ["winter", winter]] as const) {
      if (outlook !== undefined) {
        out[key] = outlook;
      }
    }
    return { outlooks: out, ready };
  }, [cat, torn, wind, hail, ero, winter, ready]);
}

/** Feeds a panel's runtime; returns the panel's field for its chip. */
export function usePanelScene(runtime: MapRuntime | null, panel: number): PanelField & { alerts: readonly WeatherAlert[] | null; issues: string[]; retry: () => void } {
  const field = usePanelField(panel);
  const image = useFieldImage(field.request === null || field.frame.isError ? undefined : field.frame.data, field.product?.palette);
  const stations = useStationCatalog().data?.stations ?? NO_STATIONS;
  const context = useForecastContext();
  const validTime = useWeatherTime();
  const live = useMapStore((state) => state.view === "live");
  const {
    radarSiteLabelsVisible, radarVisible, reportsVisible, surfaceVisible, placesVisible,
    satelliteVisible, warningsVisible, watchesVisible, spottersVisible, isobarsVisible,
  } = useMapStore(useShallow((state) => {
    const layers = panelLayers(state, panel);
    return {
      radarSiteLabelsVisible: layers["radar-site-labels"].visible,
      radarVisible: layers.radar.visible,
      reportsVisible: layers["storm-reports"].visible,
      surfaceVisible: layers["surface-plots"].visible,
      placesVisible: layers["place-labels"].visible,
      satelliteVisible: layers.satellite.visible,
      warningsVisible: layers.warnings.visible,
      watchesVisible: layers.watches.visible,
      spottersVisible: layers["spotter-network"].visible,
      isobarsVisible: layers.isobars.visible,
    };
  }));
  const radarSites = useRadarSites(live && radarSiteLabelsVisible).data?.sites ?? NO_RADAR_SITES;
  const { radarScope: scope, radarProduct: requestedRadarProduct, satelliteChannel: channel } = useMapStore((state) => panelWeather(state, panel));
  const reportWindowS = useMapStore((state) => panelReports(state, panel).reportWindowS);
  const reportFilter = useMapStore((state) => panelReports(state, panel).reportFilter);
  const { site, product: radarProduct, tilt } = usePanelRadar(panel);
  const historyTime = useLiveTrackingStore((state) => state.selectedTime === null ? null : liveTimestamp(state.selectedTime));
  const mosaic = usePngImage(useRadarFrame(radarProduct, live && radarVisible && scope === "mosaic", live ? validTime : null), live && radarVisible && scope === "mosaic", radarProduct ?? "default", false);
  const siteFrameQuery = useRadarSiteFrame(radarProduct, site, live && radarVisible && scope === "site", live ? validTime : null, tilt);
  const siteFrame = usePngImage(siteFrameQuery, live && radarVisible && scope === "site", `${site ?? ""}/${radarProduct ?? "reflectivity"}/${tilt}`, false);
  const selectedRadarSite = scope === "site" ? site : null;
  const activeSite = live && radarVisible && scope === "site" ? site : null;
  const activeFailure = useActiveRadarFailure(activeSite, mapKeys.radarSite(radarProduct, site ?? "", live ? historyTime : null, tilt), siteFrameQuery, siteFrame);
  const unavailableRadarSites = useUnavailableRadarSites(radarSites, requestedRadarProduct, historyTime, activeFailure, activeSite);
  const radarImage = scope === "site" ? siteFrame : mosaic;
  const radar = radarImage.image;
  const satellite = usePngImage(useSatelliteFrame(channel, validTime, live && satelliteVisible), live && satelliteVisible, channel);
  const alertsVisible = live && (warningsVisible || watchesVisible);
  const alertQuery = useWeatherAlerts(validTime, alertsVisible);
  const alerts = alertQuery.data?.alerts ?? null;
  const alertFailed = alertsVisible && historyTime === null && alertQuery.isError;
  const reportQuery = useStormReports(validTime, reportWindowS, reportFilter, reportsVisible);
  const reports = reportsVisible && !reportQuery.isError ? reportQuery.data?.reports ?? null : null;
  const surfaceQuery = useSurfaceLayer(surfaceVisible);
  const surfacePlots = surfaceVisible ? surfaceQuery.data?.plots ?? null : null;
  const { positions: spotterPositions } = useSpotterPositions(live && spottersVisible);
  const isobarsWanted = !live && isobarsVisible;
  // Pressure and wind composites keep their contour spec for the layer handoff.
  const standalonePressure = field.product?.key === "mslp" && !field.product.wind;
  const contourSpec = live || standalonePressure ? null : field.product?.contour ?? null;
  const auxiliaryWanted = field.request !== null && field.product !== null && fieldAuxiliaries(field.product);
  const contourQuery = useFieldContours(
    field.product?.key ?? null,
    field.request?.runTime ?? null,
    field.request?.forecastHour ?? null,
    auxiliaryWanted,
    field.request?.model,
    field.comparison !== null,
  );
  const contourLines = contourQuery.isError ? null : contourQuery.data ?? null;
  const pressureProduct = field.catalog.data?.products.find((product) => product.key === "mslp");
  const target = field.comparison?.target;
  const pressureTime = field.comparison === null
    ? (context?.fieldsAvailable === true ? { runTime: context.run, forecastHour: context.hour } : null)
    : target?.scheduled === true && field.catalog.data?.fieldModel === context?.model.key ? target : null;
  const isobarRequest = isobarsWanted && !field.catalog.isPlaceholderData && pressureProduct !== undefined && pressureTime !== null
    && pressureTime.forecastHour >= pressureProduct.minimumForecastHour
    && (pressureProduct.forecastHours?.includes(pressureTime.forecastHour) ?? true);
  const isobarQuery = useFieldContours(
    isobarRequest ? pressureProduct.key : null,
    isobarRequest ? pressureTime.runTime : null,
    isobarRequest ? pressureTime.forecastHour : null,
    isobarRequest,
    context?.model.key,
    field.comparison !== null,
  );
  const isobars = isobarRequest && !isobarQuery.isError ? isobarQuery.data ?? null : null;
  const outlookState = useOutlooks(panel, live ? null : validTime);
  const outlooks = outlookState.outlooks;
  const places = usePlaceLabels(import.meta.env.MODE === "fixture" && placesVisible).data?.places ?? NO_PLACES;
  const model = live ? undefined : context?.model;
  const domain = useMemo(() => (model === undefined ? null : domainPath(model)), [model]);
  const captureReady = (live || outlookState.ready)
    && (!reportsVisible || reportQuery.isSuccess && !reportQuery.isFetching)
    && (!auxiliaryWanted || contourQuery.isSuccess && !contourQuery.isFetching)
    && (!isobarRequest || isobarQuery.isSuccess && !isobarQuery.isFetching)
    && (!surfaceVisible || surfaceQuery.data !== undefined)
    && (!live || (!radarVisible || radarImage.decodedCurrent && radarImage.issue === null)
      && (!satelliteVisible || satellite.decodedCurrent && satellite.issue === null)
      && (!(warningsVisible || watchesVisible) || alertQuery.isSuccess && !alertQuery.isFetching));

  useEffect(() => {
    runtime?.setStations(stations);
  }, [runtime, stations]);
  useFieldTransition(runtime, image, model?.key);
  useEffect(() => {
    runtime?.setScene({ captureReady, captureTime: validTime, radar, satellite: satellite.image, reports, alerts, surfacePlots, spotterPositions, contourSpec, contours: contourLines, isobars, outlooks, domain, places, radarSites, selectedRadarSite, unavailableRadarSites });
  }, [runtime, captureReady, validTime, radar, satellite.image, reports, alerts, surfacePlots, spotterPositions, contourSpec, contourLines, isobars, outlooks, domain, places, radarSites, selectedRadarSite, unavailableRadarSites]);
  const missingWind = auxiliaryWanted && contourLines !== null && field.product?.wind === true && contourLines.wind === null;
  return { ...field, alerts, issues: [
    ...(radarImage.issue === null ? [] : [`Radar: ${radarImage.issue}`]),
    ...(satellite.issue === null ? [] : [`Satellite: ${satellite.issue}`]),
    ...(alertFailed ? [alertQuery.data === undefined ? "NWS warnings and watches unavailable."
      : `NWS update failed. Showing alerts from ${formatUtc(alertQuery.data.fetchedAt)}.`] : []),
    ...(surfaceVisible && surfaceQuery.isError && surfacePlots === null ? ["Surface observations unavailable."] : []),
    ...(auxiliaryWanted && contourQuery.isError ? ["Wind and contour overlays unavailable."] : []),
    ...(missingWind ? ["Wind barbs are missing from this frame."] : []),
    ...(isobarRequest && isobarQuery.isError ? ["Isobars unavailable."] : []),
  ], retry: () => {
    radarImage.retry();
    satellite.retry();
    if (alertFailed) void alertQuery.refetch();
    if (surfaceVisible) void surfaceQuery.refetch();
    if (auxiliaryWanted) void contourQuery.refetch();
    if (isobarRequest) void isobarQuery.refetch();
  } };
}
