// Forecast fields are immutable; timed live frames use their own session cache keys.

import { notifyManager, useQueries, useQuery, useQueryClient, type QueryClient, type UseQueryResult } from "@tanstack/react-query";
import { useBackendClient } from "../lib/backend/BackendProvider";
import type { RadarTilt } from "../types/map";
import type { BackendClient } from "../lib/backend/client";
import { requireForecastFrame } from "../lib/contracts/frames";
import { BASE_QUERY_OPTIONS, mapKeys, QUERY_KEYS, RADAR_HISTORY_STALE_MS } from "../lib/backend/queryOptions";
import { profileSettings } from "../lib/graphics/profileSettings";
import { useGraphicsStore } from "../stores/graphicsStore";
import { useLiveTrackingStore } from "../stores/liveTrackingStore";
import { panelWeather, useMapStore } from "../stores/mapStore";
import { useSoundingStore } from "../stores/soundingStore";
import { releaseTime } from "../features/sounding/soundingTime";
import { OUTLOOK_KEYS, type AvailabilityReport, type ContourLines, type FieldFrame, type PlaceLabels, type RadarFrame, type RadarSiteCatalog, type RadarSiteFrame, type ReportOptions, type SatelliteChannel, type SatelliteFrame, type SpcOutlook, type StormReports } from "../types/map";
import { nearestRadarSite } from "./nearestSite";
import { SPC_REFRESH_MS, useLatestWpcOutlook, useWpcOutlook, wpcOutlookQueryOptions } from "./outlookQueries";
import { panelRadar } from "./panelRadar";

const OUTLOOK_STALE_MS = 10 * 60_000;
const AVAILABILITY_STALE_MS = 10 * 60_000;
/** Used until the first radar frame states its own update interval. */
const RADAR_DEFAULT_REFRESH_MS = 120_000;

function radarRefreshMs(frame: RadarFrame | undefined): number {
  const seconds = frame?.updateIntervalS ?? 0;
  return seconds > 0 ? seconds * 1000 : RADAR_DEFAULT_REFRESH_MS;
}

export { useMapCatalog } from "./catalogQuery";
export { useLatestWpcOutlook, useWpcOutlook, wpcOutlookQueryOptions };

export interface FrameRequest {
  model: string;
  product: string;
  runTime: string;
  forecastHour: number;
}

/** Drops the oldest field frames no view observes, until the cache is within `budgetBytes`. */
export function trimFieldCache(queryClient: QueryClient, budgetBytes: number, incoming?: FieldFrame | ContourLines): void {
  // Estimate retained contour/point arrays alongside the compact winds and raster textures.
  const bytes = (frame: FieldFrame | ContourLines) => "cells" in frame ? 5 * frame.cells.byteLength
    : (frame.wind?.data.byteLength ?? 0) + frame.segments.length * 192 + (frame.labels?.length ?? 0) * 128
      + (frame.paths?.reduce((sum, path) => sum + 64 + path.length * 64, 0) ?? 0)
      // Pressure frames also retain their H/L centers and thickness level set.
      + (frame.centers?.length ?? 0) * 32
      + (frame.thickness?.labels.length ?? 0) * 128
      + (frame.thickness?.paths.reduce((sum, path) => sum + 96 + path.points.length * 64, 0) ?? 0);
  const cache = queryClient.getQueryCache();
  const queries = cache
    .findAll()
    .filter((query) => (query.queryKey[0] === "fields" || query.queryKey[0] === "contours") && query.state.data !== undefined)
    .sort((a, b) => a.state.dataUpdatedAt - b.state.dataUpdatedAt);
  // Budget raw uint16 cells plus both Sharp and Smooth RGBA images, including the arriving frame.
  let total = queries.reduce((sum, query) => sum + bytes(query.state.data as FieldFrame | ContourLines),
    incoming === undefined ? 0 : bytes(incoming));
  for (const query of queries) {
    if (total <= budgetBytes) {
      return;
    }
    if (query.getObserversCount() === 0) {
      total -= bytes(query.state.data as FieldFrame | ContourLines);
      notifyManager.batch(() => { cache.remove(query); });
    }
  }
}

export function fieldQueryOptions(client: BackendClient, queryClient: QueryClient, request: FrameRequest) {
  return {
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.field(request.product, request.runTime, request.forecastHour, request.model),
    queryFn: async ({ signal }: { signal: AbortSignal }) => {
      const frame = await client.getWeatherField(request.product, request.runTime, request.forecastHour, request.model, signal);
      const budget = profileSettings(useGraphicsStore.getState().effective.profile).cpuFieldCacheMb;
      trimFieldCache(queryClient, budget * 1024 * 1024, frame);
      return frame;
    },
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  } as const;
}

/** Only the requested product, run, and hour; no previous selection while loading. */
export function useFieldFrame(request: FrameRequest | null, exact = false): UseQueryResult<FieldFrame> {
  const client = useBackendClient();
  const queryClient = useQueryClient();
  const fallback: FrameRequest = { model: "hrrr", product: "", runTime: "", forecastHour: 0 };
  return useQuery({
    ...fieldQueryOptions(client, queryClient, request ?? fallback),
    enabled: request !== null,
    ...(exact && request !== null ? { select: (frame: FieldFrame) =>
      requireForecastFrame(frame, request.product, request.runTime, request.forecastHour) } : {}),
  });
}

/** Several frames at once (the timeline waits on every visible panel's frame). */
export function useFieldFrames(requests: readonly FrameRequest[]): UseQueryResult<FieldFrame>[] {
  const client = useBackendClient();
  const queryClient = useQueryClient();
  return useQueries({ queries: requests.map((request) => fieldQueryOptions(client, queryClient, request)) });
}

export function outlookQueryOptions(client: BackendClient, product: typeof OUTLOOK_KEYS[number], validTime: string) {
  return {
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.outlook(product, validTime),
    queryFn: ({ signal }: { signal: AbortSignal }) => client.getSpcOutlook(product, validTime, signal),
    staleTime: SPC_REFRESH_MS,
    gcTime: Number.POSITIVE_INFINITY,
  };
}

/** The four outlook products in OUTLOOK_KEYS order; `enabled[i]` turns each on. */
export function useSpcOutlooks(enabled: readonly boolean[], validTime: string | null): UseQueryResult<SpcOutlook>[] {
  const client = useBackendClient();
  const time = validTime ?? "";
  return useQueries({
    queries: OUTLOOK_KEYS.map((key, i) => ({
      ...outlookQueryOptions(client, key, time),
      enabled: enabled[i] === true && time !== "",
      refetchInterval: SPC_REFRESH_MS,
    })),
  });
}

export function useRadarFrame(product: string | null, enabled: boolean, validTime: string | null = null): UseQueryResult<RadarFrame> {
  const client = useBackendClient();
  const live = useMapStore((state) => state.view === "live");
  const followingLive = useLiveTrackingStore((state) => state.selectedTime === null);
  const time = live && followingLive ? null : validTime;
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.radar(product, time),
    queryFn: () => client.getRadarFrame(product, time),
    enabled,
    staleTime: (query) => time === null ? radarRefreshMs(query.state.data) : RADAR_HISTORY_STALE_MS,
    gcTime: Number.POSITIVE_INFINITY,
    refetchInterval: (query) => time === null ? radarRefreshMs(query.state.data) : false,
  });
}

/** The bundled catalogue and periodically refreshed OPERA sites. */
export function useRadarSites(enabled: boolean): UseQueryResult<RadarSiteCatalog> {
  const client = useBackendClient();
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.radarSites,
    queryFn: () => client.getRadarSites(),
    enabled,
    staleTime: 15 * 60_000,
    refetchInterval: 15 * 60_000,
  });
}

/** Use the pinned antenna or the nearest to the map centre; wait for the catalogue. */
export function useEffectiveRadarSite(panel?: number): string | null {
  return usePanelRadar(panel).site;
}

export function usePanelRadar(panel?: number) {
  const weather = useMapStore((state) => panelWeather(state, panel));
  const camera = useMapStore((state) => state.cameraSnapshot);
  const sites = useRadarSites(true).data?.sites;
  return panelRadar(weather, nearestRadarSite(sites ?? [], camera?.center[1] ?? 0, camera?.center[0] ?? 0), sites);
}

/** Key the frame by site so panning never refetches a pinned antenna. */
export function useRadarSiteFrame(
  product: string | null,
  site: string | null,
  enabled: boolean,
  validTime: string | null = null,
  tilt: RadarTilt = "0",
): UseQueryResult<RadarSiteFrame> {
  const client = useBackendClient();
  const queryClient = useQueryClient();
  const live = useMapStore((state) => state.view === "live");
  const followingLive = useLiveTrackingStore((state) => state.selectedTime === null);
  const time = live && followingLive ? null : validTime;
  const selection = panelRadar({ radarScope: "site", radarSite: site, radarProduct: product, radarTilt: tilt }, null,
    queryClient.getQueryData<RadarSiteCatalog>(mapKeys.radarSites)?.sites);
  const effectiveProduct = selection.product, effectiveTilt = selection.tilt;
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.radarSite(effectiveProduct, site ?? "", time, effectiveTilt),
    queryFn: () => client.getRadarSiteFrame({ site: site ?? "" }, effectiveProduct, time, effectiveTilt),
    enabled: enabled && site !== null && selection.supportedProducts?.length !== 0,
    staleTime: (query) => time === null ? radarRefreshMs(query.state.data) : RADAR_HISTORY_STALE_MS,
    gcTime: Number.POSITIVE_INFINITY,
    refetchInterval: (query) => time === null ? radarRefreshMs(query.state.data) : false,
  });
}

/** Keep the requested time and actual GOES scan time distinct. */
export function useSatelliteFrame(
  channel: SatelliteChannel,
  validTime: string | null,
  enabled: boolean,
): UseQueryResult<SatelliteFrame> {
  const client = useBackendClient();
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.satellite(channel, validTime ?? ""),
    queryFn: () => client.getSatelliteFrame(validTime ?? "", channel),
    enabled: enabled && validTime !== null,
    staleTime: OUTLOOK_STALE_MS,
    gcTime: Number.POSITIVE_INFINITY,
  });
}

/** Shared by visible panels and export preloading, including cancellation. */
export function reportQueryOptions(client: BackendClient, validTime: string, windowS: number, hazardFilter: string) {
  return {
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.reports(validTime, windowS, hazardFilter),
    queryFn: ({ signal }: { signal: AbortSignal }) => client.getStormReports(validTime, windowS, hazardFilter, signal),
    staleTime: OUTLOOK_STALE_MS,
    gcTime: Number.POSITIVE_INFINITY,
  };
}

/** Storm reports in a symmetric event window, filtered by this panel's hazard. */
export function useStormReports(
  validTime: string | null,
  windowS: number,
  hazardFilter: string,
  enabled: boolean,
): UseQueryResult<StormReports> {
  const client = useBackendClient();
  return useQuery({
    ...reportQueryOptions(client, validTime ?? "", windowS, hazardFilter),
    enabled: enabled && validTime !== null,
  });
}

/** The provider's own window and filter labels; static for the bridge's life. */
export function useReportOptions(enabled: boolean): UseQueryResult<ReportOptions> {
  const client = useBackendClient();
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.reportOptions,
    queryFn: () => client.getReportOptions(),
    enabled,
    staleTime: Number.POSITIVE_INFINITY,
  });
}

export function usePlaceLabels(enabled: boolean): UseQueryResult<PlaceLabels> {
  const client = useBackendClient();
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: QUERY_KEYS.places,
    queryFn: () => client.getPlaceLabels(),
    enabled,
    staleTime: Number.POSITIVE_INFINITY,
  });
}

export function useStationAvailability(observationTime: string | null, enabled = true): UseQueryResult<AvailabilityReport> {
  const client = useBackendClient();
  const date = useSoundingStore((state) => state.observed.date);
  const hour = useSoundingStore((state) => state.observed.hour);
  const time = enabled ? observationTime ?? releaseTime(date, hour) : null;
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.availability(time ?? ""),
    queryFn: () => client.getStationAvailability(time ?? ""),
    enabled: time !== null,
    staleTime: AVAILABILITY_STALE_MS,
    refetchInterval: AVAILABILITY_STALE_MS,
    // Opening another station view must not restart a failed shared check.
    retryOnMount: false,
  });
}
