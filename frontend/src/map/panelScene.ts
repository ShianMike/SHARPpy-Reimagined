import { ensembleMemberKey } from "./mapParameters";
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
import { LIVE_MINUTE, liveTimestamp, useLiveTrackingStore } from "../stores/liveTrackingStore";
import { useStationCatalog } from "../stations/stationQueries";
import { panelLayers, panelWeather, panelReports, useMapStore } from "../stores/mapStore";
import type { Station } from "../types/contracts";
import type { WeatherAlert } from "../types/weatherAlerts";
import { OUTLOOK_KEYS, type FieldFrame, type Outlook, type OutlookLayerKey, type Palette, type Place, type RadarFrame, type RadarSite } from "../types/map";
import { fieldImage } from "./fieldImages";
import { domainPath } from "./modelDomain";
import type { FieldImage, RasterImage } from "./layers/registry";
import { useFieldContours } from "./contourQueries";
import { usePanelRadar, usePlaceLabels, useRadarFrame, useRadarSiteFrame, useRadarSites, useSatelliteFrame, useStormReports, useSpcOutlooks, useWpcOutlook } from "./mapQueries";
import { useSurfaceLayer } from "./surfaceQueries";
import { useSpotterPositions } from "./spotterQueries";
import { fieldAuxiliaries, usePanelField, type PanelField } from "./panelField";
import type { MapRuntime } from "./runtime/MapRuntime";
import { useFieldTransition } from "./useFieldTransition";
import { useWeatherAlerts } from "./weatherAlertsQuery";
import { cachedPng, decodePng, retainPng } from "./pngImages";
import { useActiveRadarFailure, useUnavailableRadarSites } from "./radarSiteAvailability";
import { radarSiteCode } from "./panelRadar";
import { mapKeys } from "../lib/backend/queryOptions";

const NO_STATIONS: readonly Station[] = [];
const NO_PLACES: readonly Place[] = [];
const NO_RADAR_SITES: readonly RadarSite[] = [];

export { domainPath };

/** Share a frame; colour it only if Sharp uses it, then release it with the query's frame. */
export function useFieldImage(frame: FieldFrame | undefined, palette: Palette | undefined): FieldImage | null {
  return useMemo(() => frame === undefined || palette === undefined ? null : fieldImage(frame, palette), [frame, palette]);
}

/** Any backend frame that arrives as one PNG over lon/lat bounds. */
type PngFrame = Pick<RadarFrame, "png" | "bounds" | "validTime"> & { requestedTime?: string };
type SatelliteClock = { time: string; following: boolean; playing: boolean };
const MAX_SCAN_AGE = 20 * LIVE_MINUTE;

/** Only continuous GOES updates may display an earlier scan. Radar and manual selections are exact. */
export function usePngImage(query: Pick<UseQueryResult<PngFrame>, "data" | "isError" | "refetch" | "isFetching">, enabled: boolean, source: string, clock: SatelliteClock | false = false) {
  const target = clock ? Date.parse(clock.time) : 0;
  const following = clock && clock.following;
  const expired = enabled && clock && query.data !== undefined && target - Date.parse(query.data.validTime ?? "") > MAX_SCAN_AGE;
  const frame = enabled && !expired ? query.data : undefined;
  const [decoded, setDecoded] = useState<{ frame: PngFrame; source: string; following: boolean; image: RasterImage } | null>(null);
  const [failure, setFailure] = useState<PngFrame | null>(null);
  const [attempt, setAttempt] = useState(0);
  const age = target - Date.parse(decoded?.frame.validTime ?? "");
  const retain = enabled && clock && (following || clock.playing) && decoded?.source === source
    && decoded.following === following && age >= 0 && age <= MAX_SCAN_AGE
    && target >= Date.parse(decoded.frame.requestedTime ?? decoded.frame.validTime ?? "");
  // Forget a previous selection even if the user switches back before the next PNG arrives.
  if (decoded && !retain && (decoded.frame !== frame || decoded.source !== source || decoded.following !== following)) setDecoded(null);
  if (failure && failure !== frame) setFailure(null);
  const retainedPng = retain && decoded.frame !== frame ? decoded.frame.png : undefined;
  useEffect(() => retainedPng && retainPng(retainedPng), [retainedPng]);
  useEffect(() => {
    if (frame === undefined) return;
    const display = new AbortController();
    decodePng(frame.png, display.signal).then(
      (image) => {
        if (!display.signal.aborted) {
          setDecoded({ frame, source, following, image: { image, bounds: frame.bounds } });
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
  }, [frame, source, following, attempt]);
  const ready = frame === undefined ? undefined : cachedPng(frame.png);
  const image = useMemo(() => {
    if (decoded && decoded.frame === frame) return decoded.image;
    if (frame && ready) return { image: ready, bounds: frame.bounds };
    return retain ? decoded.image : null;
  }, [frame, ready, decoded, retain]);
  const failed = enabled && (expired || query.isError || frame !== undefined && failure === frame);
  const shownTime = ready !== undefined ? frame?.validTime : decoded?.frame.validTime;
  const issue = failed ? (query.isError ? "Image request failed." : expired ? "No GOES scan within 20 minutes." : "Image could not be decoded.")
    + (image === null ? "" : shownTime ? ` Showing ${formatUtc(shownTime)}.` : " Showing the last image.") : null;
  const decodedCurrent = frame !== undefined && (ready !== undefined || decoded?.frame === frame && failure !== frame);
  const retainedTime = image && (!decodedCurrent || failed || query.isFetching) ? shownTime ?? null : null;
  const retry = () => {
    if (!enabled || query.isFetching) return;
    if (frame && failure === frame) setAttempt((value) => value + 1);
    void query.refetch();
  };
  return { image, issue, decodedCurrent, retainedTime, busy: query.isFetching, retry };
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

export interface PanelIssue {
  layer: "radar" | "satellite" | "alerts" | "surface" | "wind" | "isobars";
  title: string;
  detail?: string;
  busy: boolean;
  retry: () => void;
}

/** Feeds a panel's runtime; returns the panel's field for its chip. */
export function usePanelScene(runtime: MapRuntime | null, panel: number): PanelField & { alerts: readonly WeatherAlert[] | null; issues: PanelIssue[]; retainedSatelliteTime: string | null } {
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
  const playing = useLiveTrackingStore((state) => state.playing);
  const satellite = usePngImage(useSatelliteFrame(channel, validTime, live && satelliteVisible), live && satelliteVisible, channel,
    validTime !== null && { time: validTime, following: historyTime === null, playing });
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
    field.product === null ? null : ensembleMemberKey(field.product.key, field.request?.product),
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
    isobarRequest ? ensembleMemberKey(pressureProduct.key, field.variant?.key) : null,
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
  const domain = model === undefined ? null : domainPath(model, field.product?.key);
  const captureReady = (live || outlookState.ready)
    && (!reportsVisible || reportQuery.isSuccess && !reportQuery.isFetching)
    && (!auxiliaryWanted || contourQuery.isSuccess && !contourQuery.isFetching)
    && (!isobarRequest || isobarQuery.isSuccess && !isobarQuery.isFetching)
    && (!surfaceVisible || surfaceQuery.data !== undefined)
    && (!live || (!radarVisible || radarImage.decodedCurrent && radarImage.issue === null)
      && (!satelliteVisible || satellite.decodedCurrent && !satellite.busy && satellite.issue === null)
      && (!(warningsVisible || watchesVisible) || alertQuery.isSuccess && !alertQuery.isFetching));

  useEffect(() => {
    runtime?.setStations(stations);
  }, [runtime, stations]);
  useFieldTransition(runtime, image, model?.key);
  useEffect(() => {
    runtime?.setScene({ captureReady, captureTime: validTime, radar, satellite: satellite.image, reports, alerts, surfacePlots, spotterPositions, contourSpec, contours: contourLines, isobars, outlooks, domain, places, radarSites, selectedRadarSite, unavailableRadarSites });
  }, [runtime, captureReady, validTime, radar, satellite.image, reports, alerts, surfacePlots, spotterPositions, contourSpec, contourLines, isobars, outlooks, domain, places, radarSites, selectedRadarSite, unavailableRadarSites]);
  const missingWind = auxiliaryWanted && contourLines !== null && field.product?.wind === true && contourLines.wind === null;
  const issues: PanelIssue[] = [];
  if (radarImage.issue !== null) {
    const name = scope === "mosaic" ? "Radar mosaic" : site === null ? "Radar" : `${radarSiteCode(site)} radar`;
    issues.push({ layer: "radar", title: name, detail: radarImage.issue, busy: radarImage.busy, retry: radarImage.retry });
  }
  if (satellite.issue !== null) {
    issues.push({ layer: "satellite", title: "Satellite", detail: satellite.issue, busy: satellite.busy, retry: satellite.retry });
  }
  if (alertFailed) {
    issues.push({ layer: "alerts", title: "NWS update failed",
      detail: alertQuery.data === undefined ? "Warnings and watches unavailable." : `Showing alerts from ${formatUtc(alertQuery.data.fetchedAt)}.`,
      busy: alertQuery.isFetching, retry: () => { void alertQuery.refetch(); } });
  }
  if (surfaceVisible && surfaceQuery.isError && surfacePlots === null) {
    issues.push({ layer: "surface", title: "Surface observations unavailable", busy: surfaceQuery.isFetching, retry: () => { void surfaceQuery.refetch(); } });
  }
  if (auxiliaryWanted && contourQuery.isError || missingWind) {
    issues.push({ layer: "wind", title: missingWind ? "Wind barbs missing from this frame" : "Wind and contours unavailable",
      busy: contourQuery.isFetching, retry: () => { void contourQuery.refetch(); } });
  }
  if (isobarRequest && isobarQuery.isError) {
    issues.push({ layer: "isobars", title: "Isobars unavailable", busy: isobarQuery.isFetching, retry: () => { void isobarQuery.refetch(); } });
  }
  return { ...field, alerts, issues, retainedSatelliteTime: satellite.retainedTime };
}
