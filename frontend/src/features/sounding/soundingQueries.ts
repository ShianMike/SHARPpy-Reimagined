// Sounding and model queries (DESIGN-frontend F3). An open sounding never
// changes. The interactive editor keeps its derived view separately.
import {
  useMutation,
  useQuery,
  type UseMutationResult,
  type UseQueryResult,
} from "@tanstack/react-query";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { useBackendClient } from "../../lib/backend/BackendProvider";
import { BASE_QUERY_OPTIONS, QUERY_KEYS, soundingKeys } from "../../lib/backend/queryOptions";
import { useAppStore } from "../../stores/appStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUiStore } from "../../stores/uiStore";
import { isNsslMpas } from "./soundingTime";
import type {
  ModelCatalog,
  ForecastModel,
  OpenSoundingRequest,
  RenderChoice,
  SoundingSummary,
  SoundingProgress,
} from "../../types/soundings";

const MODEL_LIST_STALE_MS = 10 * 60_000;
/** Images are large; an unused one leaves memory after five minutes. */
const IMAGE_GC_MS = 5 * 60_000;

// NWS SCN 26-47 ended NAM production beginning with the 12Z cycle.
const NAM_ARCHIVE_LAST_RUN = "2026-11-03T06:00:00Z";

export const NAM_ARCHIVE_NOTICE = "NOAA ended NAM production on 3 Nov 2026. The last archived run is 06Z that day. Coverage varies by date and forecast hour.";
export const isNamArchive = (modelKey: string): boolean => modelKey === "nam" || modelKey === "nam-3km-conus";

// The choices offered for new forecasts and soundings. Saved soundings can
// still resolve their underlying model through the complete backend catalog.
const MODEL_LABELS: Readonly<Record<string, string>> = {
  hrrr: "HRRR",
  rap: "RAP",
  nam: "NAM",
  "nam-3km-conus": "NAM 3km CONUS",
  rdps: "RDPS",
  hrdps: "HRDPS",
  "nssl-mpas-htpo": "NSSL MPAS-HTPO",
  "nssl-mpas-rn": "NSSL MPAS-RN",
  "rrfs-a": "RRFS",
  "refs-m1": "REFSm1",
  "refs-m2": "REFSm2",
  "refs-m3": "REFSm3",
  "refs-m4": "REFSm4",
  "refs-m5": "REFSm5",
  "refs": "REFS Mean",
  gfs: "GFS",
  gdps: "GDPS",
  aigfs: "AIGFS",
  "openmeteo-icon-global": "ICON",
  "openmeteo-ecmwf-ifs025": "ECMWF",
  "ecmwf-ifs-9km": "ECMWF 9km",
};

export const MODEL_REGIONS = ["CONUS", "Global", "Regional"] as const;
export const modelRegion = (model: Pick<ForecastModel, "key" | "domain">): (typeof MODEL_REGIONS)[number] =>
  isNamArchive(model.key) ? "CONUS" : model.key === "rap" ? "Regional"
    : model.domain === "CONUS" ? "CONUS" : model.domain === "Global" ? "Global" : "Regional";

const requestedModels = (catalog: ModelCatalog): ModelCatalog => ({
  ...catalog,
  models: catalog.models
    .filter((model) => Object.hasOwn(MODEL_LABELS, model.key)
      && (!isNsslMpas(model.key) || model.recentRuns.includes(model.suggestedRun)))
    .map((model) => {
      const label = MODEL_LABELS[model.key] ?? model.label;
      return isNamArchive(model.key)
        ? { ...model, label, suggestedRun: NAM_ARCHIVE_LAST_RUN, recentRuns: [NAM_ARCHIVE_LAST_RUN] }
        : { ...model, label };
    })
    .toSorted((left, right) => MODEL_REGIONS.indexOf(modelRegion(left)) - MODEL_REGIONS.indexOf(modelRegion(right))),
});

export function useModelCatalog({ includeAll = false, enabled = true }: {
  includeAll?: boolean;
  enabled?: boolean;
} = {}): UseQueryResult<ModelCatalog> {
  const client = useBackendClient();
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: QUERY_KEYS.models,
    queryFn: () => client.getModelCatalog(),
    staleTime: MODEL_LIST_STALE_MS,
    enabled,
    ...(includeAll ? {} : { select: requestedModels }),
  });
}

/**
 * Opens a sounding. On success it joins the open list, becomes the active
 * sounding, and the Sounding workspace comes forward.
 */
export function useOpenSounding(accept?: () => boolean): UseMutationResult<SoundingSummary, Error, OpenSoundingRequest> & { progress: SoundingProgress | undefined; cancelled: boolean; cancel: () => void } {
  const client = useBackendClient();
  const [progressId, setProgressId] = useState<string | null>(null);
  const [cancelled, setCancelled] = useState(false);
  const controller = useRef<AbortController | null>(null);
  useEffect(() => () => { controller.current?.abort(); controller.current = null; }, []);
  const mutation = useMutation({
    mutationFn: async (request: OpenSoundingRequest) => {
      controller.current?.abort();
      const id = request.kind === "model" ? crypto.randomUUID().replaceAll("-", "") : undefined;
      setProgressId(id ?? null);
      setCancelled(false);
      const job = new AbortController();
      controller.current = job;
      try {
        const summary = await client.openSounding(request, id, request.kind === "model" ? job.signal : undefined);
        if (request.kind === "model") job.signal.throwIfAborted();
        if (controller.current !== job || accept?.() === false) throw new DOMException("The sounding selection changed", "AbortError");
        useSoundingStore.getState().add(summary);
        useAppStore.getState().setActiveWorkspace("sounding");
        return summary;
      } finally {
        if (controller.current === job) { setProgressId(null); controller.current = null; }
      }
    },
  });
  const progress = useQuery({
    queryKey: ["soundings", "progress", progressId],
    queryFn: () => client.getSoundingProgress(progressId ?? ""),
    enabled: mutation.isPending && progressId !== null,
    refetchInterval: 1000,
    refetchIntervalInBackground: true,
    retry: false,
    gcTime: 0,
  });
  return { ...mutation, cancelled, progress: mutation.isPending ? progress.data : undefined,
    reset: () => { mutation.reset(); setCancelled(false); },
    cancel: () => {
      if (controller.current === null) return;
      controller.current.abort(); controller.current = null;
      mutation.reset(); setProgressId(null); setCancelled(true);
    } };
}

export function useSoundingImage(soundingId: string | null, choice: RenderChoice): UseQueryResult<Blob> {
  const client = useBackendClient();
  const colorStyle = useUiStore((store) => store.soundingColorStyle);
  return useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: [...soundingKeys.image(soundingId ?? "", choice), colorStyle],
    queryFn: () => client.renderSounding(soundingId ?? "", choice, "hd", colorStyle),
    enabled: soundingId !== null,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: IMAGE_GC_MS,
    // While another ascent of the same sounding is drawn, keep showing the last
    // image of that sounding (never another sounding's image).
    placeholderData: (previous, previousQuery) =>
      previousQuery?.queryKey[1] === soundingId ? previous : undefined,
  });
}

interface ObjectUrl {
  url: string;
  users: number;
  timer: ReturnType<typeof setTimeout> | null;
  gen: number;
}

/** One object URL per image blob, shared by every view that shows it. */
const objectUrls = new WeakMap<Blob, ObjectUrl>();
let revocationVersion = 0;
const revocationListeners = new Set<() => void>();

function subscribeRevocations(listener: () => void): () => void {
  revocationListeners.add(listener);
  return () => { revocationListeners.delete(listener); };
}

function scheduleObjectUrlRelease(blob: Blob, entry: ObjectUrl): void {
  if (entry.timer !== null) clearTimeout(entry.timer);
  const expectedGen = entry.gen;
  entry.timer = setTimeout(() => {
    entry.timer = null;
    if (entry.users === 0 && entry.gen === expectedGen && objectUrls.get(blob) === entry) {
      objectUrls.delete(blob);
      URL.revokeObjectURL(entry.url);
      revocationVersion += 1;
      for (const listener of revocationListeners) listener();
    }
  }, 0);
}

function objectUrlFor(blob: Blob): ObjectUrl {
  let entry = objectUrls.get(blob);
  if (entry === undefined) {
    entry = { url: URL.createObjectURL(blob), users: 0, timer: null, gen: 0 };
    objectUrls.set(blob, entry);
  }
  if (entry.users === 0) scheduleObjectUrlRelease(blob, entry);
  return entry;
}

/**
 * An object URL for `blob`. The URL is revoked once no mounted view uses it;
 * the release waits a task, so an unmount followed at once by a mount (React
 * StrictMode, a re-keyed view) keeps the same URL.
 */
export function useObjectUrl(blob: Blob | undefined): string | null {
  const version = useSyncExternalStore(subscribeRevocations, () => revocationVersion);
  const url = blob === undefined ? null : objectUrlFor(blob).url;
  useEffect(() => {
    if (blob === undefined) {
      return;
    }
    const entry = retainObjectUrl(blob);
    return () => {
      releaseObjectUrl(blob, entry);
    };
  }, [blob, version]);
  return url;
}

/** Object URLs for a list of blobs, revoked together once no mounted view uses them. */
export function useObjectUrls(blobs: readonly Blob[]): string[] {
  const version = useSyncExternalStore(subscribeRevocations, () => revocationVersion);
  const urls = blobs.map((blob) => objectUrlFor(blob).url);
  useEffect(() => {
    const entries = blobs.map((blob) => retainObjectUrl(blob));
    return () => {
      entries.forEach((entry, index) => {
        const blob = blobs[index];
        if (blob !== undefined) releaseObjectUrl(blob, entry);
      });
    };
  }, [blobs, version]);
  return urls;
}

function retainObjectUrl(blob: Blob): ObjectUrl {
  const entry = objectUrlFor(blob);
  entry.gen += 1;
  if (entry.timer !== null) {
    clearTimeout(entry.timer);
    entry.timer = null;
  }
  entry.users += 1;
  return entry;
}

function releaseObjectUrl(blob: Blob, entry: ObjectUrl): void {
  entry.users -= 1;
  if (entry.users === 0 && objectUrls.get(blob) === entry) {
    scheduleObjectUrlRelease(blob, entry);
  }
}
