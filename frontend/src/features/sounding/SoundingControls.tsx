import {
  ArrowCounterClockwiseIcon,
  ArrowUUpLeftIcon,
  ArrowUUpRightIcon,
  CaretDownIcon,
  CloudLightningIcon,
  HandIcon,
  PencilSimpleIcon,
  SnowflakeIcon,
} from "@phosphor-icons/react";
import { memo, type ReactNode, type RefObject } from "react";
import type { ImageMode, RenderChoice } from "../../types/soundings";
import type { SoundingMode, SoundingView, ViewEdit, ViewPoint, ViewRequest } from "../../types/soundingView";
import type { ViewState } from "./viewHistory";
import { useSoundingStore } from "../../stores/soundingStore";
import { Action } from "../../ui/Controls";
import { AscentPicker } from "./AscentPicker";
import { HodographControls } from "./HodographControls";
import { LevelEditor } from "./LevelEditor";
import { SoundingAnimation } from "./SoundingAnimation";
import { SoundingExport } from "./SoundingExport";
import { SoundingLayoutPicker } from "../../ui/SoundingLayoutPicker";
import { SoundingViewControls } from "./SoundingViewControls";
import { useSoundingSection } from "./useSoundingSection";
import { SourceSelect } from "./SourceFields";
import styles from "./SoundingControls.module.css";

export interface SoundingControlsProps {
  docked: boolean;
  inspectButton: RefObject<HTMLButtonElement | null>;
  mode: SoundingMode;
  busy: boolean;
  unavailable: boolean;
  ready: boolean;
  locatorPending: boolean;
  editing: boolean;
  selected: string | null;
  data: SoundingView | undefined;
  state: ViewState;
  edits: readonly ViewEdit[];
  editedLevels: ReadonlySet<string | undefined>;
  soundingId: string;
  choice: RenderChoice;
  quality: ImageMode;
  request: ViewRequest;
  scale: number;
  ratio: number;
  fitted: boolean;
  fitWidth: boolean;
  filename: string;
  timeControl?: ReactNode;
  parcelColumnControl?: ReactNode;
  onStartEdit: () => void;
  onInspect: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onReset: () => void;
  onSelectHistory: (cursor: number) => void;
  onSelectPoint: (id: string | null) => void;
  onApplyPointEdit: (point: ViewPoint, values: Record<string, number>) => void;
  onOptionChange: (groupKey: string, value: string, allHeightCharts: boolean) => void;
  onZoom: (value: number) => void;
  onFit: (fitWidth: boolean) => void;
  onQualityChange: (quality: ImageMode) => void;
}

export const SoundingControls = memo(function SoundingControls({
  docked,
  inspectButton,
  mode,
  busy,
  unavailable,
  ready,
  locatorPending,
  editing,
  selected,
  data,
  state,
  edits,
  editedLevels,
  soundingId,
  choice,
  quality,
  request,
  scale,
  ratio,
  fitted,
  fitWidth,
  filename,
  timeControl,
  parcelColumnControl,
  onStartEdit,
  onInspect,
  onUndo,
  onRedo,
  onReset,
  onSelectHistory,
  onSelectPoint,
  onApplyPointEdit,
  onOptionChange,
  onZoom,
  onFit,
  onQualityChange,
}: SoundingControlsProps): ReactNode {
  const charts = useSoundingSection("charts");
  const allHeightCharts = (request.panel ?? data?.selection.panel) === "HEIGHT CHARTS";
  const allHeightChoice = data?.options.find((group) => group.key === "panel")?.choices.find((option) => option.key === "HEIGHT CHARTS");
  return (
    <div className={styles.tools} data-docked={docked} role="toolbar" aria-label="Sounding image controls">
      <SoundingLayoutPicker />
      <div className={styles.choiceRow} role="group" aria-label="Sounding weather mode">
        <span>Mode</span>
        <div className={styles.choices}>
          <Action aria-pressed={mode === "severe"} disabled={busy} onClick={() => { useSoundingStore.getState().setMode("severe"); }}><CloudLightningIcon className="icon-sm" />Severe</Action>
          <Action aria-pressed={mode === "winter"} disabled={busy} onClick={() => { useSoundingStore.getState().setMode("winter"); }}><SnowflakeIcon className="icon-sm" />Winter</Action>
        </div>
      </div>
      <div className={styles.toolGroup} role="group" aria-label="Profile controls">
        {timeControl}
        <div className={styles.choiceRow}>
          <span>Tool</span>
          <div className={styles.choices}>
            <Action ref={inspectButton} aria-pressed={!editing} onClick={onInspect}><HandIcon className="icon-sm" />Inspect</Action>
            <Action aria-pressed={editing} onClick={onStartEdit} disabled={data === undefined || unavailable}><PencilSimpleIcon className="icon-sm" />Edit profile</Action>
          </div>
        </div>
        {mode === "severe" ? <AscentPicker /> : null}
        {state.history.length < 2 ? null : <><SourceSelect label="Undo history" inlineLabel="History" value={state.cursor} disabled={busy}
          options={state.history.map((snapshot, index) => ({ value: index, label: snapshot.length === 0 ? index === 0 ? "Original profile" : `${String(index)} · Reset profile`
            : `${String(index)} · ${String(snapshot.length)} edited ${snapshot.length === 1 ? "level" : "levels"}` }))}
          onChange={onSelectHistory} />
        <div className={styles.historyActions}>
          <Action aria-label="Undo edit" disabled={busy || state.cursor === 0} onClick={onUndo}><ArrowUUpLeftIcon className="icon-sm" />Undo</Action>
          <Action aria-label="Redo edit" disabled={busy || state.cursor >= state.history.length - 1} onClick={onRedo}><ArrowUUpRightIcon className="icon-sm" />Redo</Action>
          <Action aria-label="Reset profile" disabled={busy || edits.length === 0} onClick={onReset}><ArrowCounterClockwiseIcon className="icon-sm" />Reset</Action>
        </div></>}
      </div>
      {!editing || data === undefined ? null : <LevelEditor points={data.points} selected={selected} edited={editedLevels} busy={unavailable} onSelect={onSelectPoint}
        onApply={onApplyPointEdit} onDone={() => { onInspect(); inspectButton.current?.focus(); }} />}
      {mode !== "severe" || !data?.options.length ? null : <section className={styles.panelPicker} aria-label="Chart Panels">
        <details {...charts} data-motion="details">
          <summary><h2>Chart Panels</h2><CaretDownIcon className="chevron icon-sm" aria-hidden="true" /></summary>
          {data.options.map((group) => <SourceSelect key={group.key} label={group.label} disabled={busy}
            inlineLabel={group.key === "chart" ? "Height" : "Diagnostic"}
            value={group.key === "chart" && allHeightCharts ? "HEIGHT CHARTS" : request[group.key] ?? data.selection[group.key]}
            options={[
              ...(group.key === "panel" && allHeightCharts ? [{ value: "HEIGHT CHARTS", label: "All height charts shown" }] : []),
              ...group.choices.filter((option) => option.key !== "HEIGHT CHARTS").map((option) => ({ value: option.key, label: option.label })),
              ...(group.key === "chart" && allHeightChoice !== undefined ? [{ value: allHeightChoice.key, label: allHeightChoice.label }] : []),
            ]}
            onChange={(value) => { onOptionChange(group.key, value, allHeightCharts); }} />)}
          {parcelColumnControl}
        </details>
      </section>}
      <HodographControls mode={mode} />
      <SoundingViewControls scale={scale} ratio={ratio} fitted={fitted} fitWidth={fitWidth}
        onZoom={onZoom} onFit={onFit} />
      <SoundingExport view={data} quality={quality} onQualityChange={onQualityChange} ready={ready && !locatorPending} busy={busy || locatorPending}
        filename={filename}>
        <SoundingAnimation id={soundingId} choice={choice} quality={quality} view={request} ready={ready} />
      </SoundingExport>
    </div>
  );
});
