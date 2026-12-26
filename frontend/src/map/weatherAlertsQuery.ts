import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { useBackendClient } from "../lib/backend/BackendProvider";
import { failureOf, overlayAvailability } from "../lib/backend/errors";
import { BASE_QUERY_OPTIONS, mapKeys } from "../lib/backend/queryOptions";
import { LIVE_MINUTE, liveTimestamp, useLiveTrackingStore } from "../stores/liveTrackingStore";
import type { WeatherAlerts } from "../types/weatherAlerts";

// Limit the live display fallback to one NWS update cycle.
const MAX_ALERT_AGE_MINUTES = 5;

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
    queryFn: () => client.getWeatherAlerts(validTime ?? ""),
    enabled: wanted && !missingHistory,
    meta: { reportUnavailable: wanted && missingHistory },
    // Mounting another panel cannot make an uncached historical snapshot exist.
    retryOnMount: !missingHistory,
    staleTime: followingLive ? LIVE_MINUTE : Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  });

  // Keep the previous polygons on screen without caching them under the new
  // minute. An empty response supersedes every older snapshot, too.
  const displayed = useMemo(() => {
    if (!wanted) return undefined;
    if (data !== undefined || !followingLive) return data;
    for (let age = 1; age <= MAX_ALERT_AGE_MINUTES; age++) {
      const time = liveTimestamp(now - age * LIVE_MINUTE);
      const snapshot = queryClient.getQueryData<WeatherAlerts>(mapKeys.alerts(time));
      if (snapshot === undefined) continue;
      const alerts = snapshot.alerts.filter((alert) => Date.parse(alert.expires) > now);
      return alerts.length === snapshot.alerts.length ? snapshot : { ...snapshot, alerts };
    }
    return undefined;
  }, [data, followingLive, now, queryClient, wanted]);
  const isPrevious = displayed !== undefined && (displayed !== data || isError);
  return { data: displayed, isPrevious, error, isError, isFetching, isSuccess, refetch };
}
