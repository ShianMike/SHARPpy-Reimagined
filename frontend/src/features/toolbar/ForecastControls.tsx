import { CalendarDotsIcon, CaretDownIcon, ClockIcon, CloudSunIcon, StackIcon, SlidersHorizontalIcon } from "@phosphor-icons/react";
import { useState, type ReactNode } from "react";
import { Surface } from "../../ui/Surface";
import { Action } from "../../ui/Controls";
import { SoundingErrorNotice } from "../sounding/SoundingErrorNotice";
import { SourceSelect } from "../sounding/SourceFields";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { failureOf } from "../../lib/backend/errors";
import { useForecastStore } from "../../stores/forecastStore";
import { useMapStore } from "../../stores/mapStore";
import type { FieldVariant } from "../../types/map";
import { selectPanelProduct, usePanelField } from "../../map/panelField";
import { useFrameDownload } from "../../map/useFrameDownload";
import { useForecast } from "../forecast/useForecast";
import { modelDisplay } from "../sounding/modelDisplay";
import { compactUtc, forecastLabel, formatUtc } from "../sounding/soundingTime";
import { FORECAST_TITLES, ForecastDialog, type ForecastStep } from "./ForecastDialog";
import { ParameterPicker } from "./ParameterPicker";
import styles from "./ForecastControls.module.css";
import hints from "../../ui/HoverHint.module.css";

export const FORECAST_FIELDS = ["Model", "Run", "Forecast hour", "Parameter"] as const;
export const FORECAST_RANGE_ID = "forecast-hour-range";
const PICKERS = ["model", "run", "hour", "parameter"] as const satisfies readonly (ForecastStep | "parameter")[];
type Picker = (typeof PICKERS)[number];
export interface ForecastControlsProps { className?: string | undefined; }

function fieldOption({ key, label }: FieldVariant) {
  const shortLabel = label.replace(/^Ensemble /u, "").replace(/^Minimum$/u, "Min").replace(/^Maximum$/u, "Max")
    .replace(/^(?:Run member|Member) (\d+)$/u, "M$1").replace(/^(GEFS|GEPS|AIGEFS) (\d+)$/u, "$1$2");
  return { value: key, label, ...(shortLabel !== label && { shortLabel }) };
}

export function ForecastControls({ className }: ForecastControlsProps): ReactNode {
  const forecast = useForecast();
  const context = forecast.status === "ready" ? forecast.context : null;
  const [runDate, cycle] = context === null ? [] : compactUtc(context.run).split(" ");
  const panel = useMapStore((state) => state.activePanel);
  const fourPanels = useMapStore((state) => state.panelLayout === 4);
  const twoParameters = useForecastStore((state) => state.runComparison?.secondary != null);
  const field = usePanelField(panel);
  const comparison = field.comparison;
  const [picker, setPicker] = useState<Picker | null>(null);
  const download = useFrameDownload(picker === "hour");
  const [anchors, setAnchors] = useState<Partial<Record<Picker, HTMLButtonElement>>>({});
  const [parameterAnchor, setParameterAnchor] = useState<HTMLButtonElement | null>(null);
  const [dismissedError, setDismissedError] = useState<Error | null>(null);
  const reason = forecast.status === "error" ? forecast.error.message : forecast.status === "empty" ? "No models available" : "Loading…";
  const hourHint = context === null ? reason : `${forecastLabel(context.hour)} · Valid ${formatUtc(context.validTime)}`;
  const catalogMissing = comparison === null ? field.catalog.data === undefined : field.selectableProducts.length === 0;
  const parameterError = field.catalog.isError && (comparison === null || catalogMissing);
  const parameterErrorOpen = parameterError && field.catalog.error !== dismissedError;
  const parameterAvailable = !catalogMissing && (comparison !== null || context?.fieldsAvailable === true);
  const parameterName = comparison === null ? (panel > 0 ? `Parameter · ${String(panel + 1)}` : "Parameter")
    : fourPanels && twoParameters ? `Parameter · Row ${String(comparison.row + 1)}` : "Parameter";
  const parameterLabel = comparison !== null ? field.product?.shortLabel ?? comparison.product
    : catalogMissing ? (field.catalog.isError ? "Unavailable" : "Loading…") : context !== null && !context.fieldsAvailable ? "Soundings only" : field.product?.shortLabel ?? "—";
  const parameterHint = comparison !== null ? field.product?.label ?? comparison.product
    : catalogMissing ? (field.catalog.isError ? field.catalog.error.message : "Loading parameters…") : context !== null && !context.fieldsAvailable ? (context.model.soundingsAvailable ? "Map fields unavailable for this model. Point soundings are available." : "Map fields unavailable for this run and hour.") : field.product?.label;
  const togglePicker = (kind: Picker, element: HTMLButtonElement): void => {
    setAnchors((current) => current[kind] === element ? current : { ...current, [kind]: element });
    setPicker((current) => current === kind ? null : kind);
  };
  const variants = comparison !== null || context?.fieldsAvailable === true ? field.product?.variants : undefined;
  const hasVariants = variants !== undefined && variants.length > 0;
  return <Surface className={cx(styles.fields, hasVariants && styles.fiveFields, className)} data-motion="fade" role="group" aria-label="Forecast" data-testid="forecast-fields">
    <button className={cx(styles.trigger, hints.target)} type="button" aria-label="Choose model" aria-description={context?.model.label} aria-haspopup="dialog" aria-expanded={picker === "model"} disabled={context === null} onClick={(event) => { togglePicker("model", event.currentTarget); }}>
      <CloudSunIcon className="icon-sm" aria-hidden="true" /><span className={styles.triggerCopy}><span className={styles.name}>Model</span><strong>{context?.model.key === "pearp" ? "PEARP" : context?.model.label ?? "—"}</strong>{context === null ? <small>{reason}</small> : null}</span><CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
      <span className={hints.hint} data-side="bottom" aria-hidden="true">
        {context === null ? reason : <>{context.model.label} · {modelDisplay(context.model).detail}</>}
      </span>
    </button>
    <button className={cx(styles.trigger, hints.target)} type="button" aria-label="Choose run" aria-description={context === null ? undefined : formatUtc(context.run)} aria-haspopup="dialog" aria-expanded={picker === "run"} disabled={context === null} onClick={(event) => { togglePicker("run", event.currentTarget); }}>
      <CalendarDotsIcon className="icon-sm" aria-hidden="true" />
      <span className={styles.triggerCopy}>
        <span className={styles.name}>Run{context !== null && context.run.slice(0, 4) !== context.model.suggestedRun.slice(0, 4) ? ` · ${context.run.slice(0, 4)}` : ""}<span className={styles.runZone}> · UTC</span></span>
        <strong className={styles.runStamp}>{context === null ? "—" : <><span className={styles.runDate}>{runDate} </span>{cycle}</>}</strong>
      </span>
      <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
      <span className={hints.hint} data-side="bottom" aria-hidden="true">{context === null ? reason : formatUtc(context.run)}</span>
    </button>
    <button className={cx(styles.trigger, hints.target)} type="button" aria-label="Choose forecast hour" aria-description={hourHint} aria-haspopup="dialog" aria-expanded={picker === "hour"} aria-controls={FORECAST_RANGE_ID} disabled={context === null} onClick={(event) => { togglePicker("hour", event.currentTarget); }}>
      <ClockIcon className="icon-sm" aria-hidden="true" />
      <span className={styles.triggerCopy}>
        <span className={styles.name}><span className={styles.hourPrefix}>Forecast </span>hour</span>
        <span className={styles.hour}>
          <strong>{context === null ? "—" : forecastLabel(context.hour)}</strong>
          {context === null ? null : <small>{`of ${forecastLabel(context.hours.at(-1) ?? 0)}`}</small>}
        </span>
      </span>
      <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
      <span className={hints.hint} data-side="bottom" aria-hidden="true">{hourHint}</span>
    </button>
    <button ref={setParameterAnchor} className={cx(styles.trigger, hints.target)} type="button" aria-label="Choose parameter" aria-haspopup="dialog" aria-expanded={parameterError ? parameterErrorOpen : picker === "parameter" && parameterAvailable}
      disabled={(comparison === null && context === null) || (!parameterError && !parameterAvailable)}
      aria-description={parameterHint}
      onClick={(event) => { if (parameterError) setDismissedError(null); else togglePicker("parameter", event.currentTarget); }}>
      <SlidersHorizontalIcon className="icon-sm" aria-hidden="true" /><span className={styles.triggerCopy}><span className={styles.name}>{parameterName}</span><strong>{parameterLabel}</strong></span><CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
      <span className={hints.hint} data-side="bottom" aria-hidden="true">{parameterHint}</span>
    </button>
    {hasVariants ? <SourceSelect label="Field" popup="members" toolbarIcon={StackIcon} value={field.variant?.key ?? field.product?.key ?? ""}
      options={variants.map(fieldOption)}
      onChange={(nextKey) => { selectPanelProduct(panel, nextKey); }} /> : null}
    {forecast.status === "error" ? <button type="button" className={styles.retry} onClick={forecast.retry} disabled={forecast.retrying}>Retry models</button> : null}
    <Popover open={parameterErrorOpen} anchor={parameterAnchor} movable role="dialog" label="Parameters unavailable" initialFocus="first"
      className={styles.loadError} onClose={() => { setDismissedError(field.catalog.error); }}>
      {field.catalog.error === null ? null : <SoundingErrorNotice error={field.catalog.error} operation="get_map_catalog"
        onRetry={() => { void field.catalog.refetch(); }} busy={field.catalog.isFetching} testId="parameter-error" />}
      <div className={styles.errorActions}>
        {failureOf(field.catalog.error)?.code === "CONTRACT_VIOLATION" ? <Action tone="accent" disabled={field.catalog.isFetching}
          onClick={() => { void field.catalog.refetch(); }}>Reload parameters</Action> : null}
        <Action onClick={() => { setDismissedError(field.catalog.error); parameterAnchor?.focus(); }}>Dismiss</Action>
      </div>
    </Popover>
    {PICKERS.map((kind) => {
      const anchor = anchors[kind] ?? null;
      const close = (): void => { setPicker((current) => current === kind ? null : current); };
      return <Popover key={kind} id={`forecast-${kind}-picker`} open={picker === kind && (kind === "parameter" ? parameterAvailable : context !== null)}
        movable keepPosition unframed={kind === "parameter"} anchor={anchor} onClose={close} role="dialog"
        label={kind === "parameter" ? "Parameters" : FORECAST_TITLES[kind]} initialFocus="first" align={kind === "parameter" ? "end" : "start"} width="content"
        className={cx(styles.toolbarPicker, kind === "parameter" ? styles.parameterPicker : cx(styles.picker, styles.forecastPicker, kind !== "model" && styles.timePicker))}>
        {kind !== "parameter" && context !== null ? <ForecastDialog context={context} step={kind} anchor={anchor} download={download} onClose={close} /> : null}
        {kind === "parameter" && parameterAvailable ? <ParameterPicker model={field.catalog.data?.fieldModel ?? context?.model.key ?? ""} panel={panel} products={field.selectableProducts}
          selected={comparison?.product ?? field.variant?.key ?? field.product?.key ?? null} anchor={anchor} onClose={close} /> : null}
      </Popover>;
    })}
    <span className={styles.announcement} role="status" aria-label="Forecast downloads">{download.started ? download.message : ""}</span>
  </Surface>;
}
