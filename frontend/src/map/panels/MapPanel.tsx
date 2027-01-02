// One map panel (REQUEST §14): its container and runtime, the data it draws,
// and its chip, scale and cursor value. With two or four panels the chip opens
// the parameter picker for that panel.

import { CaretDownIcon } from "@phosphor-icons/react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { failureOf } from "../../lib/backend/errors";
import { PanelFeedback } from "./PanelFeedback";
import { Surface } from "../../ui/Surface";
import { useGraphicsStore } from "../../stores/graphicsStore";
import { useAppStore } from "../../stores/appStore";
import { useBoxSoundingStore } from "../../stores/boxSoundingStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { boxBetween, wrapLongitude } from "../box/boxGeometry";
import { satelliteTitle } from "../../types/satellite";
import { mapProjection, panelLayers, panelWeather, useMapStore, type PanelLayout } from "../../stores/mapStore";
import { RadarScale } from "../../features/tracking/RadarScale";
import { useMapCatalog, usePanelRadar } from "../mapQueries";
import { compactUtc, forecastLabel, formatUtc } from "../../features/sounding/soundingTime";
import { useForecastContext } from "../../features/forecast/useForecast";
import { ParameterPicker } from "../../features/toolbar/ParameterPicker";
import { Popover } from "../../components/Popover";
import pickerStyles from "../../features/toolbar/ForecastControls.module.css";
import { ModelLayerButton, ParameterScale } from "../controls/ParameterScale";
import { FieldTooltip } from "../hover/FieldTooltip";
import { RadarTooltip } from "../hover/RadarTooltip";
import { WeatherAlertPopup } from "../controls/WeatherAlertPopup";
import type { PanelField } from "../panelField";
import { usePanelScene } from "../panelScene";
import { MapRuntime } from "../runtime/MapRuntime";
import { registerSoundingMapContext } from "../runtime/soundingLocator";
import styles from "./MapPanel.module.css";

export const MAP_HINT_ID = "map-keyboard-hint";

/** Keep progress available to assistive technology without changing the title height. */
function fieldStatus(field: PanelField): { description?: string; busy?: boolean; problem?: string } {
  switch (field.blocked) {
    case "hidden":
      return { description: "Model field off" };
    case "no-catalog":
      return field.catalog.isError ? { problem: "Map products could not be loaded" } : { description: "Loading map products", busy: true };
    case "loading-models":
      return { description: "Loading the forecast models", busy: true };
    case "other-model":
      return { problem: "Map fields are not available for this model" };
    case "comparison-unavailable":
      return { problem: field.comparison?.target == null ? "Comparison run unavailable" : "Frame unavailable at this valid time" };
    case "checking-run":
      return { description: "Checking run availability", busy: true };
  }
  const { comparison, request, frame } = field;
  const wanted = request?.forecastHour ?? comparison?.target?.forecastHour ?? 0;
  if (frame.isError) {
    if (comparison !== null && failureOf(frame.error)?.code === "FIELD_UNAVAILABLE") return { problem: "Frame unavailable at this valid time" };
    return { problem: `${forecastLabel(wanted)} could not be loaded` };
  }
  return frame.data?.forecastHour === wanted ? {} : { description: `Loading ${forecastLabel(wanted)}`, busy: true };
}

function PanelNumber({ panel }: { panel: number }): ReactNode {
  return <span aria-hidden="true" className={cx(styles.number, "tabular")}>{String(panel + 1).padStart(2, "0")}</span>;
}

function PanelChip({ panel, field }: { panel: number; field: PanelField }): ReactNode {
  const active = useMapStore((state) => state.activePanel === panel);
  const context = useForecastContext();
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const comparison = field.comparison;
  const { product, variant } = field;
  const name = product?.label ?? comparison?.product ?? "Model field";
  const variantLabel = variant === null ? "" : ` · ${variant.label}`;
  const title = (name.length > 23 || variant !== null ? product?.shortLabel ?? name : name) + variantLabel;
  const target = comparison?.target;
  const run = target == null ? null : `Run ${compactUtc(target.runTime)} · ${forecastLabel(target.forecastHour)}`;
  const { description, busy, problem } = fieldStatus(field);
  const products = comparison === null ? field.catalog.data?.products : field.selectableProducts;
  const canPick = comparison === null ? products !== undefined && context?.fieldsAvailable === true : field.selectableProducts.length > 0;
  return (
    <>
      <Surface elevation="chrome" className={styles.heading} role="group" aria-label={`Panel ${String(panel + 1)} controls`}>
        <button type="button" className={styles.chip} aria-pressed={active}
          aria-label={`Panel ${String(panel + 1)}: ${name}${variantLabel}. Choose parameter.`}
          title={name + variantLabel} aria-busy={busy}
          aria-description={[run, description, problem].filter(Boolean).join(". ") || undefined}
          aria-haspopup="dialog" aria-expanded={anchor !== null && canPick} disabled={!canPick}
          data-testid={`panel-chip-${String(panel + 1)}`}
          onClick={(event) => {
            useMapStore.getState().setActivePanel(panel);
            setAnchor(anchor === null ? event.currentTarget : null);
          }}>
          <PanelNumber panel={panel} />
          <span className={styles.copy}>
            <span className={styles.product}>{title}</span>
            {run === null ? null : <span className={cx(styles.status, "tabular")}>{run}</span>}
            {problem !== undefined ? <span className={styles.status}>{problem}</span> : null}
          </span>
          <CaretDownIcon className={styles.caret} aria-hidden="true" />
        </button>
        {field.product !== null && (comparison !== null || context?.fieldsAvailable === true)
          ? <ModelLayerButton panel={panel} field={field} className={styles.layerToggle} hintSide="right" /> : null}
      </Surface>
      <Popover id={`panel-${String(panel)}-parameters`} open={anchor !== null && canPick} movable unframed anchor={anchor} onClose={() => { setAnchor(null); }} role="dialog" label="Parameters" initialFocus="first" align="start" width="content" className={pickerStyles.parameterPicker}>
        {products === undefined ? null : <ParameterPicker model={field.catalog.data?.fieldModel ?? context?.model.key ?? ""} panel={panel} products={products}
          selected={comparison?.product ?? field.variant?.key ?? field.product?.key ?? null} anchor={anchor} onClose={() => { setAnchor(null); }} />}
      </Popover>
    </>
  );
}

export interface MapPanelProps {
  panel: number;
  layout: PanelLayout;
  mapTools?: ReactNode;
  /** Panel 0 hands its runtime up, for the map toolbar's actions. */
  onRuntime?: ((runtime: MapRuntime | null) => void) | undefined;
}

function LivePanelChip({ panel }: { panel: number }): ReactNode {
  const active = useMapStore((state) => state.activePanel === panel);
  const radarVisible = useMapStore((state) => panelLayers(state, panel).radar.visible);
  const satelliteVisible = useMapStore((state) => panelLayers(state, panel).satellite.visible);
  const options = useMapStore((state) => panelWeather(state, panel));
  const radar = usePanelRadar(panel);
  const catalog = useMapCatalog().data;
  const products = options.radarScope === "site" ? catalog?.siteProducts : catalog?.radarProducts;
  const product = products?.find((item) => item.key === radar.product) ?? products?.[0];
  const title = radarVisible ? product?.label ?? "Radar" : satelliteVisible ? satelliteTitle(options.satelliteChannel) : "Live layers";
  return (
    <Surface elevation="chrome" className={styles.heading}>
      <button type="button" className={styles.chip} aria-pressed={active} title={title}
        aria-label={`Panel ${String(panel + 1)}: ${title}. Select panel.`} data-testid={`panel-chip-${String(panel + 1)}`}
        onClick={() => { useMapStore.getState().setActivePanel(panel); }}>
        <PanelNumber panel={panel} />
        <span className={styles.product}>{title}</span>
      </button>
    </Surface>
  );
}

export function MapPanel({ panel, layout, onRuntime, mapTools }: MapPanelProps): ReactNode {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [runtime, setRuntime] = useState<MapRuntime | null>(null);
  const isMap = useAppStore((state) => state.activeWorkspace === "map");
  const isLive = useAppStore((state) => state.activeWorkspace === "live");
  const live = useMapStore((state) => state.view === "live");
  const active = useMapStore((state) => state.activePanel === panel);
  const projection = useMapStore(mapProjection);
  const field = usePanelScene(runtime, panel);
  const context = useForecastContext();
  const rendererError = useGraphicsStore((state) => state.panelErrors[panel]);
  const fieldVisible = useMapStore((state) => panelLayers(state, panel)["model-field"].visible);
  const basemapVisible = useMapStore((state) => panelLayers(state, panel).basemap.visible);
  const label = context?.model.label;
  const model = field.request?.model, productKey = field.request?.product;
  const runTime = field.request?.runTime, forecastHour = field.request?.forecastHour;
  const product = field.product, frame = field.frame.data;
  const locatorContext = useMemo(() => {
    if (runtime?.map == null || rendererError !== undefined || !basemapVisible) return null;
    if (!fieldVisible) return { panel, request: null, product: null, model: null, frame: null };
    if (label === undefined || model === undefined || productKey === undefined || runTime === undefined
      || forecastHour === undefined || product === null || frame === undefined || frame.product !== productKey
      || frame.runTime !== runTime || frame.forecastHour !== forecastHour) return null;
    return { panel, request: { model, product: productKey, runTime, forecastHour }, product, model: label,
      frame: { runTime: frame.runTime, forecastHour: frame.forecastHour, validTime: frame.validTime, attribution: frame.attribution } };
  }, [runtime, rendererError, basemapVisible, fieldVisible, panel, label, model, productKey, runTime, forecastHour, product, frame]);
  useEffect(() => locatorContext === null ? undefined : registerSoundingMapContext(locatorContext), [locatorContext]);

  useEffect(() => {
    const container = containerRef.current;
    if (container === null) {
      return;
    }
    let cancelled = false;
    let created: MapRuntime | undefined;
    const mount = (): void => {
      if (cancelled) return;
      created = new MapRuntime(container, panel);
      setRuntime(created);
      onRuntime?.(created);
    };
    // Let superseded layouts and StrictMode's effect replay cancel before allocating extra WebGL contexts.
    if (panel === 0) mount();
    else queueMicrotask(mount);
    return () => {
      cancelled = true;
      created?.dispose();
      onRuntime?.(null);
    };
  }, [panel, onRuntime, projection]);

  return (
    <div
      className={styles.panel}
      data-active={layout > 1 && active}
      data-panel={panel + 1}
      data-testid={`map-panel-${String(panel + 1)}`}
    >
      <div
        ref={containerRef}
        className={styles.map}
        aria-describedby={MAP_HINT_ID}
        data-testid={panel === 0 ? "map" : undefined}
        onKeyDown={(event) => {
          if (event.repeat || !isMap || live || event.target instanceof HTMLElement && event.target.tagName !== "CANVAS") return;
          const drawing = useForecastDrawingStore.getState();
          if (drawing.enabled && event.key === "Escape") {
            if (drawing.mode !== "idle" || drawing.editTool === "move") { event.preventDefault(); drawing.cancel(); }
            return;
          }
          if (event.key !== "Enter") return;
          const center = runtime?.map?.getCenter();
          if (center === undefined) return;
          event.preventDefault();
          if (drawing.enabled) {
            if (drawing.mode === "draw") {
              const { lng, lat } = center.wrap();
              drawing.addVertex([lng, lat]);
            }
            return;
          }
          const lng = wrapLongitude(center.lng), lat = center.lat;
          if (useBoxSoundingStore.getState().mode === "box") {
            useBoxSoundingStore.getState().commit(boxBetween([lng - 0.025, lat - 0.025], [lng + 0.025, lat + 0.025]));
            return;
          }
          useAppStore.getState().selectPoint({ latitude: lat, longitude: lng });
        }}
        onFocus={() => {
          // Clicking or tabbing into a panel makes it the one the layer panel edits.
          useMapStore.getState().setActivePanel(panel);
        }}
      />
      {layout > 1 && ((isMap && !live) || (isLive && live)) ? <div className={styles.headingStack} data-motion="fade">
        {live ? <LivePanelChip panel={panel} /> : <PanelChip panel={panel} field={field} />}
        {mapTools}
      </div> : null}
      {isMap && !live ? <>
        <ParameterScale panel={panel} layout={layout} field={field} />
        <FieldTooltip panel={panel} field={field} />
      </> : null}
      {isLive && live ? <>
        {field.retainedSatelliteTime && rendererError === undefined && field.issues.length === 0 ?
          <Surface className={styles.notice} role="status" aria-label="GOES scan">
            <div className={styles.panelName}>Updating GOES. Showing {formatUtc(field.retainedSatelliteTime)}.</div>
          </Surface> : null}
        <RadarScale panel={panel} />
        <RadarTooltip panel={panel} />
        <WeatherAlertPopup panel={panel} alerts={field.alerts} />
      </> : null}
      {isMap || isLive ? <PanelFeedback panel={panel} layout={layout} stopped={rendererError !== undefined} issues={field.issues} /> : null}
    </div>
  );
}
