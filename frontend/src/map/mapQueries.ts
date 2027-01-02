// Forecast fields are immutable; timed live frames use their own session cache keys.

import { notifyManager, useQueries, useQuery, useQueryClient, type QueryClient, type UseQueryResult } from "@tanstack/react-query";
import { useBackendClient } from "../lib/backend/BackendProvider";
import type { BackendClient } from "../lib/backend/client";
import { BackendFailure } from "../lib/backend/errors";
import { requireForecastFrame } from "../lib/contracts/frames";
import { BASE_QUERY_OPTIONS, mapKeys, QUERY_KEYS } from "../lib/backend/queryOptions";
import { profileSettings } from "../lib/graphics/profileSettings";
import { useGraphicsStore } from "../stores/graphicsStore";
import { useLiveTrackingStore } from "../stores/liveTrackingStore";
import { useSoundingStore } from "../stores/soundingStore";
import { releaseTime } from "../features/sounding/soundingTime";
import { OUTLOOK_KEYS, type AvailabilityReport, type ContourLines, type FieldFrame, type PlaceLabels, type ReportOptions, type SatelliteChannel, type SatelliteFrame, type SpcOutlook, type StormReports } from "../types/map";
import { SPC_REFRESH_MS, useLatestWpcOutlook, useWpcOutlook, wpcOutlookQueryOptions } from "./outlookQueries";

const OUTLOOK_STALE_MS = 10 * 60_000;
const AVAILABILITY_STALE_MS = 10 * 60_000;

export { useMapCatalog } from "./catalogQuery";
export { useLatestWpcOutlook, useWpcOutlook, wpcOutlookQueryOptions };
export { useEffectiveRadarSite, usePanelRadar, useRadarFrame, useRadarSiteFrame, useRadarSites } from "./radarQueries";

export interface FrameRequest {
  model: string;
  product: string;
  runTime: string;
  forecastHour: number;
}

const frameByteSizes = new WeakMap<FieldFrame | ContourLines, number>();

function frameBytes(frame: FieldFrame | ContourLines): number {
  const cached = frameByteSizes.get(frame);
  if (cached !== undefined) return cached;
  // Estimate retained contour/point arrays alongside the compact winds and raster textures.
  const size = "cells" in frame ? 5 * frame.cells.byteLength
    : (frame.wind?.data.byteLength ?? 0) + frame.segments.length * 192 + (frame.labels?.length ?? 0) * 128
      + (frame.paths?.reduce((sum, path) => sum + 64 + path.length * 64, 0) ?? 0)
      // Pressure frames also retain their H/L centers and thickness level set.
      + (frame.centers?.length ?? 0) * 32
      + (frame.thickness?.labels.length ?? 0) * 128
      + (frame.thickness?.paths.reduce((sum, path) => sum + 96 + path.points.length * 64, 0) ?? 0);
  frameByteSizes.set(frame, size);
  return size;
}

/** Drops the oldest field frames no view observes, until the cache is within `budgetBytes`. */
export function trimFieldCache(queryClient: QueryClient, budgetBytes: number, incoming?: FieldFrame | ContourLines): void {
  const cache = queryClient.getQueryCache();
  const queries = cache
    .findAll()
    .filter((query) => (query.queryKey[0] === "fields" || query.queryKey[0] === "contours") && query.state.data !== undefined)
    .sort((a, b) => a.state.dataUpdatedAt - b.state.dataUpdatedAt);
  // Budget raw uint16 cells plus both Sharp and Smooth RGBA images, including the arriving frame.
  let total = queries.reduce((sum, query) => sum + frameBytes(query.state.data as FieldFrame | ContourLines),
    incoming === undefined ? 0 : frameBytes(incoming));
  const evicted: typeof queries = [];
  for (const query of queries) {
    if (total <= budgetBytes) break;
    if (query.getObserversCount() === 0) {
      total -= frameBytes(query.state.data as FieldFrame | ContourLines);
      evicted.push(query);
    }
  }
  if (evicted.length > 0) {
    notifyManager.batch(() => {
      for (const query of evicted) cache.remove(query);
    });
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

/** A scan may answer several minute requests. Share only the PNG, and only if its bytes match. */
export function satelliteRequest(client: BackendClient, channel: SatelliteChannel, time: string) {
  return {
    queryKey: mapKeys.satellite(channel, time),
    queryFn: async (context?: { client: QueryClient }) => {
      const frame = await client.getSatelliteFrame(time, channel);
      const prior = context?.client.getQueriesData<SatelliteFrame>({ queryKey: ["satellite", channel] })
        .findLast(([, item]) => item?.validTime === frame.validTime && item.satellite === frame.satellite
          && item.product === frame.product && item.png.size === frame.png.size)?.[1];
      if (!prior || prior.png === frame.png) return frame;
      const [a, b] = await Promise.all([prior.png.arrayBuffer(), frame.png.arrayBuffer()]);
      const previous = new Uint8Array(a), incoming = new Uint8Array(b);
      for (let i = 0; i < incoming.length; i++) if (incoming[i] !== previous[i]) return frame;
      return { ...frame, png: prior.png };
    },
  };
}

/** Keep the requested time and actual GOES scan time distinct. */
export function useSatelliteFrame(
  channel: SatelliteChannel,
  validTime: string | null,
  enabled: boolean,
): UseQueryResult<SatelliteFrame> {
  const client = useBackendClient();
  const queryClient = useQueryClient();
  const request = satelliteRequest(client, channel, validTime ?? "");
  const wanted = enabled && validTime !== null;
  const playback = useLiveTrackingStore((state) => state.playing && state.selectedTime !== null);
  // The preloader already attempted this step. Manual retry and the next loop can try again.
  const failedStep = playback && queryClient.getQueryState(request.queryKey)?.status === "error";
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    ...request,
    enabled: wanted && !failedStep,
    meta: { reportUnavailable: wanted && failedStep },
    // Live updates use a new key each minute. A prepared playback key already has its scan.
    staleTime: Number.POSITIVE_INFINITY,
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
    // UWyo already retries inside one deadline. Keep the usual retries for a busy bridge.
    retry: (count, error) => error instanceof BackendFailure && error.error.code !== "STATION_LIST_UNAVAILABLE"
      && BASE_QUERY_OPTIONS.retry(count, error),
    retryOnMount: false,
  });
}
