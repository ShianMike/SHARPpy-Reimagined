import { CaretDownIcon, SelectionSlashIcon, SelectionIcon } from "@phosphor-icons/react";
import { type ReactNode } from "react";
import { Action, IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { useBoxSoundingStore } from "../../stores/boxSoundingStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useAppStore } from "../../stores/appStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { boxCentre, boxDimensions } from "../../map/box/boxGeometry";
import { useActivePanelForecast, type ForecastContext } from "../forecast/useForecast";
import type { Bounds } from "../../types/soundings";
import { hasPointMembers } from "../../lib/ensembleSoundings";
import { modelDisplay } from "../sounding/modelDisplay";
import { compactUtc, forecastLabel } from "../sounding/soundingTime";
import { useOpenSounding } from "../sounding/soundingQueries";
import { DownloadStatus } from "../sounding/DownloadStatus";
import { BoxSoundingIssue } from "./BoxSoundingIssue";
import { InspectorHeader } from "./InspectorHeader";
import styles from "./Inspector.module.css";

function BoxRequest({ context, bounds, revision, children }: {
  context: ForecastContext; bounds: Bounds; revision: number; children: ReactNode;
}): ReactNode {
  const choice = useForecastStore.getState();
  const open = useOpenSounding(() => {
    const box = useBoxSoundingStore.getState();
    const current = useForecastStore.getState();
    return useAppStore.getState().activeWorkspace === "map" && box.mode === "box" && !box.editing && box.revision === revision
      && current.modelKey === choice.modelKey && current.runTime === choice.runTime && current.forecastHour === choice.forecastHour;
  });
  const previous = useSoundingStore((state) => state.open.findLast((summary) => summary.provider === context.model.key
    && summary.runTime === context.run && summary.forecastHour === context.hour && summary.box !== undefined
    && summary.box.bounds.west === bounds.west && summary.box.bounds.east === bounds.east
    && summary.box.bounds.south === bounds.south && summary.box.bounds.north === bounds.north));
  const completed = open.data?.box ?? previous?.box;
  const supported = context.model.soundingsAvailable && !hasPointMembers(context.model) && !context.model.key.startsWith("openmeteo-")
    && context.model.key !== "rdps" && context.model.key !== "gdps" && context.model.key !== "hgefs";
  const submit = (): void => {
    if (!supported || open.isPending) return;
    const [longitude, latitude] = boxCentre(bounds);
    open.mutate({ kind: "model", model: context.model.key, runTime: context.run, forecastHour: context.hour,
      latitude, longitude, location: null, box: bounds });
  };
  const failed = open.isError && !open.cancelled;
  return <>
    <div className={styles.body}>
      {open.isPending ? <DownloadStatus label={`${context.model.label} box`} progress={open.progress} /> : null}
      {open.cancelled ? <p role="status" className={styles.explanation}>Box sounding cancelled.</p> : null}
      {failed ? <BoxSoundingIssue error={open.error} onRetry={submit} busy={open.isPending}
        onRedraw={() => { useBoxSoundingStore.getState().clear(); }} onDismiss={open.reset} /> : null}
      {children}
      {completed === undefined ? null : <p className={styles.explanation}>
        {completed.validColumns.toLocaleString()} columns
        {completed.validColumns === completed.selectedColumns ? "" : ` / ${completed.selectedColumns.toLocaleString()} selected`}
      </p>}
      {!supported ? <p className={styles.explanation}>{context.model.soundingsAvailable
        ? "Point profiles only. Choose HRRR, GFS or another native-grid model."
        : `${context.model.label} supports forecast maps only.`}</p> : null}
    </div>
    {failed ? null : <div className={styles.footer}>
      {open.isPending ? <Action onClick={open.cancel}>Cancel</Action> : <Action tone="accent" disabled={!supported} onClick={submit}>
        {completed === undefined ? "Generate Sounding" : "Regenerate Sounding"}
      </Action>}
    </div>}
  </>;
}

export function BoxInspector({ onClose }: { onClose?: () => void }): ReactNode {
  const bounds = useBoxSoundingStore((state) => state.editing ? state.draft : state.bounds);
  const editing = useBoxSoundingStore((state) => state.editing);
  const revision = useBoxSoundingStore((state) => state.revision);
  const forecast = useActivePanelForecast();
  const context = forecast.status === "ready" ? forecast.context : null;
  const guidance = {
    loading: "Loading models…",
    unavailable: "No forecast for this comparison panel. Choose another panel or forecast hour.",
    empty: "No forecast models are available for this selection.",
    error: "Could not load forecast models.",
    ready: "Drag on the map to select a region.",
  }[forecast.status];
  const dimensions = bounds === null ? null : boxDimensions(bounds);
  const details = <>
    {dimensions === null ? null : <p className={styles.summary}>
      <strong className="tabular">{dimensions[0].toFixed(1)} × {dimensions[1].toFixed(1)} km</strong>
      {context === null ? null : <span>{modelDisplay(context.model).grid ?? "Native"} grid</span>}
    </p>}
    {context === null ? null : <div className={styles.context}>
      <strong>{context.model.label} <span className="tabular">{forecastLabel(context.hour)}</span></strong>
      <time className="tabular" dateTime={context.validTime}>Valid {compactUtc(context.validTime)}</time>
    </div>}
    {bounds === null || editing || context === null ? <p role="status" className={styles.explanation}
      data-feedback={editing || context !== null ? undefined : forecast.status === "loading" ? "loading" : "warning"}>
      {editing ? "Adjusting box…" : guidance}
    </p> : null}
    <details className={styles.disclosure}>
      <summary>How It Works<CaretDownIcon className="chevron icon-sm" aria-hidden="true" /></summary>
      <p>Drag inside the box to move it or drag a corner to resize. Hold Space to pan.</p>
      <p>With the map focused, press Enter to draw a small box. Use the arrow keys on a corner to resize it.</p>
      <p>Thin traces show up to 64 grid columns. The thick trace and diagnostics use the area mean above the contributing terrain.</p>
    </details>
  </>;
  return <Surface as="aside" aria-label="Box Sounding" elevation="floating" className={styles.inspector} data-kind="box" data-testid="box-inspector">
    <InspectorHeader icon={SelectionIcon} title="Box Sounding" onClose={onClose}>
      <IconAction icon={SelectionSlashIcon} size="sm" label="Clear box" disabled={bounds === null} onClick={() => { useBoxSoundingStore.getState().clear(); }} />
    </InspectorHeader>
    {bounds !== null && !editing && context !== null
      ? <BoxRequest key={`${context.model.key}:${context.run}:${String(context.hour)}:${String(revision)}`} context={context} bounds={bounds} revision={revision}>
        {details}
      </BoxRequest>
      : <div className={styles.body}>{details}</div>}
  </Surface>;
}
