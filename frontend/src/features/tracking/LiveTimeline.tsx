import { useQueryClient, type Query } from "@tanstack/react-query";
import { RadioIcon, RepeatIcon } from "@phosphor-icons/react";
import { useCallback, useEffect, useSyncExternalStore, type CSSProperties, type ReactNode } from "react";
import { queryEventKey, useHasFetchingQuery } from "../../lib/backend/useHasFetchingQuery";
import { createPortal } from "react-dom";
import { cx } from "../../lib/cx";
import { LIVE_HISTORY_MINUTES, LIVE_MINUTE, liveHistoryTimes, liveTimestamp, useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { PLAYBACK_SPEEDS, useUiStore } from "../../stores/uiStore";
import { Action, IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { formatUtc } from "../sounding/soundingTime";
import { isLiveQuery, trimLiveCache } from "./liveRequests";
import { useLiveHistory } from "./useLiveHistory";
import { RadarScanPicker } from "./RadarScanPicker";
import styles from "../timeline/TimelineRegion.module.css";
import hints from "../../ui/HoverHint.module.css";
import { MapInteractionControls } from "../timeline/MapInteractionControls";
import { PlaybackTransport } from "../timeline/PlaybackTransport";

const isLiveStatusQuery = (key: readonly unknown[]): boolean =>
  isLiveQuery(key) || (key[0] === "radar" && key[1] !== "sites") || key[0] === "radar-site";
const isLiveFetchingPredicate = (query: Query): boolean => isLiveStatusQuery(query.queryKey) && query.isActive();
const isLiveErrorPredicate = (query: Query): boolean =>
  isLiveStatusQuery(query.queryKey)
  && (query.isActive() || query.observers.some((observer) => observer.options.meta?.reportUnavailable === true))
  && query.state.status === "error";

export function LiveTimeline({ className, scanTarget }: { className?: string | undefined; scanTarget?: HTMLDivElement | null }): ReactNode {
  const now = useLiveTrackingStore((state) => state.now);
  const selectedTime = useLiveTrackingStore((state) => state.selectedTime);
  const playing = useLiveTrackingStore((state) => state.playing);
  const speed = useUiStore((state) => state.speed);
  const loop = useUiStore((state) => state.loop);
  const time = selectedTime ?? now;
  const minutes = Math.round((now - time) / LIVE_MINUTE);
  const times = liveHistoryTimes(now);
  const previous = times.findLast((step) => step < time), next = times.find((step) => step > time);
  const queryClient = useQueryClient();
  const fetching = useHasFetchingQuery(isLiveFetchingPredicate, isLiveStatusQuery);
  const failed = useSyncExternalStore(
    useCallback((notify: () => void) => queryClient.getQueryCache().subscribe((event) => {
      if (event.type !== "observerResultsUpdated" && isLiveStatusQuery(queryEventKey(event))) notify();
    }), [queryClient]),
    useCallback(() => queryClient.getQueryCache().findAll({ predicate: isLiveErrorPredicate }).length, [queryClient]),
  );
  const history = useLiveHistory();
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = (): void => {
      useLiveTrackingStore.getState().tick();
      timer = setTimeout(tick, LIVE_MINUTE - Date.now() % LIVE_MINUTE);
    };
    tick();
    return () => { clearTimeout(timer); };
  }, []);
  useEffect(() => { if (!playing && !fetching) trimLiveCache(queryClient); }, [playing, fetching, queryClient]);
  const status = failed > 0 ? `${String(failed)} layers unavailable · see Layers`
    : fetching || history.waiting ? "Fetching live data…"
    : "Past 60 minutes · session cache cleared on exit";
  const choose = (chosenTime: number | null): void => {
    const store = useLiveTrackingStore.getState();
    store.setPlaying(false);
    store.selectTime(chosenTime);
  };
  const toggle = (): void => { useLiveTrackingStore.getState().setPlaying(!playing); };
  return <Surface as="section" className={cx(styles.timeline, className)} aria-label="Live Tracking timeline" data-testid="live-timeline" data-motion="fade">
    {scanTarget == null ? null : createPortal(<RadarScanPicker onSelect={(frame) => { choose(frame >= now ? null : frame); }} />, scanTarget)}
    <MapInteractionControls />
    <PlaybackTransport playing={playing} onToggle={toggle} onPrevious={previous === undefined ? undefined : () => { choose(previous); }}
      onNext={next === undefined ? undefined : () => { choose(next >= now ? null : next); }} />
    <strong className={styles.selection}><span className={styles.model}>Live Tracking</span><span className={styles.hour}>{selectedTime === null ? "LIVE" : minutes === 0 ? "0m" : `−${String(minutes)}m`}</span></strong>
    <div className={styles.scrubber}>
      <input id="live-history-time" type="range" aria-label="Live history" min={-LIVE_HISTORY_MINUTES} max={0} step={1} value={-minutes}
        aria-valuetext={`${minutes === 0 ? "Live" : `${String(minutes)} minutes ago`} · ${formatUtc(liveTimestamp(time)).slice(5)} UTC`}
        style={{ "--played": `${String((LIVE_HISTORY_MINUTES - minutes) / LIVE_HISTORY_MINUTES * 100)}%` } as CSSProperties}
        onChange={(event) => { const offset = Number(event.currentTarget.value); choose(offset === 0 ? null : now + offset * LIVE_MINUTE); }} />
      <span className={styles.endHour}>Now</span>
    </div>
    <output className={cx(styles.valid, hints.target)} tabIndex={0} aria-label="Live viewing time" aria-description={status} aria-busy={fetching || history.waiting}>
      <span>{fetching || history.waiting ? "Loading" : "Viewing"}</span><strong>{formatUtc(liveTimestamp(time)).slice(5)} UTC</strong>
      <span className={hints.hint} data-side="top" aria-hidden="true">{status}</span>
    </output>
    <div className={cx(styles.options, styles.liveOptions)}>
      <button type="button" className={cx(styles.speed, hints.target)} aria-label={`Playback speed ${String(speed)} times`} onClick={() => {
        const current = PLAYBACK_SPEEDS.findIndex((item) => item === speed);
        useUiStore.getState().setSpeed(PLAYBACK_SPEEDS[(current + 1) % PLAYBACK_SPEEDS.length] ?? 1);
      }}>{speed}×<span className={hints.hint} data-side="top" aria-hidden="true">Change playback speed · {speed}×</span></button>
      <IconAction icon={RepeatIcon} size="sm" label="Loop live animation" hintSide="top" aria-pressed={loop} onClick={() => { useUiStore.getState().setLoop(!loop); }} />
      <Action className={cx(styles.option, hints.target)} aria-label="Live" aria-pressed={selectedTime === null} onClick={() => { useLiveTrackingStore.getState().tick(); choose(null); }}>
        <RadioIcon className="icon" aria-hidden="true" />Live<span className={hints.hint} data-side="top" aria-hidden="true">{selectedTime === null ? "Following current live data" : "Return to current live data"}</span>
      </Action>
    </div>
    <span className={styles.announcement} role="status" aria-label="Live data status">{status}</span>
  </Surface>;
}
