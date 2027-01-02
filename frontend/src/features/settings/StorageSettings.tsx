import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowsClockwiseIcon } from "@phosphor-icons/react";
import { useState, type CSSProperties, type ReactNode } from "react";
import { useBackendClient } from "../../lib/backend/BackendProvider";
import { QUERY_KEYS } from "../../lib/backend/queryOptions";
import type { CacheTarget } from "../../types/storage";
import { Action, IconAction } from "../../ui/Controls";
import styles from "./SettingsView.module.css";
import { Notice } from "../../components/Notice";
import { SoundingErrorNotice } from "../sounding/SoundingErrorNotice";

const LABELS = {
  models: { title: "Forecast Downloads", description: "Model data used to open forecast soundings." },
  maps: { title: "Map Images", description: "Forecast frames, wind barbs and contours." },
  outlooks: { title: "SPC & WPC Outlooks", description: "Downloaded severe weather and excessive rainfall outlooks." },
  radar: { title: "Radar Data", description: "Level II volumes, single-site radar and mosaic frames." },
  satellite: { title: "Satellite Imagery", description: "Downloaded GOES imagery for Live Tracking." },
  observations: { title: "Surface Observations", description: "Downloaded station readings and weather plots." },
  alerts: { title: "Warnings & Watches", description: "NWS alerts and cached warning and watch polygons." },
};
const CLEAR_KEY = ["storage", "clear"];

function formatStorageBytes(bytes: number): string {
  const unit = bytes < 1024 ? 0 : Math.min(4, Math.floor(Math.log2(bytes) / 10));
  return `${(bytes / 1024 ** unit).toLocaleString(undefined, { maximumFractionDigits: unit === 0 ? 0 : 1 })} ${["B", "KiB", "MiB", "GiB", "TiB"][unit] ?? "B"}`;
}

function matchesClearedCache(target: CacheTarget, key: readonly unknown[]): boolean {
  const root = key[0];
  if ((target === "maps" || target === "all") && (root === "fields" || root === "contours")) return true;
  if ((target === "outlooks" || target === "all") && (root === "outlooks" || root === "spc-latest" || root === "wpc-outlook" || root === "wpc-latest")) return true;
  if ((target === "radar" || target === "all") && ((root === "radar" && key[1] !== "sites") || root === "radar-site" || root === "radar-tilts")) return true;
  if ((target === "satellite" || target === "all") && root === "satellite") return true;
  if ((target === "observations" || target === "all") && (root === "surface" || (root === "reports" && key[1] !== "options") || (root === "stations" && key[1] === "availability"))) return true;
  if ((target === "alerts" || target === "all") && root === "weather-alerts") return true;
  if ((target === "models" || target === "all") && root === "models" && key[1] === "status") return true;
  return false;
}

export function StorageSettings(): ReactNode {
  const client = useBackendClient();
  const queryClient = useQueryClient();
  const [confirm, setConfirm] = useState(false);
  const usage = useQuery({ queryKey: QUERY_KEYS.storage, queryFn: () => client.getStorageUsage(), retry: false });
  const clearing = useIsMutating({ mutationKey: CLEAR_KEY }) > 0;
  const mutation = useMutation({ mutationKey: CLEAR_KEY, mutationFn: (cache: CacheTarget) => client.clearCache(cache),
    onSuccess: (result, target) => {
      queryClient.setQueryData(QUERY_KEYS.storage, result.usage);
      queryClient.removeQueries({ predicate: (query) => matchesClearedCache(target, query.queryKey) });
      if (target === "maps" || target === "all") {
        void queryClient.invalidateQueries({ queryKey: ["forecast-cache"] });
      }
      setConfirm(false);
    } });
  const busy = clearing || usage.isFetching;
  const total = usage.data?.caches.reduce((sum, row) => sum + row.bytes, 0) ?? 0;
  const clearable = usage.data?.caches.reduce((sum, row) => sum + row.clearableBytes, 0) ?? 0;
  const error = mutation.error ?? usage.error;
  return <div className={styles.storage} aria-busy={busy}>
    <section className={styles.section} aria-label="Cache usage">
      <div className={styles.storageHeading}><h3>Cached Weather Data</h3><IconAction icon={ArrowsClockwiseIcon} size="sm" label="Refresh storage usage" loading={usage.isFetching} disabled={busy} onClick={() => { mutation.reset(); void usage.refetch(); }} /></div>
      <div className={styles.storageSummary}><div>
        <p className={styles.storageTotal}>{usage.data === undefined ? "—" : formatStorageBytes(total)}</p>
        <p className={styles.hint} data-feedback={clearing || usage.isPending ? "loading" : undefined}>{clearing ? "Clearing cached weather data…" : usage.isPending ? "Calculating cache usage…" : total === 0 && usage.data !== undefined ? "No cached weather data on this device." : usage.data === undefined ? "Cache usage is unavailable." : `${formatStorageBytes(clearable)} can be cleared`}</p>
      </div><Action disabled={busy || clearable === 0 || confirm} onClick={() => { mutation.reset(); setConfirm(true); }}>Clear all caches…</Action></div>
      {usage.data === undefined ? null : <div className={styles.storageBar} aria-hidden="true">{usage.data.caches.map((row) => <span key={row.key} data-cache={row.key} style={{ "--cache-bytes": row.bytes } as CSSProperties} />)}</div>}
      {confirm ? <div className={styles.cacheConfirm}><p>Clear all available caches?</p><div className={styles.updateActions}><Action disabled={clearing} onClick={() => { setConfirm(false); }}>Cancel</Action><Action tone="accent" disabled={busy || clearable === 0} onClick={() => { mutation.mutate("all"); }}>{clearing ? "Clearing…" : "Clear now"}</Action></div></div> : null}
    </section>
    {error === null ? mutation.data === undefined ? null : mutation.data.failedFiles > 0
      ? <Notice tone="warning" title="Some cached files remain" message={`${formatStorageBytes(mutation.data.freedBytes)} cleared. Close anything using the remaining files, then refresh usage.`}
        actions={<Action disabled={busy} onClick={() => { mutation.reset(); void usage.refetch(); }}>Refresh usage</Action>} />
      : <p className={styles.storageFeedback} role="status">{formatStorageBytes(mutation.data.freedBytes)} cleared.</p>
      : <SoundingErrorNotice error={error} operation={mutation.error === null ? "get_storage_usage" : "clear_cache"} busy={busy}
        onRetry={() => { if (mutation.error !== null) mutation.mutate(mutation.variables); else void usage.refetch(); }} testId="storage-error" />}
    {usage.data === undefined ? null : <section className={styles.section} aria-label="Cache categories">{usage.data.caches.map((row) => <div className={styles.cacheRow} key={row.key}>
      <div className={styles.cacheLabel}><h3><span data-cache={row.key} aria-hidden="true" />{LABELS[row.key].title}</h3><p className={styles.hint}>{LABELS[row.key].description}</p>
        {row.key === "maps" ? <p className={styles.cacheKept}>Up to 2 GiB · 48 hours after last use</p> : null}
        {row.bytes > row.clearableBytes ? <p className={styles.cacheKept}>{formatStorageBytes(row.bytes - row.clearableBytes)} kept while in use or pinned</p> : null}</div>
      <div className={styles.cacheActions}><span className="tabular">{formatStorageBytes(row.bytes)}</span><Action aria-label={`Clear ${LABELS[row.key].title.toLowerCase()}`} disabled={busy || row.clearableBytes === 0} onClick={() => { mutation.mutate(row.key); }}>{clearing && mutation.variables === row.key ? "Clearing…" : "Clear"}</Action></div>
    </div>)}</section>}
    <p className={styles.hint}>Live radar, satellite, observations and alerts are cleared when you close the app. Your files, open soundings and settings are kept. Cleared weather data downloads again when needed.</p>
  </div>;
}
