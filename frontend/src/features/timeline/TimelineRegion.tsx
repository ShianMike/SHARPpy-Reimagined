import type { Query } from "@tanstack/react-query";
import { ClockIcon, FilmStripIcon } from "@phosphor-icons/react";
import { lazy, Suspense, useCallback, useState, type CSSProperties, type ReactNode } from "react";
import { useHasFetchingQuery } from "../../lib/backend/useHasFetchingQuery";
import { IconAction } from "../../ui/Controls";
import { cx } from "../../lib/cx";
import { hourAfter } from "../../map/usePlayback";
import { useForecastStore } from "../../stores/forecastStore";
import { useUiStore } from "../../stores/uiStore";
import { useForecast, type ForecastContext } from "../forecast/useForecast";
import { useComparisonFrameLoading, useRunComparisonMode } from "../forecast/runComparison";
import type { FieldProduct } from "../../types/map";
import { compactUtc, forecastLabel } from "../sounding/soundingTime";
import { FORECAST_RANGE_ID } from "../toolbar/ForecastControls";
import styles from "./TimelineRegion.module.css";
import hints from "../../ui/HoverHint.module.css";
import { PlaybackOptions, PlaybackTimeline, PlaybackTransport } from "./PlaybackTransport";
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
  const selectionHint = context === null ? undefined : comparing ? `${context.model.label} · Shared valid time`
    : `${context.model.label} · ${compactUtc(context.run)} run · ${String(hours.length)} frames`;
  const stamp = context === null ? "—" : compactUtc(context.validTime, { includeWeekday: true });
  const validTime = `${stamp} UTC`;
  const weekdayEnd = stamp.indexOf(" ") + 1;
  const validHint = loading ? "Loading frame…" : "Valid time in UTC";
  const choose = (hour: number): void => { useForecastStore.getState().setPlaying(false); useForecastStore.getState().setHour(hour); };
  const step = (direction: 1 | -1): void => {
    if (context === null) return;
    const next = hourAfter(hours, context.hour, direction, false);
    if (next !== null) choose(next);
  };
  return <PlaybackTimeline className={className}>
    <PlaybackTransport playing={playing} playDisabled={hours.length < 2} onToggle={() => { useForecastStore.getState().setPlaying(!playing); }}
      onPrevious={context === null || index === 0 ? undefined : () => { step(-1); }}
      onNext={context === null || index === last ? undefined : () => { step(1); }} />
    <div className={styles.timeStrip}>
      {context === null ? <span role="status" className={styles.waiting} data-feedback={forecast.status === "error" ? "warning" : "loading"}>
        {forecast.status === "error" ? "Forecast unavailable" : forecast.status === "empty" ? "No forecast models" : "Loading forecast…"}
      </span> : <>
        <strong className={cx(styles.selection, hints.target)} tabIndex={0} aria-description={selectionHint}>
          <span className={styles.hour}>{forecastLabel(context.hour)}</span>
          <span className={hints.hint} data-side="top" aria-hidden="true">{selectionHint}</span>
        </strong>
        <output className={cx(styles.valid, hints.target)} tabIndex={0} aria-label="Valid time" aria-description={validHint} aria-busy={loading}>
          <span className={styles.frameState}>
            <span><ClockIcon className="icon-sm" aria-hidden="true" />Valid</span>
            <span>Loading</span>
          </span>
          <strong><span className={styles.weekday}>{stamp.slice(0, weekdayEnd)}</span>{stamp.slice(weekdayEnd)}<span className={styles.zone}> UTC</span></strong>
          <span className={hints.hint} data-side="top" aria-hidden="true">{validHint}</span>
        </output>
        <span className={styles.endHour}>{forecastLabel(hours[last] ?? 0)}</span>
      </>}
      <div className={styles.scrubber}
        style={{ "--frame-step": `${String(last === 0 ? 100 : Math.ceil(last / 24) / last * 100)}%` } as CSSProperties}>
        <input id={FORECAST_RANGE_ID} type="range" aria-label={comparing ? "Shared valid time" : "Forecast hour"} min={0} max={last} step={1} value={index} disabled={hours.length < 2}
          aria-valuetext={context === null ? "Forecast unavailable" : comparing ? validTime : `${forecastLabel(context.hour)} · valid ${validTime}`}
          style={{ "--played": `${String(last === 0 ? 0 : index / last * 100)}%` } as CSSProperties}
          onChange={(event) => { const hour = hours[Number(event.currentTarget.value)]; if (hour !== undefined) choose(hour); }} />
      </div>
    </div>
    <PlaybackOptions loopLabel="Loop Forecast Animation" smooth={smooth}>
      <IconAction size="sm" icon={FilmStripIcon} label="Export Forecast" hintSide="top"
        aria-haspopup="dialog" aria-expanded={exportSelection !== null}
        hintText={comparing ? "Exit Compare runs to export a forecast" : "Export Forecast"}
        disabled={comparing || context === null || !context.fieldsAvailable || field.product === null || field.blocked !== null}
        onClick={(event) => {
          const product = field.product;
          if (context === null || product === null) return;
          const anchor = event.currentTarget;
          setExportSelection((current) => current !== null ? null : { anchor, context, product, panel });
        }} />
    </PlaybackOptions>
    {exportSelection === null || comparing ? null : <Suspense fallback={null}><ForecastExportDialog {...exportSelection} onClose={() => { setExportSelection(null); }} /></Suspense>}
  </PlaybackTimeline>;
}
