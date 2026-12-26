import type { Query } from "@tanstack/react-query";
import { ClockIcon, IntersectIcon, FilmStripIcon, RepeatIcon, LightningIcon } from "@phosphor-icons/react";
import { lazy, Suspense, useCallback, useState, type CSSProperties, type ReactNode } from "react";
import { useHasFetchingQuery } from "../../lib/backend/useHasFetchingQuery";
import { IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { cx } from "../../lib/cx";
import { hourAfter } from "../../map/usePlayback";
import { useForecastStore } from "../../stores/forecastStore";
import { PLAYBACK_SPEEDS, useUiStore } from "../../stores/uiStore";
import { useForecast, type ForecastContext } from "../forecast/useForecast";
import { useComparisonFrameLoading, useRunComparisonMode } from "../forecast/runComparison";
import type { FieldProduct } from "../../types/map";
import { compactUtc, forecastLabel } from "../sounding/soundingTime";
import { FORECAST_RANGE_ID } from "../toolbar/ForecastControls";
import styles from "./TimelineRegion.module.css";
import hints from "../../ui/HoverHint.module.css";
import { MapInteractionControls } from "./MapInteractionControls";
import { PlaybackTransport } from "./PlaybackTransport";
import { usePanelField } from "../../map/panelField";
import { useMapStore } from "../../stores/mapStore";

const ForecastExportDialog = lazy(async () => ({ default: (await import("../forecastExport/ForecastExportDialog")).ForecastExportDialog }));

export { FORECAST_RANGE_ID } from "../toolbar/ForecastControls";
export interface TimelineRegionProps { className?: string | undefined; }
const isForecastFieldKey = (key: readonly unknown[]): boolean =>
  key[0] === "fields" || key[0] === "contours";

export function TimelineRegion({ className }: TimelineRegionProps): ReactNode {
  const forecast = useForecast();
  const playing = useForecastStore((state) => state.playing);
  const speed = useUiStore((state) => state.speed);
  const loop = useUiStore((state) => state.loop);
  const smooth = useUiStore((state) => state.smoothPlayback);
  const panel = useMapStore((state) => state.activePanel);
  const field = usePanelField(panel);
  const [exportSelection, setExportSelection] = useState<{ anchor: HTMLButtonElement; context: ForecastContext; product: FieldProduct; panel: number } | null>(null);
  const context = forecast.status === "ready" ? forecast.context : null;
  const comparing = useRunComparisonMode() !== null;
  if (exportSelection !== null && (comparing || context === null || !context.fieldsAvailable
    || exportSelection.context.model.key !== context.model.key || exportSelection.context.run !== context.run)) setExportSelection(null);
  const comparisonLoading = useComparisonFrameLoading(context);
  const run = context?.run;
  const hour = context?.hour;
  const modelKey = context?.model.key;
  const forecastPredicate = useCallback((query: Query) => {
    const key = query.queryKey;
    return (key[0] === "fields" || key[0] === "contours") && key[2] === run && key[3] === hour && key[4] === modelKey;
  }, [run, hour, modelKey]);
  const forecastLoading = useHasFetchingQuery(comparing ? null : forecastPredicate, isForecastFieldKey);
  const loading = comparing ? comparisonLoading : forecastLoading;
  const hours = context?.hours ?? [];
  const index = Math.max(0, hours.indexOf(context?.hour ?? 0));
  const last = Math.max(0, hours.length - 1);
  const selectionHint = context === null ? "Waiting for forecast" : comparing ? `${context.model.label} · Shared valid time`
    : `${context.model.label} · ${compactUtc(context.run)} run · ${String(hours.length)} frames`;
  const validTime = context === null ? "—" : `${compactUtc(context.validTime, { includeWeekday: true })} UTC`;
  const validHint = loading ? "Loading frame…" : "Valid time in UTC";
  const choose = (hour: number): void => { useForecastStore.getState().setPlaying(false); useForecastStore.getState().setHour(hour); };
  const step = (direction: 1 | -1): void => {
    if (context === null) return;
    const next = hourAfter(hours, context.hour, direction, false);
    if (next !== null) choose(next);
  };
  return <Surface as="section" data-motion="fade" aria-label="Forecast timeline" className={cx(styles.timeline, className)} data-testid="timeline">
    <MapInteractionControls />
    <PlaybackTransport playing={playing} playDisabled={hours.length < 2} onToggle={() => { useForecastStore.getState().setPlaying(!playing); }}
      onPrevious={context === null || index === 0 ? undefined : () => { step(-1); }}
      onNext={context === null || index === last ? undefined : () => { step(1); }} />
    <strong className={cx(styles.selection, hints.target)} tabIndex={0} aria-description={selectionHint}>
      <span className={styles.hour}>{context === null ? "—" : forecastLabel(context.hour)}</span>
      <span className={hints.hint} data-side="top" aria-hidden="true">{selectionHint}</span>
    </strong>
    <div className={cx(styles.scrubber, hints.target)}>
      <input id={FORECAST_RANGE_ID} type="range" aria-label={comparing ? "Shared valid time" : "Forecast hour"} min={0} max={last} step={1} value={index} disabled={hours.length < 2}
        aria-valuetext={context === null ? "Forecast unavailable" : comparing ? validTime : `${forecastLabel(context.hour)} · valid ${validTime}`}
        style={{ "--played": `${String(last === 0 ? 0 : index / last * 100)}%` } as CSSProperties}
        onChange={(event) => { const hour = hours[Number(event.currentTarget.value)]; if (hour !== undefined) choose(hour); }} />
      {context !== null ? <span className={styles.endHour}>{forecastLabel(hours[last] ?? 0)}</span> : <span className={styles.waiting}>{forecast.status === "error" ? "Forecast unavailable" : forecast.status === "empty" ? "No forecast models" : "Loading forecast…"}</span>}
      <span className={hints.hint} data-side="top" aria-hidden="true">{context === null ? "Forecast unavailable" : `${forecastLabel(context.hour)} · Valid ${validTime}`}</span>
    </div>
    <output className={cx(styles.valid, styles.forecastValid, hints.target)} tabIndex={0} aria-label="Valid time" aria-description={validHint} aria-busy={loading}>
      <span className={styles.frameState}>
        <span><ClockIcon className="icon-sm" aria-hidden="true" />Valid</span>
        <span>Loading</span>
      </span>
      <strong>{validTime}</strong>
      <span className={hints.hint} data-side="top" aria-hidden="true">{validHint}</span>
    </output>
    <div className={styles.options}>
      <button type="button" className={cx(styles.speed, hints.target)} aria-label={`Playback speed ${String(speed)} times`} onClick={() => {
        const current = PLAYBACK_SPEEDS.findIndex((item) => item === speed);
        useUiStore.getState().setSpeed(PLAYBACK_SPEEDS[(current + 1) % PLAYBACK_SPEEDS.length] ?? 1);
      }}>{speed}×<span className={hints.hint} data-side="top" aria-hidden="true">Change playback speed · {speed}×</span></button>
      <IconAction icon={RepeatIcon} size="sm" label="Loop Forecast Animation" hintSide="top" aria-pressed={loop} onClick={() => { useUiStore.getState().setLoop(!loop); }} />
      <IconAction className={cx(styles.option, styles.mode)} size="sm" icon={LightningIcon} alternateIcon={{ icon: IntersectIcon, active: smooth }}
        label="Smooth Playback" hintSide="top" hintText={smooth ? "Smooth · Blend Between Frames" : "Fast · Switch Frames Instantly"}
        aria-pressed={smooth} onClick={() => { useUiStore.getState().setSmoothPlayback(!smooth); }} />
      <IconAction className={styles.mode} size="sm" icon={FilmStripIcon} label="Export forecast" hintSide="top"
        aria-haspopup="dialog" aria-expanded={exportSelection !== null}
        hintText={comparing ? "Exit Compare runs to export a forecast" : "Export forecast"}
        disabled={comparing || context === null || !context.fieldsAvailable || field.product === null || field.blocked !== null}
        onClick={(event) => {
          const product = field.product;
          if (context === null || product === null) return;
          const anchor = event.currentTarget;
          setExportSelection((current) => current !== null ? null : { anchor, context, product, panel });
        }} />
    </div>
    {exportSelection === null || comparing ? null : <Suspense fallback={null}><ForecastExportDialog {...exportSelection} onClose={() => { setExportSelection(null); }} /></Suspense>}
  </Surface>;
}
