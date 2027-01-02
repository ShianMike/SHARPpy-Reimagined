// Sounding sources and the interactive view drawn by sharpmod's native renderer.
import { PulseIcon, SidebarSimpleIcon, ArrowLineLeftIcon, CellTowerIcon } from "@phosphor-icons/react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type Ref, type RefObject } from "react";
import { Action, EmptyPanel, IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { Popover } from "../../components/Popover";
import { VisuallyHidden } from "../../components/VisuallyHidden";
import { cx } from "../../lib/cx";
import { useCanCopyPng } from "../../lib/imageClipboard";
import { MAX_OPEN, pendingDiscardSounding, useActiveSounding, useSoundingStore } from "../../stores/soundingStore";
import { OpenSoundings, soundingMeta } from "./OpenSoundings";
import { SoundingImage } from "./SoundingImage";
import { SourcePanel } from "./SourcePanel";
import styles from "./Sounding.module.css";
import viewer from "./Viewer.module.css";
import { CompactSounding, SourceSelect } from "./SourceFields";
import { formatUtc } from "./soundingTime";
import { SoundingRecoveryStatus } from "./SoundingRecoveryControls";

type View = "sources" | "chart" | "controls";
const panels = { sources: "sounding-sources-panel", chart: "sounding-chart", controls: "sounding-controls" };
const labels = { sources: "Sources", chart: "Chart", controls: "Controls" };

function ViewTabs({ compact, view, select }: { compact: boolean; view: View; select: (view: View) => void }): ReactNode {
  const views: View[] = compact ? ["sources", "chart", "controls"] : ["sources", "controls"];
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const index = views.indexOf(view);
    const next = event.key === "Home" ? views[0] : event.key === "End" ? views.at(-1)
      : event.key === "ArrowRight" ? views[(index + 1) % views.length]
      : event.key === "ArrowLeft" ? views.at(index - 1) : undefined;
    if (next === undefined) return;
    event.preventDefault();
    select(next);
    document.getElementById(`sounding-${next}-tab`)?.focus();
  };
  return <div className={styles.sideTabs} role="tablist" aria-label={compact ? "Sounding view" : "Sidebar view"} onKeyDown={onKeyDown}>
    {views.map((item) => <button key={item} type="button" role="tab" className={styles.sideTab} id={`sounding-${item}-tab`}
      aria-selected={view === item} aria-controls={panels[item]} tabIndex={view === item ? 0 : -1}
      onClick={() => { select(item); }}>{labels[item]}</button>)}
  </div>;
}

function SoundingViewer({ sidebarOpen, onShow, showRef, controlsTarget, controls, chart }: {
  sidebarOpen: boolean; onShow: () => void; showRef: Ref<HTMLButtonElement>; controlsTarget: HTMLDivElement | null;
  controls: boolean; chart: "split" | "visible" | "hidden";
}): ReactNode {
  const active = useActiveSounding();
  const choice = useSoundingStore((state) => state.choice);
  const timeIndex = useSoundingStore((state) => active === null ? 0 : state.timeIndices[active.soundingId] ?? 0);
  const showLabel = controls ? "Show Controls" : "Show Sources";
  const compact = chart !== "split";
  // Keep the viewport measurable while the portalled Controls panel adjusts zoom.
  const panel = compact ? { id: panels.chart, role: "tabpanel", "aria-labelledby": "sounding-chart-tab",
    "aria-hidden": chart === "hidden", inert: chart === "hidden" } : { id: panels.chart, "aria-label": "Sounding" };
  if (active === null) {
    return (
      <Surface as="section" className={viewer.viewer} {...panel}>
        <div className={cx(viewer.stage, viewer.empty)}>
          <EmptyPanel
            icon={PulseIcon}
            title="No Sounding Open"
            message="Choose a source to open a profile, then explore the sounding and hodograph."
          >{compact ? <Action onClick={onShow}>Choose a Source</Action>
            : sidebarOpen ? null : <Action ref={showRef} onClick={onShow} aria-expanded={false} aria-controls="sounding-sources"><SidebarSimpleIcon className="icon-sm" aria-hidden="true" />{showLabel}</Action>}</EmptyPanel>
        </div>
      </Surface>
    );
  }
  const levels = timeIndex === 0 ? `${String(active.levelCount)} levels` : "Selected profile";
  const times = active.timeCount > 1 ? `, time ${String(timeIndex + 1)} of ${String(active.timeCount)}` : "";
  const current = { ...active, validTime: active.times === undefined ? active.validTime : active.times[timeIndex] ?? null };
  return (
    <Surface as="section" className={viewer.viewer} {...panel} aria-description={`${active.title}, ${soundingMeta(current)}, ${levels}${times}`} data-testid="sounding-viewer">
      <SoundingImage key={`${active.soundingId}:${String(timeIndex)}`} soundingId={active.soundingId} timeIndex={timeIndex} choice={choice} title={active.title} controlsTarget={controlsTarget}
        compact={compact}
        navigation={compact ? <div className={viewer.profileText}><strong>{active.title}</strong><span>{soundingMeta(current)}</span></div>
          : sidebarOpen ? null : <IconAction ref={showRef} icon={SidebarSimpleIcon} label={showLabel} aria-expanded={false} aria-controls="sounding-sources" onClick={onShow} />}
        timeControl={active.timeCount < 2 ? null : <SourceSelect label="Sounding time (UTC)" inlineLabel="Time (UTC)" value={timeIndex}
            options={Array.from({ length: active.timeCount }, (_, index) => ({ value: index, label: `${String(index + 1)} · ${formatUtc(active.times?.[index] ?? null)}` }))}
            onChange={(index) => { useSoundingStore.getState().setTimeIndex(active.soundingId, index); }} />} />
    </Surface>
  );
}

function DiscardSoundingChanges({ fallback }: { fallback: RefObject<HTMLDivElement | null> }): ReactNode {
  const change = useSoundingStore((state) => state.pendingChanges[0]);
  const sounding = useSoundingStore(pendingDiscardSounding);
  const [anchor] = useState(() => document.activeElement instanceof HTMLElement ? document.activeElement : document.body);
  const resolve = (discard: boolean): void => {
    useSoundingStore.getState().resolveDiscard(discard);
    requestAnimationFrame(() => {
      if (useSoundingStore.getState().pendingChanges.length === 0) {
        const target = anchor.isConnected && !anchor.closest("[inert], [hidden]") ? anchor
          : fallback.current?.querySelector<HTMLElement>('#sounding-chart-tab[aria-selected="true"]') ?? fallback.current;
        target?.focus();
      }
    });
  };
  return <Popover open={sounding !== undefined} anchor={anchor} movable role="dialog" label="Discard sounding changes?" initialFocus="first" className={styles.discardDialog} onClose={() => { resolve(false); }}>
    <h2 className={styles.discardHeading}>Discard sounding changes?</h2>
    <div className={styles.discardBody}>
      {change?.kind === "open" ? <p>All {MAX_OPEN} open soundings have local work. To open <strong>{change.summary.title}</strong>, close this sounding first.</p> : null}
      <div className={styles.discardProfile}>
        <p className={styles.hint}>Sounding to close</p>
        <p className={styles.discardTitle}>{sounding?.title}</p>
        {sounding === undefined ? null : <p className={styles.hint}>{soundingMeta(sounding)}</p>}
      </div>
      <div className={styles.discardMessage}>
        <p>Your profile edits and undo history will be discarded.</p>
        <p className={styles.hint}>Your original sounding data stays unchanged.</p>
      </div>
    </div>
    <div className={styles.discardActions}>
      <Action data-autofocus onClick={() => { resolve(false); }}>Cancel</Action>
      <Action tone="accent" onClick={() => { resolve(true); }}>{change?.kind === "open" ? "Discard & open sounding" : "Discard & close"}</Action>
    </div>
  </Popover>;
}

export function SoundingWorkspace(): ReactNode {
  const canCopyPng = useCanCopyPng();
  const sidebarOpen = useSoundingStore((state) => state.sidebarOpen);
  const controls = useSoundingStore((state) => state.controlsTab);
  const [controlsTarget, setControlsTarget] = useState<HTMLDivElement | null>(null);
  const active = useActiveSounding();
  const [compact, setCompact] = useState(false);
  const [chartOpen, setChartOpen] = useState(active !== null);
  const workspaceRef = useRef<HTMLDivElement>(null);
  const pending = useSoundingStore((state) => state.pendingChanges[0]);
  const showRef = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const workspace = workspaceRef.current;
    if (workspace === null) return;
    const measure = (): void => {
      const { clientWidth: width, clientHeight: height } = workspace;
      const next = width < 720 || (width < 960 && height < 480);
      if (width === 0 || next === compact) return;
      // Preserve the focused form or chart when a tablet switches orientation.
      const focused = document.activeElement;
      if (focused && workspace.contains(focused)) {
        const viewTab = Object.keys(labels).some((view) => focused.id === `sounding-${view}-tab`);
        if (focused.closest("#sounding-sources") || (viewTab && focused.id !== "sounding-chart-tab")) {
          setChartOpen(false);
          if (!next) useSoundingStore.setState({ sidebarOpen: true });
        } else if (focused.closest("#sounding-chart")) setChartOpen(true);
        if (viewTab) {
          requestAnimationFrame(() => {
            if (document.activeElement !== document.body) return;
            const target = workspace.querySelector<HTMLElement>(`#${focused.id}`)
              ?? workspace.querySelector<HTMLElement>('#sounding-chart [role="region"]') ?? workspace;
            target.focus({ preventScroll: true });
          });
        }
      }
      setCompact(next);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(workspace);
    return () => { observer.disconnect(); };
  }, [compact]);
  const showChart = useCallback((): void => {
    setChartOpen(true);
    workspaceRef.current?.querySelector<HTMLElement>("#sounding-chart-tab")?.focus({ preventScroll: true });
  }, []);
  useEffect(() => useSoundingStore.subscribe((state, previous) => {
    // A close may also change the active profile. Keep the list open for that case.
    if (state.open === previous.open || state.open.length < previous.open.length || state.activeId === null) return;
    showChart();
  }), [showChart]);
  const view = compact && chartOpen ? "chart" : controls ? "controls" : "sources";
  const select = (next: View): void => {
    setChartOpen(next === "chart");
    if (next !== "chart") useSoundingStore.setState({ controlsTab: next === "controls" });
  };
  const hide = (): void => { useSoundingStore.setState({ sidebarOpen: false }); requestAnimationFrame(() => { showRef.current?.focus(); }); };
  const focusPanel = (showControls: boolean): void => {
    requestAnimationFrame(() => {
      document.getElementById(showControls ? "sounding-controls" : `sounding-source-${useSoundingStore.getState().source}`)?.focus();
    });
  };
  const chooseSource = (): void => { select("sources"); focusPanel(false); };
  const show = (): void => { useSoundingStore.setState({ sidebarOpen: true }); focusPanel(controls); };
  const sideVisible = compact ? !chartOpen : sidebarOpen;
  const tabs = <ViewTabs compact={compact} view={view} select={select} />;
  return (
    <div ref={workspaceRef} tabIndex={-1} className={styles.workspace} data-testid="sounding-workspace">
      <VisuallyHidden role="heading" aria-level={1}>Soundings</VisuallyHidden>
      <CompactSounding value={compact}>
        <div className={styles.layout} data-sidebar-open={sideVisible} data-sounding-layout={compact ? "compact" : "split"}>
          {compact ? tabs : null}
          <Surface as="aside" className={styles.side} id="sounding-sources" aria-label="Soundings sidebar"
            data-motion="disclosure" inert={!sideVisible} hidden={!sideVisible}>
            {compact ? null : <header className={styles.sideHeader}>
              {tabs}
              <IconAction icon={ArrowLineLeftIcon} size="sm" label={controls ? "Hide controls" : "Hide sources"}
                onClick={hide} aria-expanded={true} aria-controls="sounding-sources" />
            </header>}
            <div className={styles.sidePanels}>
              <div className={cx(styles.sideContent, styles.sourceContent)} id="sounding-sources-panel" role="tabpanel"
                aria-labelledby="sounding-sources-tab" data-motion="disclosure" hidden={controls} inert={controls}>
                <SourcePanel />
                <OpenSoundings onSelect={showChart} />
              </div>
              <div ref={setControlsTarget} className={cx(styles.sideContent, styles.controlsSlot)} id="sounding-controls" role="tabpanel"
                aria-labelledby="sounding-controls-tab" tabIndex={0} data-motion="disclosure" hidden={!controls} inert={!controls}>
                {active === null ? <section className={styles.controlsGuide} aria-label="Sounding quick start">
                  <div><h2>Start with a Sounding</h2><p>Open an observed, model or ERA5 sounding, or import a file.</p></div>
                  <Action tone="accent" onClick={chooseSource}><CellTowerIcon className="icon-sm" />Choose a Source</Action>
                  <ol className={styles.guideSteps}>
                    <li><strong>Inspect a Level</strong><p>Tap or hover over either chart to link a level. Focus a chart and use ↑ / ↓ to move between levels.</p></li>
                    <li><strong>Edit Your Profile</strong><p>Choose Edit profile, then drag a point or select a level. Compare Original / New values and use Undo history to step back.</p></li>
                    <li><strong>Arrange and Export</strong><p>Fit width or Fit all to resize. Use Chart Panels for diagnostics or all four height charts, then {canCopyPng ? "Copy or Export PNG" : "Export PNG"}.</p></li>
                  </ol>
                  <p className={styles.guideNote}>Your original data stays unchanged.</p>
                </section> : null}
              </div>
            </div>
            <SoundingRecoveryStatus />
          </Surface>
          <SoundingViewer sidebarOpen={sidebarOpen} onShow={compact ? chooseSource : show} showRef={showRef}
            controlsTarget={controlsTarget} controls={controls} chart={compact ? chartOpen ? "visible" : "hidden" : "split"} />
        </div>
      </CompactSounding>
      {pending === undefined ? null : <DiscardSoundingChanges key={pending.kind === "open" ? `open:${pending.summary.soundingId}` : `close:${pending.id}`} fallback={workspaceRef} />}
    </div>
  );
}
