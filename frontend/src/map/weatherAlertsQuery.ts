import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useCallback, useMemo, useSyncExternalStore } from "react";
import { useBackendClient } from "../lib/backend/BackendProvider";
import { failureOf, overlayAvailability } from "../lib/backend/errors";
import { BASE_QUERY_OPTIONS, mapKeys } from "../lib/backend/queryOptions";
import { queryEventKey } from "../lib/backend/useHasFetchingQuery";
import { LIVE_MINUTE, liveTimestamp, useLiveTrackingStore } from "../stores/liveTrackingStore";
import type { WeatherAlert, WeatherAlerts } from "../types/weatherAlerts";

// Limit the live display fallback to one NWS update cycle.
const MAX_ALERT_AGE_MINUTES = 5;

export function previousWeatherAlerts(client: QueryClient, now: number): WeatherAlerts | undefined {
  for (let age = 1; age <= MAX_ALERT_AGE_MINUTES; age++) {
    const time = liveTimestamp(now - age * LIVE_MINUTE);
    const snapshot = client.getQueryData<WeatherAlerts>(mapKeys.alerts(time));
    // A confirmed empty snapshot supersedes older warnings, too.
    if (snapshot !== undefined) return snapshot;
  }
  return undefined;
}

function sameBoundary(a: WeatherAlert["polygons"], b: WeatherAlert["polygons"]): boolean {
  if (a.length !== b.length) return false;
  return a.every((polygon, i) => {
    const other = b[i];
    return other?.length === polygon.length && polygon.every((ring, j) => {
      const points = other[j];
      if (points?.length !== ring.length) return false;
      for (let k = 0; k < ring.length; k++) {
        const point = ring[k], candidate = points[k];
        if (!point || !candidate || point[0] !== candidate[0] || point[1] !== candidate[1]) return false;
      }
      return true;
    });
  });
}

export function useWeatherAlerts(validTime: string | null, enabled: boolean) {
  const client = useBackendClient();
  const queryClient = useQueryClient();
  const queryKey = mapKeys.alerts(validTime ?? "");
  const previous = failureOf(queryClient.getQueryState(queryKey)?.error);
  const missingHistory = previous !== null && overlayAvailability(previous) === "historyUnavailable";
  const wanted = enabled && validTime !== null;
  const now = useLiveTrackingStore((state) => wanted && state.selectedTime === null ? state.now : null);
  const followingLive = now !== null && validTime === liveTimestamp(now);
  const { data, error, isError, isFetching, isSuccess, refetch } = useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey,
    queryFn: async () => {
      const snapshot = await client.getWeatherAlerts(validTime ?? "");
      if (!followingLive || !snapshot.alerts.length) return snapshot;
      const prior = previousWeatherAlerts(queryClient, now);
      if (!prior) return snapshot;
      // Each minute has its own cache key. Share only unchanged, read-only geometry.
      const boundaries = new Map(prior.alerts.map((alert) => [alert.id, alert.polygons]));
      const alerts = snapshot.alerts.map((alert) => {
        const polygons = boundaries.get(alert.id);
        return polygons && sameBoundary(polygons, alert.polygons) ? { ...alert, polygons } : alert;
      });
      return { ...snapshot, alerts };
    },
    enabled: wanted && !missingHistory,
    meta: { reportUnavailable: wanted && missingHistory },
    // Mounting another panel cannot make an uncached historical snapshot exist.
    retryOnMount: !missingHistory,
    staleTime: followingLive ? LIVE_MINUTE : Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  });

  // A request may finish after the clock has switched to the next minute.
  // Observe the cached snapshot without refetching or copying it to the new key.
  const waiting = followingLive && data === undefined;
  const fallback = useSyncExternalStore(
    useCallback((notify: () => void) => {
      if (!waiting) return () => undefined;
      return queryClient.getQueryCache().subscribe((event) => {
        if ((event.type === "updated" || event.type === "removed") && queryEventKey(event)[0] === "weather-alerts") notify();
      });
    }, [queryClient, waiting]),
    useCallback(() => waiting ? previousWeatherAlerts(queryClient, now) : undefined, [now, queryClient, waiting]),
  );
  const displayed = useMemo(() => {
    if (!wanted) return undefined;
    if (fallback === undefined || now === null) return data;
    const alerts = fallback.alerts.filter((alert) => Date.parse(alert.expires) > now);
    return alerts.length === fallback.alerts.length ? fallback : { ...fallback, alerts };
  }, [data, fallback, now, wanted]);
  const isPrevious = displayed !== undefined && (displayed !== data || isError);
  return { data: displayed, isPrevious, error, isError, isFetching, isSuccess, refetch };
}
