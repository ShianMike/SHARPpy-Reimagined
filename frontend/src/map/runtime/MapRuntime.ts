// One panel's MapLibre map, renderer health and deck.gl overlay. Panel 0 owns
// basemap notices and the camera snapshot; cameraLink synchronizes the panels.

import "./maplibreWorker";
import * as maplibregl from "maplibre-gl";
import type { MapLibreOverlay } from "@deck.gl/maplibre";
import { useGraphicsStore } from "../../stores/graphicsStore";
import { mapProjection, panelLayers, useMapStore, type FocusRequest } from "../../stores/mapStore";
import type { Station } from "../../types/contracts";
import { documentTokenReader, readCameraDurationMs, readCanvasTokens, type CanvasTokens } from "../canvasTokens";
import { applyBasemapLabels, prepareBasemap, updateCountryLabelZoom } from "../basemap/basemapLayers";
import { basemapStyle } from "../basemap/basemapStyle";
import { clearRemovedMarker, useHoverStore } from "../hover/hoverStore";
import { LAYER_REGISTRY } from "../layers/descriptors";
import { applyStyleLayers, type SceneData } from "../layers/registry";
import { useMapNoticeStore } from "../notices/mapNoticeStore";
import { CAMERA_SNAPSHOT_DEBOUNCE_MS, CONUS_BOUNDS, FOCUS_ZOOM, isValidCamera, type RegionBounds } from "./camera";
import { linkCamera, refreshCameraDensity } from "./cameraLink";
import { mapOptions, panelPixelRatio } from "./mapOptions";
import { createPanelOverlay, wireMapEvents, wireOverlayEvents, type RuntimeEventTarget } from "./runtimeEvents";
import { createRuntimeWatch, subscribeToStores } from "./runtimeWiring";
import type { StartupWatch } from "./startupWatch";
import { StationScene } from "./stationScene";
import { wrapLongitude } from "../box/boxGeometry";
import { wireMapDrawingTools } from "../forecastDrawing/forecastDrawingRuntime";
type E2eModule = typeof import("./e2eHooks");
type E2eTarget = import("./e2eHooks").E2eTarget; // type-only: the module loads in fixture builds alone

const messageOf = (error: unknown): string => (error instanceof Error ? error.message : String(error));
export class MapRuntime implements RuntimeEventTarget {
  private disposed = false;
  /** Read by the fixture-only probe, as are scene, container, and errors. */
  map: maplibregl.Map | null = null;
  private overlay: MapLibreOverlay | null = null;
  scene: StationScene | null = null;
  readonly watch: StartupWatch;
  readonly primary: boolean;
  private tokens: CanvasTokens | null = null;
  private styleReady = false;
  private appliedStyle = "";
  overlayReady = false;
  dragging = false;
  private snapshotTimer: ReturnType<typeof setTimeout> | null = null;
  private e2e: E2eModule | null = null;
  private probe: E2eTarget | null = null;
  readonly errors: string[] = [];
  private readonly unsubscribers: (() => void)[] = [];
  constructor(readonly container: HTMLElement, readonly panel = 0) {
    this.primary = panel === 0;
    useGraphicsStore.getState().beginRendererAttempt(panel);
    // Every new primary runtime starts pending, with no lost context and no notices.
    if (this.primary) useMapNoticeStore.getState().reset();
    this.watch = createRuntimeWatch(panel);
    const profile = useGraphicsStore.getState().effective.profile;
    try {
      const read = documentTokenReader();
      const tokens = readCanvasTokens(read);
      this.tokens = tokens;
      const map = new maplibregl.Map({ ...mapOptions(container, tokens, profile), pixelRatio: this.pixelRatio() });
      this.map = map;
      map.keyboard.disableRotation();
      map.touchZoomRotate.disableRotation();
      wireMapEvents(map, this);
      map.on("resize", this.live(() => {
        if (this.styleReady) updateCountryLabelZoom(map);
      }));
      // The overlay snapshots this camera for picking before its first move event.
      this.initialView(map);
      // Right after construction: the stations never wait for the basemap.
      const overlay = createPanelOverlay(tokens, this.pixelRatio(), this);
      this.overlay = overlay;
      map.addControl(overlay);
      if (import.meta.env.MODE !== "fixture" && mapProjection(useMapStore.getState()) === "mercator") this.unsubscribers.push(wireOverlayEvents(map, overlay, this, tokens.lengths.pickingRadius));
      this.scene = new StationScene(overlay, tokens, read("--font-mono").trim(), panel, (shown) => { this.watch.layersSubmitted(shown); });
    } catch (error) {
      this.failConstruction(error);
      return;
    }
    this.unsubscribers.push(linkCamera(this.map, this.live(() => { this.moveEnded(); }), this.live(() => {
      const ratio = this.pixelRatio();
      // MapLibre tracks container resizes. setPixelRatio also resizes the canvas.
      if (this.map === null || this.map.getPixelRatio() === ratio) return;
      this.map.setPixelRatio(ratio);
      this.overlay?.setProps({ useDevicePixels: ratio });
    })));
    this.unsubscribers.push(wireMapDrawingTools(this.map, panel, this.live(() => { this.scene?.render(); })));
    this.subscribe();
    this.redraw();
    if (import.meta.env.MODE === "fixture" && this.primary) {
      void Promise.all([import("./e2eHooks"), import("./runtimeProbe")]).then(([hooks, probe]) => {
        if (!this.disposed) {
          this.e2e = hooks;
          this.probe = probe.createRuntimeProbe(() => this);
          hooks.install(this.probe);
        }
      });
    }
  }

  /** The catalogue's station array; kept by reference so deck.gl keeps its buffers. */
  setStations(stations: readonly Station[]): void {
    if (!this.disposed && this.scene?.setStations(stations) === true) {
      this.redraw();
    }
  }

  /** The field, overlays, domain, and places this panel draws. */
  setScene(patch: Partial<SceneData>): void {
    if (this.disposed || this.scene === null) return;
    const changed = this.scene.setData(patch);
    if (changed.some((key) => key === "spotterPositions" || key === "surfacePlots" || key === "reports")) {
      clearRemovedMarker(this.panel, patch);
    }
    if (changed.some((key) => key === "places" || key === "radarSites" || key === "surfacePlots" || key === "contours" || key === "selectedRadarSite")) {
      this.redraw();
    } else if (changed.some((key) => key !== "captureReady" && key !== "captureTime")) {
      this.scene.render();
    }
  }

  /** Zoom in (+1) or out (-1) by one level. */
  zoomBy(delta: 1 | -1): void {
    this.map?.zoomTo(this.map.getZoom() + delta, { duration: this.cameraDuration() });
  }

  fitRegion(bounds: RegionBounds): void {
    // A globe flight can produce NaN when returning to a region at the same center.
    const linear = mapProjection(useMapStore.getState()) === "globe";
    this.map?.fitBounds(bounds, { duration: this.cameraDuration(), linear });
  }

  dispose(): void {
    if (this.disposed) {
      return;
    }
    // A workspace or renderer change can rebuild the map before moveend's delay.
    this.saveSnapshot();
    // First: every callback this runtime registered becomes a no-op, so a context
    // loss that map.remove() causes, delivered after the next map exists, is ignored.
    this.disposed = true;
    this.watch.dispose();
    for (const unsubscribe of this.unsubscribers.splice(0)) {
      unsubscribe();
    }
    if (this.snapshotTimer !== null) {
      clearTimeout(this.snapshotTimer);
    }
    if (this.probe !== null) {
      this.e2e?.uninstall(this.probe);
    }
    useHoverStore.getState().clear();
    try {
      this.map?.remove();
    } catch (error) {
      console.warn("[map] the map could not be removed cleanly", error);
    }
  }

  live<T extends unknown[]>(handler: (...args: T) => void): (...args: T) => void {
    return (...args) => {
      if (!this.disposed) {
        handler(...args);
      }
    };
  }

  styleLoaded(): void {
    this.styleReady = true;
    this.appliedStyle = "";
    this.map?.setProjection({ type: mapProjection(useMapStore.getState()) });
    if (this.map !== null && import.meta.env.MODE !== "fixture") this.scene?.setWeatherBeforeId(prepareBasemap(this.map));
    this.applyStyleState();
  }

  moveEnded(): void {
    this.redraw();
    this.scheduleSnapshot();
  }

  runtimeError(message: string): void {
    console.warn(`[map] ${message}`);
    useMapNoticeStore.getState().addRuntimeError();
  }

  private pixelRatio(): number {
    const state = useMapStore.getState();
    return panelPixelRatio(useGraphicsStore.getState().effective.profile, state.panelLayout);
  }

  private failConstruction(error: unknown): void {
    const message = messageOf(error);
    console.warn(`[map] panel ${String(this.panel + 1)} could not be constructed:`, message);
    this.watch.dispose();
    try {
      this.map?.remove();
    } catch {
      // The constructor failed part-way; there is nothing more to release.
    }
    this.map = null;
    this.overlay = null;
    useGraphicsStore.getState().setRendererFailed("constructor", message, this.panel);
  }

  private initialView(map: maplibregl.Map): void {
    const saved = useMapStore.getState().cameraSnapshot;
    if (isValidCamera(saved)) {
      map.jumpTo({ center: saved.center, zoom: saved.zoom });
    } else {
      map.fitBounds(CONUS_BOUNDS, { animate: false });
    }
  }

  private subscribe(): void {
    let theme = document.documentElement.dataset.theme;
    const themeObserver = new MutationObserver(() => {
      const next = document.documentElement.dataset.theme;
      if (next === theme || this.map === null || this.tokens === null) return;
      theme = next;
      this.tokens = readCanvasTokens(documentTokenReader());
      this.styleReady = false;
      this.appliedStyle = "";
      this.scene?.setTokens(this.tokens);
      this.scene?.setWeatherBeforeId(undefined);
      this.map.setStyle(basemapStyle(this.tokens), { diff: false });
    });
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    this.unsubscribers.push(() => { themeObserver.disconnect(); });
    const applyPixelRatio = (): void => {
      if (this.map !== null) refreshCameraDensity(this.map);
    };
    this.unsubscribers.push(...subscribeToStores(this.panel, {
      selectionChanged: this.redraw.bind(this),
      layersChanged: (labelsChanged) => { this.applyStyleState(); if (labelsChanged) this.redraw(); else this.scene?.render(); },
      focus: this.focus.bind(this),
      profileChanged: () => { applyPixelRatio(); this.redraw(); },
      pixelRatioChanged: applyPixelRatio,
    }), useMapStore.subscribe((state) => state.panelLayout, applyPixelRatio));
  }

  private redraw(): void {
    if (!this.disposed && this.map !== null && this.scene !== null) {
      this.scene.updateLabels(this.map);
      this.scene.render();
    }
  }

  private applyStyleState(): void {
    if (this.disposed || !this.styleReady || this.map === null) return;
    const layers = panelLayers(useMapStore.getState(), this.panel);
    const sig = `${String(layers.basemap.visible)}:${String(layers.basemap.opacity)}:${String(layers.roads.visible)}:${String(layers.rivers.visible)}:${String(layers["place-labels"].visible)}`;
    if (sig === this.appliedStyle) return;
    this.appliedStyle = sig;
    applyStyleLayers(this.map, LAYER_REGISTRY, layers);
    applyBasemapLabels(this.map, layers["place-labels"], layers.rivers.visible);
  }

  private focus(request: FocusRequest): void {
    const station = request.position ?? this.scene?.station(request.stationId);
    if (this.disposed || !this.primary || this.map === null || station === undefined) {
      return;
    }
    const zoom = Math.max(this.map.getZoom(), FOCUS_ZOOM);
    this.map.flyTo({ center: [station.longitude, station.latitude], zoom, duration: this.cameraDuration() });
  }

  private cameraDuration(): number {
    return readCameraDurationMs(documentTokenReader());
  }

  private scheduleSnapshot(): void {
    if (!this.primary) return;
    if (this.snapshotTimer !== null) clearTimeout(this.snapshotTimer);
    this.snapshotTimer = setTimeout(() => {
      this.snapshotTimer = null;
      this.saveSnapshot();
    }, CAMERA_SNAPSHOT_DEBOUNCE_MS);
  }

  private saveSnapshot(): void {
    const map = this.map;
    if (this.primary && !this.disposed && map !== null) {
      const center = map.getCenter();
      useMapStore.getState().setCameraSnapshot({ center: [wrapLongitude(center.lng), center.lat], zoom: map.getZoom() });
    }
  }
}
