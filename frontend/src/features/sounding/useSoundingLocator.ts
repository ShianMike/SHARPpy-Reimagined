import { useEffect, useState, useSyncExternalStore } from "react";
import { skipToken, useQuery } from "@tanstack/react-query";
import { captureSoundingMap, mapContextMatchesSounding, soundingMapContext, soundingMapRevision, subscribeSoundingMapContext, type SoundingMapSnapshot } from "../../map/runtime/soundingLocator";
import { useForecastStore } from "../../stores/forecastStore";
import { useUiStore } from "../../stores/uiStore";
import { useAppStore } from "../../stores/appStore";
import { panelLayers, useMapStore } from "../../stores/mapStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { formatCoordinates } from "../../stations/stationFormat";
import type { SoundingView } from "../../types/soundingView";
import { composeSoundingLocator } from "./soundingLocatorImage";

const composedCache = new WeakMap<Blob, { snapshot: SoundingMapSnapshot; location: string; width: number; height: number; result: SoundingView }>();

export function useSoundingLocatorSource(id: string, timeIndex: number) {
  const summary = useSoundingStore((state) => state.open.find((item) => item.soundingId === id));
  const beta = useUiStore((s) => s.soundingLayout === "beta");
  const panel = useMapStore((state) => state.activePanel);
  const mapView = useMapStore((state) => state.view);
  const exporting = useForecastStore((state) => state.exporting);
  const context = useSyncExternalStore(subscribeSoundingMapContext, () => soundingMapContext(panel), () => null);
  if (!summary || (!(beta && summary.kind === "file") && (summary.latitude == null || summary.longitude == null))
    || mapView !== "map" || exporting
    || context === null || !mapContextMatchesSounding(context, summary, timeIndex)) return null;
  return { context, latitude: summary.latitude, longitude: summary.longitude, stationName: summary.stationName };
}

/** Capture the displayed map for the matching render without delaying the sounding image. */
export function useSoundingLocator(id: string, timeIndex: number, source: ReturnType<typeof useSoundingLocatorSource>,
  view: SoundingView | undefined, isPlaceholder = false) {
  const context = source?.context ?? null;
  const projection = useMapStore((state) => state.projection);
  const layers = useMapStore((state) => context === null ? null : panelLayers(state, context.panel));
  const layerOrder = useMapStore((state) => state.layerOrder);
  const camera = useMapStore((state) => state.cameraSnapshot);
  const station = useAppStore((state) => state.selectedStationId);
  const bounds = isPlaceholder ? undefined : view?.locatorBounds;
  const position = source?.latitude != null && source.longitude != null
    ? { latitude: source.latitude, longitude: source.longitude } : bounds?.position;
  const location = source?.stationName?.trim() || bounds?.location || (position ? formatCoordinates(position) : "");
  const size = bounds === undefined || view === undefined ? undefined : {
    width: Math.ceil((bounds.right - bounds.left) * view.width),
    height: Math.ceil((bounds.bottom - bounds.top) * view.height),
  };
  const enabled = size !== undefined && source !== null && position !== undefined;
  const snapshot = useQuery({
    queryKey: ["soundings", "locator", id, timeIndex, soundingMapRevision(context), context?.panel, projection, camera, layers, layerOrder, station, position, size],
    retry: false,
    staleTime: Infinity,
    refetchOnMount: (query) => query.state.data == null,
    gcTime: 5 * 60_000,
    queryFn: enabled ? ({ signal }) => captureSoundingMap(source.context, position.latitude, position.longitude, size,
      AbortSignal.any([signal, AbortSignal.timeout(8_000)])) : skipToken,
  });
  const [composed, setComposed] = useState<{ view: SoundingView; snapshot: SoundingMapSnapshot; location: string; result: SoundingView } | null>(null);
  const snapshotData = snapshot.data as SoundingMapSnapshot | null | undefined;
  const current = enabled && !snapshot.isFetching ? snapshotData ?? null : null;
  const cachedHit = view !== undefined && current !== null ? composedCache.get(view.image) : undefined;
  const cachedResult = cachedHit !== undefined && cachedHit.snapshot === current && cachedHit.location === location
    && cachedHit.width === view?.width && cachedHit.height === view.height ? cachedHit.result : undefined;
  useEffect(() => {
    if (view === undefined || current === null || cachedResult !== undefined) return;
    let active = true;
    void composeSoundingLocator(view, current, location).then((result) => {
      composedCache.set(view.image, { snapshot: current, location, width: view.width, height: view.height, result });
      if (active) setComposed({ view, snapshot: current, location, result });
    }, (error: unknown) => {
      console.warn("[sounding] locator image could not be composed", error);
      if (active) setComposed({ view, snapshot: current, location, result: view });
    });
    return () => { active = false; };
  }, [view, current, location, cachedResult]);
  const finished = view !== undefined && current !== null && (cachedResult !== undefined
    || (composed?.view === view && composed.snapshot === current && composed.location === location));
  const result = finished ? (cachedResult ?? composed?.result ?? view) : view;
  const inset = result?.image !== view?.image ? result?.locatorBounds : undefined;
  const contains = (x: number, y: number): boolean => inset !== undefined && x >= inset.left && x <= inset.right && y >= inset.top && y <= inset.bottom;
  return { view: result, pending: enabled && (snapshot.isFetching || current !== null && !finished), contains };
}
