import { hashKey, type Query, type QueryClient, type QueryKey } from "@tanstack/react-query";
import type { BackendClient } from "../../lib/backend/client";
import { BackendFailure, overlayAvailability } from "../../lib/backend/errors";
import { BASE_QUERY_OPTIONS, mapKeys, RADAR_HISTORY_STALE_MS } from "../../lib/backend/queryOptions";
import { liveTimestamp, useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { panelLayers, panelReports, panelWeather, type MapState } from "../../stores/mapStore";
import type { RadarSite } from "../../types/map";
import type { WeatherAlert } from "../../types/weatherAlerts";
import { satelliteRequest } from "../../map/mapQueries";
import { panelRadar } from "../../map/panelRadar";
import { previousWeatherAlerts } from "../../map/weatherAlertsQuery";

export interface LiveRequest {
  queryKey: QueryKey;
  queryFn: () => Promise<unknown>;
}

/** An uncached past alert snapshot cannot appear on a later playback loop. */
export function fetchLiveRequest(queryClient: QueryClient, request: LiveRequest, refresh = false): Promise<unknown> {
  const previous = queryClient.getQueryState(request.queryKey);
  if (previous?.error instanceof BackendFailure && overlayAvailability(previous.error.error) === "historyUnavailable") return Promise.reject(previous.error);
  const radar = request.queryKey[0] === "radar" || request.queryKey[0] === "radar-site";
  const staleTime = refresh || radar && !isLiveQuery(request.queryKey) ? 0 : radar ? RADAR_HISTORY_STALE_MS : Number.POSITIVE_INFINITY;
  return queryClient.query({ ...BASE_QUERY_OPTIONS, ...request, staleTime,
    gcTime: Number.POSITIVE_INFINITY, retry: false });
}

/** Use the same source addresses as the displayed layers. */
export function liveRequests(client: BackendClient, state: MapState, site: string | null, time: string, sites: readonly RadarSite[] = [], followingLive = false): LiveRequest[] {
  const requests: LiveRequest[] = [];
  const liveState: MapState = { ...state, view: "live" };
  const radarTime = followingLive ? null : time;
  for (let panel = 0; panel < state.panelLayout; panel++) {
    const layers = panelLayers(liveState, panel);
    const weather = panelWeather(liveState, panel);
    const reports = panelReports(liveState, panel);
    const { satelliteChannel: channel, radarScope } = weather;
    const { site: selectedSite, product, tilt, supportedProducts } = panelRadar(weather, site, sites);
    if (layers.radar.visible) {
      if (radarScope === "site" && selectedSite !== null && supportedProducts?.length !== 0) requests.push({ queryKey: mapKeys.radarSite(product, selectedSite, radarTime, tilt), queryFn: () => client.getRadarSiteFrame({ site: selectedSite }, product, radarTime, tilt) });
      if (radarScope === "mosaic") requests.push({ queryKey: mapKeys.radar(product, radarTime), queryFn: () => client.getRadarFrame(product, radarTime) });
    }
    if (layers.satellite.visible) requests.push(satelliteRequest(client, channel, time));
    if (layers.warnings.visible || layers.watches.visible) requests.push({ queryKey: mapKeys.alerts(time), queryFn: () => client.getWeatherAlerts(time) });
    if (layers["storm-reports"].visible) requests.push({ queryKey: mapKeys.reports(time, reports.reportWindowS, reports.reportFilter), queryFn: () => client.getStormReports(time, reports.reportWindowS, reports.reportFilter) });
  }
  return [...new Map(requests.map((request) => [hashKey(request.queryKey), request])).values()];
}

const LIVE_PREFIXES = new Set(["radar", "radar-site", "satellite", "weather-alerts", "reports"]);
export function isLiveQuery(key: QueryKey): boolean {
  return typeof key[0] === "string" && LIVE_PREFIXES.has(key[0]) && key.some((part) => typeof part === "string" && /^\d{4}-\d{2}-\d{2}T/u.test(part));
}

// Measured in V8 with 427k and 500k points, including each coordinate pair's array.
const BYTES_PER_ALERT_POINT = 72;

/** Bound alert geometry and compressed imagery. Decoded bitmaps have a separate budget. */
export function trimLiveCache(client: QueryClient, budgetBytes = 128 * 1024 * 1024, keep: readonly QueryKey[] = []): void {
  const prepared = new Set(keep.map((key) => hashKey(key)));
  const { now, selectedTime } = useLiveTrackingStore.getState();
  const current = selectedTime === null ? client.getQueryCache().find({ queryKey: mapKeys.alerts(liveTimestamp(now)) }) : undefined;
  const fallback = current && current.getObserversCount() > 0 && current.state.data === undefined
    ? previousWeatherAlerts(client, now) : undefined;
  const retained = (query: Query): boolean =>
    prepared.has(query.queryHash) || query.getObserversCount() > 0 || query.state.fetchStatus === "fetching"
    || (fallback !== undefined && query.state.data === fallback);
  const queries = client.getQueryCache().findAll({ predicate: (query) => isLiveQuery(query.queryKey) })
    .sort((a, b) => Number(retained(b)) - Number(retained(a)) ||
      Math.max(b.state.dataUpdatedAt, b.state.errorUpdatedAt) - Math.max(a.state.dataUpdatedAt, a.state.errorUpdatedAt));
  const counted = new Set<WeatherAlert["polygons"]>();
  const images = new Set<Blob>();
  let bytes = 0, count = 0;
  for (const query of queries) {
    const data = query.state.data as { png?: unknown; alerts?: readonly WeatherAlert[] } | undefined;
    const png = data?.png instanceof Blob ? data.png : undefined;
    let size = png && !images.has(png) ? png.size : 0;
    const boundaries = data?.alerts?.filter(({ polygons }) => !counted.has(polygons));
    if (boundaries) {
      for (const { polygons } of boundaries) {
        for (const polygon of polygons) for (const ring of polygon) size += ring.length * BYTES_PER_ALERT_POINT;
      }
    }
    if (!retained(query) && (bytes + size > budgetBytes || count >= 128)) {
      client.removeQueries({ queryKey: query.queryKey, exact: true });
      continue;
    }
    if (png) images.add(png);
    if (boundaries) for (const { polygons } of boundaries) counted.add(polygons);
    bytes += size;
    count++;
  }
}
