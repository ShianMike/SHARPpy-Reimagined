import { useQuery, useQueryClient, type UseQueryResult } from "@tanstack/react-query";
import { useBackendClient } from "../lib/backend/BackendProvider";
import { BASE_QUERY_OPTIONS, mapKeys, RADAR_HISTORY_STALE_MS } from "../lib/backend/queryOptions";
import { useLiveTrackingStore } from "../stores/liveTrackingStore";
import { panelWeather, useMapStore } from "../stores/mapStore";
import type { RadarFrame, RadarSiteCatalog, RadarSiteFrame, RadarTilt } from "../types/map";
import { DEFAULT_CAMERA_CENTER } from "./runtime/camera";
import { nearestRadarSite } from "./nearestSite";
import { panelRadar } from "./panelRadar";

/** Used until the first radar frame states its own update interval. */
const RADAR_DEFAULT_REFRESH_MS = 120_000;

function radarRefreshMs(frame: RadarFrame | undefined): number {
  const seconds = frame?.updateIntervalS ?? 0;
  return seconds > 0 ? seconds * 1000 : RADAR_DEFAULT_REFRESH_MS;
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
  const live = useMapStore((state) => state.view === "live");
  const weather = useMapStore((state) => panelWeather(state, panel));
  const sites = useRadarSites(live).data?.sites;
  const nearest = useMapStore((state) => {
    if (!live || (weather.radarScope === "site" && weather.radarSite !== null) || sites === undefined || sites.length === 0) return null;
    const [lng, lat] = state.cameraSnapshot?.center ?? DEFAULT_CAMERA_CENTER;
    return nearestRadarSite(sites, lat, lng);
  });
  return panelRadar(weather, nearest, sites);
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
