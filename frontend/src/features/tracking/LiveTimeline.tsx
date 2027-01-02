import { useQueryClient, type Query } from "@tanstack/react-query";
import { ClockIcon, RadioIcon } from "@phosphor-icons/react";
import { useCallback, useEffect, useSyncExternalStore, type CSSProperties, type ReactNode } from "react";
import { subscribeQueryActivity, useHasFetchingQuery } from "../../lib/backend/useHasFetchingQuery";
import { createPortal } from "react-dom";
import { cx } from "../../lib/cx";
import { LIVE_HISTORY_MINUTES, LIVE_MINUTE, LIVE_STEP_MINUTES, liveHistoryTimes, liveTimestamp, useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { isLiveQuery, trimLiveCache } from "./liveRequests";
import { useLiveHistory } from "./useLiveHistory";
import { RadarScanPicker } from "./RadarScanPicker";
import styles from "../timeline/TimelineRegion.module.css";
import hints from "../../ui/HoverHint.module.css";
import { PlaybackOptions, PlaybackTimeline, PlaybackTransport } from "../timeline/PlaybackTransport";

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
  const time = selectedTime ?? now;
  const minutes = Math.round((now - time) / LIVE_MINUTE);
  const following = selectedTime === null;
  const timestamp = `${liveTimestamp(time).slice(5, 16).replace("T", " ")}Z`;
  const relative = following ? "Live" : minutes === 0 ? "Current minute" : `${String(minutes)} minute${minutes === 1 ? "" : "s"} ago`;
  const times = liveHistoryTimes(now);
  const firstMinute = ((times[0] ?? now) - now) / LIVE_MINUTE + LIVE_HISTORY_MINUTES;
  const previous = times.findLast((step) => step < time), next = times.find((step) => step > time);
  const queryClient = useQueryClient();
  const fetching = useHasFetchingQuery(isLiveFetchingPredicate, isLiveStatusQuery);
  const failed = useSyncExternalStore(
    useCallback((notify: () => void) => subscribeQueryActivity(queryClient.getQueryCache(), notify, isLiveStatusQuery), [queryClient]),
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
  const status = failed > 0 ? `${String(failed)} layer${failed === 1 ? "" : "s"} unavailable · see Layers`
    : fetching || history.waiting ? "Fetching live data…"
    : "Past 60 minutes · session cache cleared on exit";
  const choose = (chosenTime: number | null): void => {
    const store = useLiveTrackingStore.getState();
    store.setPlaying(false);
    store.selectTime(chosenTime);
  };
  const toggle = (): void => { useLiveTrackingStore.getState().setPlaying(!playing); };
  return <PlaybackTimeline live className={className}>
    {scanTarget == null ? null : createPortal(<RadarScanPicker onSelect={(frame) => { choose(frame >= now ? null : frame); }} />, scanTarget)}
    <PlaybackTransport playing={playing} onToggle={toggle} onPrevious={previous === undefined ? undefined : () => { choose(previous); }}
      onNext={next === undefined ? undefined : () => { choose(next >= now ? null : next); }} />
    <div className={styles.timeStrip}>
      <span className={styles.startHour}>−{LIVE_HISTORY_MINUTES}m</span>
      <output className={cx(styles.valid, hints.target)} tabIndex={0} aria-label="Live viewing time" aria-description={status} aria-busy={fetching || history.waiting}>
        <span className={styles.frameState}>
          <span><ClockIcon className="icon-sm" aria-hidden="true" />Viewing</span>
          <span>Loading</span>
        </span>
        {following ? null : <span className={styles.offset}>{minutes === 0 ? "0m" : `−${String(minutes)}m`}</span>}
        <strong>{timestamp}</strong>
        <span className={hints.hint} data-side="top" aria-hidden="true">{status}</span>
      </output>
      <span className={styles.endHour}>Now</span>
      <div className={styles.scrubber} style={{
        "--frame-step": `${String(LIVE_STEP_MINUTES / LIVE_HISTORY_MINUTES * 100)}%`,
        "--frame-offset": `${String(firstMinute / LIVE_HISTORY_MINUTES * 100)}%`,
      } as CSSProperties}>
        <input id="live-history-time" type="range" aria-label="Live history" min={-LIVE_HISTORY_MINUTES} max={0} step={1} value={-minutes}
          aria-valuetext={`${relative} · ${timestamp}`}
          style={{ "--played": `${String(Math.max(0, LIVE_HISTORY_MINUTES - minutes) / LIVE_HISTORY_MINUTES * 100)}%` } as CSSProperties}
          onChange={(event) => { const offset = Number(event.currentTarget.value); choose(offset === 0 ? null : now + offset * LIVE_MINUTE); }} />
      </div>
    </div>
    <PlaybackOptions loopLabel="Loop live animation">
      <button type="button" className={cx(styles.live, hints.target)} aria-label="Live" aria-pressed={following}
        onClick={() => { useLiveTrackingStore.getState().tick(); choose(null); }}>
        <RadioIcon className="icon" aria-hidden="true" />{following ? "LIVE" : "Go live"}
        <span className={hints.hint} data-side="top" aria-hidden="true">{following ? "Following live data" : "Return to live data"}</span>
      </button>
    </PlaybackOptions>
    <span className={styles.announcement} role="status" aria-label="Live data status">{status}</span>
  </PlaybackTimeline>;
}
