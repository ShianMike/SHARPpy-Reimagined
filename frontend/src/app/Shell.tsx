import { lazy, Suspense, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { DotsSixIcon, StackIcon, MapPinIcon, ArrowsOutIcon, ArrowsInIcon, XIcon } from "@phosphor-icons/react";
import { Popover } from "../components/Popover";
import { VisuallyHidden } from "../components/VisuallyHidden";
import { useBackendClient, useBackendHealth } from "../lib/backend/BackendProvider";
import { ReducedRenderingView } from "../features/fallback/ReducedRenderingView";
import { Inspector } from "../features/inspector/Inspector";
import { InspectorHeader } from "../features/inspector/InspectorHeader";
import { BoxInspector } from "../features/inspector/BoxInspector";
import { useBoxSoundingStore } from "../stores/boxSoundingStore";
import { useForecastDrawingStore } from "../stores/forecastDrawingStore";
import { NavigationRail } from "../features/rail/NavigationRail";
import { GitHubStarNotice } from "../features/github/GitHubStarNotice";
import { UpdateNotice } from "../features/settings/UpdateNotice";
import { WhatsNew } from "../features/settings/WhatsNew";
import { TimelineRegion } from "../features/timeline/TimelineRegion";
import { LiveTimeline } from "../features/tracking/LiveTimeline";
import { useTheme, useUiStore } from "../stores/uiStore";
import { Action, IconAction } from "../ui/Controls";
import { WeatherTrace } from "../ui/WeatherTrace";
import { Notice } from "../components/Notice";
import { Surface } from "../ui/Surface";
import { Toolbar } from "../features/toolbar/Toolbar";
import { useAppStore } from "../stores/appStore";
import { useGraphicsStore } from "../stores/graphicsStore";
import { useForecastStore } from "../stores/forecastStore";
import { stationIndex } from "../stations/stationIndex";
import { useStationCatalog } from "../stations/stationQueries";
import { MapOverlaySlotsProvider, useSlotElements } from "./MapOverlaySlots";
import { LiquidGlassHost } from "../lib/liquidGlass/LiquidGlassHost";
import { useGlobalShortcuts } from "./shortcuts";
import { useFullscreen } from "./useFullscreen";
import { workspaceDefinition, type WorkspaceDefinition } from "./workspaces";
import styles from "./Shell.module.css";
import pickerStyles from "../features/toolbar/ForecastControls.module.css";

const WeatherMap = lazy(() => import("../map/WeatherMap"));
const SettingsView = lazy(() => import("../features/settings/SettingsView").then((module) => ({ default: module.SettingsView })));
const SoundingWorkspace = lazy(() => import("../features/sounding/SoundingWorkspace").then((module) => ({ default: module.SoundingWorkspace })));
const OperationsWorkspace = lazy(() => import("../features/operations/OperationsWorkspace").then((module) => ({ default: module.OperationsWorkspace })));
const LogsWorkspace = lazy(() => import("../features/operations/LogsWorkspace").then((module) => ({ default: module.LogsWorkspace })));

function useCatalogueEffects(): string {
  const stations = useStationCatalog().data?.stations;
  useEffect(() => {
    if (stations !== undefined) {
      const index = stationIndex(stations);
      useAppStore.getState().reconcilePendingSelection((id) => index.has(id));
    }
  }, [stations]);
  return stations === undefined ? "" : `${String(stations.length)} stations loaded`;
}

function WorkspaceView({ workspace }: { workspace: WorkspaceDefinition }): ReactNode {
  switch (workspace.id) {
    case "map": return null;
    case "live": return null;
    case "overview": return <OperationsWorkspace />;
    case "status": return <LogsWorkspace />;
    case "sounding": return <SoundingWorkspace />;
    case "settings": return <SettingsView />;
  }
}

export function Shell(): ReactNode {
  const whatsNewOpen = useUiStore((state) => state.whatsNewOpen);
  useGlobalShortcuts();
  const { fullscreen, busy: fullscreenBusy, error: fullscreenError, toggle: toggleFullscreen, dismissError: dismissFullscreenError } = useFullscreen();
  useTheme();
  useBackendHealth();
  const workspace = workspaceDefinition(useAppStore((state) => state.activeWorkspace));
  const mode = useGraphicsStore((state) => state.effective.mode);
  const renderer = useGraphicsStore((state) => state.renderer);
  const hasSelection = useAppStore((state) => state.selectedStationId !== null || (state.activeWorkspace !== "live" && state.selectedPoint !== null));
  const boxMode = useBoxSoundingStore((state) => state.mode === "box");
  const [sideTab, setSideTab] = useState<"point" | "layers">("point");
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [layersAnchor, setLayersAnchor] = useState<HTMLButtonElement | null>(null);
  const [radarScanTarget, attachRadarScans] = useState<HTMLDivElement | null>(null);
  const toggleDetails = (tab: "point" | "layers"): void => {
    setSideTab(tab); setDetailsOpen(!(detailsOpen && sideTab === tab));
  };
  const detailTools = useRef<HTMLDivElement>(null);
  const closeDetails = (): void => {
    detailTools.current?.querySelector<HTMLButtonElement>(`[aria-label="${sideTab === "layers" || isLive ? "Layers" : "Point details"}"]`)?.focus();
    setDetailsOpen(false);
  };
  const { slots, attachLeft, attachCentre, attachTimelineFeedback, attachRightEnd } = useSlotElements();
  const liveText = useCatalogueEffects();
  const isLive = workspace.id === "live";
  const isMap = workspace.id === "map" || isLive;
  const drawing = useForecastDrawingStore((state) => state.enabled) && workspace.id === "map";
  const drawingProduct = useForecastDrawingStore((state) => state.product);
  const backend = useBackendClient();
  const pointDetailsOpen = detailsOpen && sideTab === "point" && !drawing && (!isLive || hasSelection);
  useEffect(() => {
    if (drawing) void useForecastDrawingStore.getState().restore(backend);
  }, [drawing, drawingProduct, backend]);
  const shell = useRef<HTMLDivElement>(null);
  const timelineDock = useRef<HTMLDivElement>(null);
  const mapSurfaceRef = useRef<HTMLElement>(null);
  const sidePanelRef = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const root = shell.current;
    const header = detailTools.current?.closest("header");
    const timeline = timelineDock.current;
    const surface = mapSurfaceRef.current;
    const panel = pointDetailsOpen ? sidePanelRef.current : null;
    if (!isMap || !root || !header || !timeline || !surface) return;

    // The time controls wrap at different widths for live and forecast maps.
    const update = (): void => {
      const top = header.offsetHeight;
      const bottom = timeline.offsetHeight;
      const point = panel ? panel.offsetTop + panel.offsetHeight : null;
      root.style.setProperty("--map-controls-h", `${String(top)}px`);
      root.style.setProperty("--map-dock-h", `${String(bottom)}px`);
      if (point !== null) surface.style.setProperty("--point-scale-top", `calc(${String(point)}px + var(--space-3))`);
    };
    update();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(update);
    observer?.observe(header);
    observer?.observe(timeline);
    if (panel) observer?.observe(panel);
    return () => {
      observer?.disconnect();
      root.style.removeProperty("--map-controls-h");
      root.style.removeProperty("--map-dock-h");
      surface.style.removeProperty("--point-scale-top");
    };
  }, [isMap, isLive, pointDetailsOpen]);
  const [panelWorkspace, setPanelWorkspace] = useState<WorkspaceDefinition | null>(isMap ? null : workspace);
  const workspacePanel = useRef<HTMLElement>(null);
  if (!isMap && panelWorkspace?.id !== workspace.id) setPanelWorkspace(workspace);
  useLayoutEffect(() => {
    if (!isMap || panelWorkspace === null) return;
    let closing = true;
    const element = workspacePanel.current;
    const animations = element !== null && typeof element.getAnimations === "function" ? element.getAnimations() : [];
    void Promise.allSettled(animations.map((animation) => animation.finished)).then(() => {
      if (closing) setPanelWorkspace(null);
    });
    return () => { closing = false; };
  }, [isMap, panelWorkspace]);
  useEffect(() => { if (workspace.id !== "map") useForecastStore.getState().setPlaying(false); }, [workspace.id]);
  useEffect(() => useAppStore.subscribe(
    (state) => ({ selection: state.selectedPoint ?? state.selectedStationId, seq: state.selectionSeq }),
    ({ selection }) => { setDetailsOpen(selection !== null); if (selection !== null) setSideTab("point"); },
    { equalityFn: (a, b) => a.selection === b.selection && a.seq === b.seq },
  ), []);
  useEffect(() => useBoxSoundingStore.subscribe((state) => state.mode, (mode) => {
    if (mode === "box") { setDetailsOpen(true); setSideTab("point"); }
  }), []);
  return (
    <MapOverlaySlotsProvider slots={slots}>
      <div ref={shell} className={styles.shell} data-live={isLive}>
        <Toolbar className={styles.toolbar} isMap={isMap} live={isLive} radarScansRef={attachRadarScans}>
          <div ref={detailTools} className={styles.detailTools} role="group" aria-label="Map detail views" hidden={!isMap}>
            <IconAction ref={setLayersAnchor} icon={StackIcon} label="Layers" hintSide="bottom-end" aria-haspopup="dialog" aria-expanded={detailsOpen && sideTab === "layers"} aria-controls="map-layers-popup"
              onClick={() => { toggleDetails("layers"); }} />
            {isLive || drawing ? null : <IconAction icon={MapPinIcon} label="Point details" hintSide="bottom-end" aria-expanded={pointDetailsOpen} aria-controls="map-details"
              onClick={() => { toggleDetails("point"); }} />}
            <IconAction icon={fullscreen ? ArrowsInIcon : ArrowsOutIcon} label={fullscreenError || (fullscreen ? "Exit fullscreen" : "Enter fullscreen")} hintSide="bottom-end"
              aria-pressed={fullscreen} aria-keyshortcuts="F11" disabled={fullscreenBusy} onClick={() => { void toggleFullscreen(); }} />
          </div>
        </Toolbar>
        <div className={styles.leftDock} data-point-open={isMap && pointDetailsOpen} data-map-view={isMap || undefined}>
          <NavigationRail className={styles.rail} />
          <div ref={attachLeft} className={styles.mapTools} data-motion="fade" inert={!isMap} hidden={!isMap} />
        </div>
        <main className={styles.main}>
          <section ref={mapSurfaceRef} className={styles.mapSurface} aria-label={isLive ? "Live tracking map" : "Model map"} inert={!isMap}>
            {mode === "full" && renderer !== "failed"
              ? <Suspense fallback={null}><WeatherMap /></Suspense>
              : <ReducedRenderingView />}
            {mode === "full" && renderer === "pending" ? <Surface className={styles.mapLoading} data-feedback="loading" role="status" aria-label="Loading map" data-motion="enter" hidden={!isMap}>
              <WeatherTrace />
              <div><h2>Loading map</h2><p>Preparing your weather workspace…</p></div>
            </Surface> : null}
          </section>
          <LiquidGlassHost />
          <div className={styles.viewer} data-motion="fade" inert={!isMap} hidden={!isMap}>
            <div className={styles.overlay} data-testid="map-overlay">
              <div ref={attachCentre} className={styles.centre} />
            </div>
            <Surface ref={sidePanelRef} as="aside" id="map-details" className={styles.sidePanel} data-motion="panel" aria-label="Map details" inert={!pointDetailsOpen} hidden={!pointDetailsOpen}
              onKeyDown={(event) => { if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); closeDetails(); } }}>
              <div className={styles.point} data-motion="fade">
                {boxMode && workspace.id === "map" ? <BoxInspector onClose={closeDetails} /> : hasSelection ? <Inspector onClose={closeDetails} /> : <>
                  <InspectorHeader icon={MapPinIcon} title={isLive ? "Explore Live Weather" : "Explore a Forecast Point"} onClose={closeDetails} />
                  <p className={styles.pointHint}>{isLive ? "Choose a station to open its sounding." : "Choose a location on the map to see its weather values and open a sounding."}</p>
                </>}
              </div>
            </Surface>
            <Popover id="map-layers-popup" open={isMap && detailsOpen && sideTab === "layers"} anchor={layersAnchor} role="dialog" label="Layers"
              initialFocus="first" movable width="content" className={styles.layersPopup} onClose={() => { setDetailsOpen(false); }}>
              <header className={pickerStyles.dialogHeader} data-popover-drag>
                <IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move aria-description="Drag to move. Arrow keys move the popup; Home centers it on the screen." />
                <h2>Layers</h2><IconAction icon={XIcon} size="sm" label="Close layers" onClick={closeDetails} />
              </header>
              <div ref={attachRightEnd} className={styles.rightEnd} />
            </Popover>
            <div ref={timelineDock} className={styles.timelineDock}>
              <div ref={attachTimelineFeedback} className={styles.timelineFeedback} />
              {isLive ? <LiveTimeline className={styles.timeline} scanTarget={radarScanTarget} /> : <TimelineRegion className={styles.timeline} />}
            </div>
          </div>
          {panelWorkspace === null ? null : <Surface key={panelWorkspace.id} ref={workspacePanel} as="section" className={styles.workspace} data-motion="panel" data-workspace={panelWorkspace.id} data-testid="workspace-panel" aria-label={panelWorkspace.label} inert={isMap} aria-hidden={isMap} hidden={isMap}>
            <Suspense fallback={<div className={styles.workspaceLoading} role="status"><WeatherTrace /><span>Loading {panelWorkspace.label}…</span></div>}>
              <WorkspaceView workspace={panelWorkspace} />
            </Suspense>
          </Surface>}
        </main>
        <div className={styles.updateNotice}>
          {fullscreenError === "" ? null : <Notice tone="warning" surface="floating" role="alert" icon={ArrowsOutIcon} title="Fullscreen unavailable"
            message={fullscreenError} actions={<><Action onClick={dismissFullscreenError}>Dismiss</Action>
              <Action tone="accent" disabled={fullscreenBusy} onClick={() => { void toggleFullscreen(); }}>Try fullscreen again</Action></>} />}
          <UpdateNotice />
          <GitHubStarNotice mapDetailsOpen={isMap && pointDetailsOpen} />
        </div>
        {whatsNewOpen ? <WhatsNew /> : null}
        <VisuallyHidden role="status" aria-live="polite" data-testid={liveText === "" ? undefined : "catalogue-announcement"}>{liveText}</VisuallyHidden>
      </div>
    </MapOverlaySlotsProvider>
  );
}
