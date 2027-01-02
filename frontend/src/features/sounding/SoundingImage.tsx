import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import type { RenderChoice } from "../../types/soundings";
import type { ViewPoint } from "../../types/soundingView";
import { convertUnit, displayUnit } from "../../lib/displayUnits";
import { useUiStore } from "../../stores/uiStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { SoundingErrorNotice } from "./SoundingErrorNotice";
import { useObjectUrl } from "./soundingQueries";
import { LevelReadout } from "./LevelReadout";
import { levelReadings } from "./levelReadings";
import { SoundingControls } from "./SoundingControls";
import { SourceSelect } from "./SourceFields";
import { useSoundingGesture } from "./useSoundingGesture";
import { useSoundingZoom } from "./useSoundingZoom";
import { ZoomActions } from "./SoundingViewControls";
import { ChartLevels } from "./ChartLevels";
import { useSoundingView } from "./useSoundingView";
import { useSoundingLocator, useSoundingLocatorSource } from "./useSoundingLocator";
import { replaceValues } from "./viewHistory";
import { SoundingRenderStatus, type SoundingRenderPhase } from "./SoundingRenderStatus";
import styles from "./Viewer.module.css";

export function SoundingImage({ soundingId, choice, title, timeControl, navigation, controlsTarget, compact = false, timeIndex = 0 }: {
  soundingId: string; choice: RenderChoice; title: string; timeControl?: ReactNode; navigation?: ReactNode;
  controlsTarget?: HTMLDivElement | null; compact?: boolean; timeIndex?: number;
}): ReactNode {
  const units = useUiStore((state) => state.units);
  const mode = useSoundingStore((state) => state.mode);
  const parcelColumns = useSoundingStore((state) => state.parcelColumns);
  const setParcelColumns = useSoundingStore((state) => state.setParcelColumns);
  const quality = useSoundingStore((state) => state.quality);
  const setQuality = useSoundingStore((state) => state.setQuality);
  const editing = useSoundingStore((state) => state.editing);
  const setEditing = useSoundingStore((state) => state.setEditing);
  const [selectedPoint, setSelected] = useState<string | null>(null);
  const [inspected, setInspected] = useState<{ image: Blob; index: number; x: number; y: number; chart: "skew" | "hodograph"; box: DOMRect } | null>(null);
  const clearInspection = useCallback(() => { setInspected(null); }, []);
  const inspectButton = useRef<HTMLButtonElement>(null);
  const locatorSource = useSoundingLocatorSource(soundingId, timeIndex);
  const { image, edit, state, chartOptions, edits, request, busy, ready, update } = useSoundingView(soundingId, choice, quality, timeIndex, locatorSource !== null);
  const { view: data, pending: locatorPending, contains: insideLocator } = useSoundingLocator(soundingId, timeIndex, locatorSource, image.data, image.isPlaceholderData);
  const { viewport, frame, scale, ratio, fitted, fitWidth, zoomTo, panTo, onFit, fitPlot } = useSoundingZoom(data, compact, clearInspection);
  const pixels = compact ? Math.round : Math.floor;
  const editedLevels = useMemo(() => {
    const indices = new Set(edits.map((edit) => String(edit.index)));
    return new Set(data?.points.filter((point) => indices.has(point.id.split(":")[1] ?? "") && point.values.some((field) => field.original !== null && field.value !== field.original)).map((point) => point.id.split(":")[1]));
  }, [data?.points, edits]);
  const pointTitles = useMemo(() => editing ? data?.points.map((point) => `${point.label}: ${point.values.map((v) => {
    const unit = displayUnit(v.unit, units);
    return convertUnit(v.value, v.unit, unit).toFixed(1) + " " + unit;
  }).join(", ")}`) : [], [data?.points, units, editing]);
  const unavailable = busy || image.isError;
  const statusPhase: SoundingRenderPhase | null = busy ? (data === undefined ? "initial" : edit.isPending ? "recalculating" : "updating")
    : data !== undefined && locatorPending && !image.isError && !edit.isError ? "refining" : null;
  const pointsById = useMemo(() => new Map((data?.points ?? []).map((point) => [point.id, point])), [data?.points]);
  const levelIndex = inspected?.image === data?.image ? inspected?.index ?? 0 : 0;
  const level = data?.inspection.levels[levelIndex];
  const windLevels = useMemo(() => data?.inspection.levels.filter((level) => level.hodograph !== null) ?? [], [data?.inspection.levels]);
  const windIndex = Math.max(0, windLevels.findIndex((wind) => wind.index === level?.index));
  const windLevel = windLevels[windIndex];
  const inspecting = !editing && !unavailable && inspected !== null && inspected.image === data?.image && level !== undefined;
  const winter = data?.beta?.winter;
  const { all: readings, wind: windReadings, skew: skewReadings } = useMemo(
    () => levelReadings(editing ? undefined : level, units, winter), [level, units, editing, winter]);
  const inspect = (index: number, position?: { x: number; y: number }, chart: "skew" | "hodograph" = "skew"): void => {
    if (data === undefined || unavailable || editing) return;
    const rect = frame.current?.getBoundingClientRect();
    const level = data.inspection.levels[index];
    if (rect === undefined || level === undefined) return;
    const { x, y } = position ?? { x: rect.left + (chart === "hodograph" ? level.hodograph?.x ?? 0 : data.inspection.bounds.right) * rect.width,
      y: rect.top + (chart === "hodograph" ? level.hodograph?.y ?? 0 : level.y) * rect.height };
    setInspected((previous) => previous?.image === data.image && previous.index === index && previous.x === x && previous.y === y && previous.chart === chart ? previous : { image: data.image, index, x, y, chart, box: rect });
  };
  const url = useObjectUrl(data?.image);
  const box = inspected?.box;
  const linkedPosition = (chart: "skew" | "hodograph"): { x: number; y: number } => {
    if (inspected?.chart === chart) return inspected;
    const point = chart === "skew"
      ? pointsById.get(`tmpc:${String(level?.index)}`) ?? pointsById.get(`dwpc:${String(level?.index)}`)
      : level?.hodograph;
    return { x: (box?.left ?? 0) + (point?.x ?? (chart === "skew" ? data?.inspection.bounds.right ?? 0 : 0.75)) * (box?.width ?? 0),
      y: (box?.top ?? 0) + (chart === "skew" ? level?.y ?? 0 : point?.y ?? data?.inspection.bounds.top ?? 0) * (box?.height ?? 0) };
  };
  const undo = useCallback((): void => { if (!busy && state.cursor > 0) update({ ...state, cursor: state.cursor - 1 }); }, [busy, state, update]);
  const redo = useCallback((): void => { if (!busy && state.cursor < state.history.length - 1) update({ ...state, cursor: state.cursor + 1 }); }, [busy, state, update]);
  const { gesture, preview, start, move, finish, cancel: cancelGesture } = useSoundingGesture({
    viewport, data, view: image.data, request, editing, unavailable, insideLocator,
    select: setSelected, edit: edit.mutate, inspect, clear: clearInspection, scale, zoomTo, panTo,
  });
  const handleInspectMode = useCallback((): void => { cancelGesture(); setEditing(false); setSelected(null); }, [cancelGesture, setEditing]);
  const firstPointId = data?.points[0]?.id ?? null;
  const selected = editing ? selectedPoint ?? firstPointId : null;
  const handleStartEdit = useCallback((): void => { setEditing(true); setSelected((current) => current ?? firstPointId); }, [firstPointId, setEditing]);
  const { mutate: mutateEdit } = edit;
  const handleResetEdit = useCallback((): void => { mutateEdit({ ...request, edits: [] }); }, [mutateEdit, request]);
  const handleSelectHistory = useCallback((cursor: number): void => { update({ ...state, cursor }); }, [state, update]);
  const handleApplyPointEdit = useCallback((point: ViewPoint, values: Record<string, number>): void => {
    mutateEdit({ ...request, edits: replaceValues(edits, Number(point.id.split(":")[1]), values) });
  }, [mutateEdit, request, edits]);
  const handleOptionChange = useCallback((groupKey: string, value: string, allHeights: boolean): void => {
    const options = { ...chartOptions, [groupKey === "chart" && value === "HEIGHT CHARTS" ? "panel" : groupKey]: value };
    if (groupKey === "chart" && value !== "HEIGHT CHARTS" && allHeights) delete options.panel;
    useSoundingStore.setState({ chartOptions: options });
    update({ ...state, options });
  }, [chartOptions, state, update]);

  useEffect(() => {
    if (!inspecting || compact) return;
    const dismiss = (event: KeyboardEvent): void => { if (event.key === "Escape") { event.preventDefault(); setInspected(null); } };
    window.addEventListener("keydown", dismiss);
    return () => { window.removeEventListener("keydown", dismiss); };
  }, [compact, inspecting]);

  const parcelColumnControl = useMemo(() => (
    <SourceSelect label="Parcel table columns" inlineLabel="Parcel table" value={parcelColumns} options={[
      { value: "cape", label: "ECAPE / 3CAPE / 6CAPE" },
      { value: "levels", label: "LFC / EL / MPL" },
    ]} onChange={setParcelColumns} />
  ), [parcelColumns, setParcelColumns]);
  const layout = useUiStore((store) => store.soundingLayout);
  const exportFilename = useMemo(
    () => title.replace(/[^a-zA-Z0-9_-]+/g, "-") + (layout === "beta" ? "-beta" : "") + (mode === "winter" ? "-winter" : "-" + choice) + (timeIndex > 0 ? `-time-${String(timeIndex + 1)}` : "") + (edits.length ? "-edited" : "") + ".png",
    [title, layout, mode, choice, timeIndex, edits.length],
  );
  const controls = <SoundingControls
    docked={controlsTarget !== undefined}
    inspectButton={inspectButton}
    mode={mode}
    busy={busy}
    unavailable={unavailable}
    ready={ready}
    locatorPending={locatorPending}
    editing={editing}
    selected={selected}
    data={data}
    state={state}
    edits={edits}
    editedLevels={editedLevels}
    soundingId={soundingId}
    choice={choice}
    quality={quality}
    request={request}
    scale={scale}
    ratio={ratio}
    fitted={fitted}
    fitWidth={fitWidth}
    filename={exportFilename}
    timeControl={timeControl}
    parcelColumnControl={parcelColumnControl}
    onStartEdit={handleStartEdit}
    onInspect={handleInspectMode}
    onUndo={undo}
    onRedo={redo}
    onReset={handleResetEdit}
    onSelectHistory={handleSelectHistory}
    onSelectPoint={setSelected}
    onApplyPointEdit={handleApplyPointEdit}
    onOptionChange={handleOptionChange}
    onZoom={zoomTo}
    onFit={onFit}
    onQualityChange={setQuality}
  />;
  return <div className={styles.imageViewer} onKeyDown={(event) => {
    if ((event.target as HTMLElement).closest("input,select,textarea,[role=combobox],[role=listbox],[data-popover]")) return;
    if (event.key === "Escape") {
      if (editing || selected !== null || inspected !== null || gesture.current !== null) event.preventDefault();
      cancelGesture(); setEditing(false); setSelected(null); setInspected(null);
    }
    if ((event.ctrlKey || event.metaKey) && ["z", "y"].includes(event.key.toLowerCase())) {
      event.preventDefault(); if (event.shiftKey || event.key.toLowerCase() === "y") redo(); else undo();
    }
  }}>
    {compact ? <div className={styles.profile}>
      {navigation}
      {data === undefined || data.inspection.levels.length === 0 ? null :
        <button type="button" disabled={unavailable} onClick={fitPlot}>Fit Skew-T</button>}
    </div> : navigation == null ? null : <div className={styles.showSidebar}>{navigation}</div>}
    {controlsTarget === undefined ? controls : controlsTarget === null ? null : createPortal(controls, controlsTarget)}
    <div className={styles.stage} data-testid="sounding-stage">
      <div ref={viewport} className={styles.viewport} aria-busy={busy} tabIndex={0} role="region" aria-label="Sounding image. Use zoom controls, then drag to pan." onScroll={() => { if (!compact) clearInspection(); }}>
        <div className={styles.canvasSpace}>
          {url !== null && data !== undefined ? <div ref={frame} className={styles.imageFrame} data-editing={editing}
            style={{ "--image-width": String(pixels(data.width * scale)) + "px", "--image-height": String(pixels(data.height * scale)) + "px" } as CSSProperties}
            onPointerDown={start} onPointerMove={move} onPointerLeave={(event) => {
              if (event.pointerType !== "touch" && event.pointerType !== "pen"
                && (!(event.relatedTarget instanceof Element) || event.relatedTarget.closest("[data-sounding-level]") === null)) clearInspection();
            }} onPointerUp={finish}
            onPointerCancel={(event) => { cancelGesture(event); setInspected(null); }} onLostPointerCapture={cancelGesture}>
            <img className={styles.image} src={url} alt={(data.beta ? "Beta sounding: " : "Sounding: ") + title} draggable={false} data-testid="sounding-image" />
            {editing || unavailable || data.inspection.levels.length === 0 ? null : <svg className={styles.inspectionOverlay} viewBox={`0 0 ${String(data.width)} ${String(data.height)}`}>
              <rect x={data.inspection.bounds.left * data.width} y={data.inspection.bounds.top * data.height}
                width={(data.inspection.bounds.right - data.inspection.bounds.left) * data.width} height={(data.inspection.bounds.bottom - data.inspection.bounds.top) * data.height}
                role="slider" tabIndex={0} aria-label="Skew-T inspection level" aria-orientation="vertical" aria-valuemin={0} aria-valuemax={data.inspection.levels.length - 1}
                aria-valuenow={levelIndex} aria-valuetext={readings.map(([label, value]) => `${label}: ${value}`).join("; ")}
                onFocus={() => { inspect(levelIndex); }} onBlur={() => { setInspected(null); }} onKeyDown={(event) => {
                  if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
                  event.preventDefault();
                  inspect(event.key === "Home" ? 0 : event.key === "End" ? data.inspection.levels.length - 1 : Math.max(0, Math.min(data.inspection.levels.length - 1, levelIndex + (event.key === "ArrowUp" ? 1 : -1))));
                }} />
              {windLevel?.hodograph == null ? null : <circle className={styles.windCursor} cx={windLevel.hodograph.x * data.width} cy={windLevel.hodograph.y * data.height} r={12 / scale}
                role="slider" tabIndex={0} aria-label="Hodograph inspection level" aria-valuemin={0} aria-valuemax={windLevels.length - 1} aria-valuenow={windIndex}
                aria-valuetext={windReadings.map(([label, value]) => `${label}: ${value}`).join("; ")}
                onFocus={() => { inspect(data.inspection.levels.indexOf(windLevel), undefined, "hodograph"); }} onBlur={() => { setInspected(null); }} onKeyDown={(event) => {
                  if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
                  event.preventDefault();
                  const next = windLevels[event.key === "Home" ? 0 : event.key === "End" ? windLevels.length - 1 : Math.max(0, Math.min(windLevels.length - 1, windIndex + (event.key === "ArrowUp" ? 1 : -1)))];
                  if (next !== undefined) inspect(data.inspection.levels.indexOf(next), undefined, "hodograph");
                }} />}
              {!inspecting ? null : <g aria-hidden="true" data-testid="level-highlights">
                <line x1={data.inspection.bounds.left * data.width} x2={data.inspection.bounds.right * data.width} y1={level.y * data.height} y2={level.y * data.height} />
                {[pointsById.get(`tmpc:${String(level.index)}`), pointsById.get(`dwpc:${String(level.index)}`)].map((point) =>
                  point === undefined ? null : <circle key={point.id} cx={point.x * data.width} cy={point.y * data.height} r={4 / scale} />)}
                {level.hodograph === null ? null : <circle data-kind="hodograph" cx={level.hodograph.x * data.width} cy={level.hodograph.y * data.height} r={8 / scale} />}
              </g>}
            </svg>}
            {editing ? <svg className={styles.editOverlay} viewBox={"0 0 " + String(data.width) + " " + String(data.height)} aria-hidden="true">
              {data.points.map((point, index) => <circle key={point.id} cx={point.x * data.width} cy={point.y * data.height} r={(editedLevels.has(point.id.split(":")[1]) ? 6 : 4) / scale} data-edited={editedLevels.has(point.id.split(":")[1])} data-selected={point.id === selected}><title>{pointTitles?.[index]}{editedLevels.has(point.id.split(":")[1]) ? " · Edited level" : ""}</title></circle>)}
              {preview === null ? null : <circle cx={preview.x * data.width} cy={preview.y * data.height} r={7 / scale} data-selected="true" />}
            </svg> : null}
          </div> : null}
        </div>
      </div>
      {statusPhase === null ? null : <SoundingRenderStatus phase={statusPhase} overImage={data !== undefined} title={title} />}
      {!busy && (image.isError || edit.isError) ? <div className={styles.failure} data-retained={data !== undefined}><SoundingErrorNotice error={edit.error ?? image.error} operation="render_sounding_view" onRetry={() => { if (edit.isError && edit.variables) edit.mutate(edit.variables); else void image.refetch(); }} busy={busy} testId="render-error" /></div> : null}
    </div>
    {compact && data !== undefined ? <div className={styles.chartTools}>
      <div role="group" aria-label="Chart zoom" className={styles.chartZoom}>
        <ZoomActions scale={scale} ratio={ratio} fitted={fitted} fitWidth={fitWidth} onZoom={zoomTo} onFit={onFit} />
      </div>
      {editing ? <div className={styles.editStatus}>
        <span>Drag a point to edit its level.</span>
        <button type="button" onClick={() => { handleInspectMode(); viewport.current?.focus({ preventScroll: true }); }}>Done</button>
      </div> : unavailable || level === undefined ? null :
        <ChartLevels index={levelIndex} count={data.inspection.levels.length} readings={readings}
          active={inspecting} plotted={level.hodograph !== null} onSelect={inspect} />}
    </div> : null}
    {!inspecting || compact ? null : <>
      <LevelReadout chart="skew" position={linkedPosition("skew")} readings={skewReadings} onLeave={() => { setInspected(null); }} />
      <LevelReadout chart="hodograph" position={linkedPosition("hodograph")} readings={windReadings}
        unplotted={level.hodograph === null} onLeave={() => { setInspected(null); }} />
    </>}
  </div>;
}
