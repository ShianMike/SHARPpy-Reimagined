// One map panel (REQUEST §14): its container and runtime, the data it draws,
// and its chip, scale and cursor value. With two or four panels the chip opens
// the parameter picker for that panel.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { failureOf } from "../../lib/backend/errors";
import { Notice } from "../../components/Notice";
import { Action } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { useGraphicsStore } from "../../stores/graphicsStore";
import { useAppStore } from "../../stores/appStore";
import { useBoxSoundingStore } from "../../stores/boxSoundingStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { boxBetween, wrapLongitude } from "../box/boxGeometry";
import { mapProjection, panelLayers, panelWeather, useMapStore, type PanelLayout } from "../../stores/mapStore";
import { RadarScale } from "../../features/tracking/RadarScale";
import { useMapCatalog, usePanelRadar } from "../mapQueries";
import { compactUtc, forecastLabel } from "../../features/sounding/soundingTime";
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

/** The chip's status line for the panel's field. */
export function fieldStatus(field: PanelField): string | null {
  switch (field.blocked) {
    case "hidden":
      return "Model field off";
    case "no-catalog":
      return field.catalog.isError ? "Map products could not be loaded" : "Loading map products";
    case "loading-models":
      return "Loading the forecast models";
    case "other-model":
      return "Map fields are not available for this model";
    case "comparison-unavailable":
      return field.comparison?.target == null ? "Comparison run unavailable" : "Frame unavailable at this valid time";
    case "checking-run":
      return "Checking run availability";
    case null:
      break;
  }
  const { comparison, request } = field;
  const wanted = request?.forecastHour ?? comparison?.target?.forecastHour ?? 0;
  const shown = field.frame.data;
  if (field.frame.isError) {
    if (comparison !== null && failureOf(field.frame.error)?.code === "FIELD_UNAVAILABLE") return "Frame unavailable at this valid time";
    return `${forecastLabel(wanted)} could not be loaded`;
  }
  if (shown === undefined) {
    return `Loading ${forecastLabel(wanted)}`;
  }
  return shown.forecastHour === wanted ? null : `Loading ${forecastLabel(wanted)}`;
}

function PanelChip({ panel, layout, field, mapTools }: { panel: number; layout: PanelLayout; field: PanelField; mapTools: ReactNode }): ReactNode {
  const active = useMapStore((state) => state.activePanel === panel);
  const context = useForecastContext();
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  if (layout === 1) {
    return null;
  }
  const comparison = field.comparison;
  const name = field.product === null ? comparison?.product ?? "Model field"
    : field.variant === null ? field.product.label : `${field.product.shortLabel} · ${field.variant.label}`;
  const target = comparison?.target;
  const run = target == null ? null : `Run ${compactUtc(target.runTime)} · ${forecastLabel(target.forecastHour)}`;
  const status = fieldStatus(field);
  const products = comparison === null ? field.catalog.data?.products : field.selectableProducts;
  const canPick = comparison === null ? products !== undefined && context?.fieldsAvailable === true : field.selectableProducts.length > 0;
  const body = (
    <>
      <span className={styles.product}>{`${String(panel + 1)} • ${name}`}</span>
      {run === null ? null : <span className={cx(styles.status, "tabular")}>{run}</span>}
      {status === null ? null : <span className={cx(styles.status, "tabular")}>{status}</span>}
    </>
  );
  return (
    <>
      <div className={styles.headingStack} data-motion="fade">
        <div className={styles.heading} role="group" aria-label={`Panel ${String(panel + 1)} controls`}>
          <Surface elevation="chrome" className={styles.chipSurface}>
            <button
              type="button"
              className={styles.chip}
              aria-pressed={active}
              aria-label={`Panel ${String(panel + 1)}: ${name}. Choose parameter.`}
              aria-description={comparison === null ? undefined : [run, status].filter(Boolean).join(". ")}
              aria-haspopup="dialog"
              aria-expanded={anchor !== null && canPick}
              disabled={!canPick}
              data-testid={`panel-chip-${String(panel + 1)}`}
              onClick={(event) => {
                useMapStore.getState().setActivePanel(panel);
                setAnchor(anchor === null ? event.currentTarget : null);
              }}
            >
              {body}
            </button>
          </Surface>
          {field.product !== null && (comparison !== null || context?.fieldsAvailable === true)
            ? <Surface elevation="chrome" className={styles.toggleSurface}><ModelLayerButton panel={panel} field={field} className={styles.layerToggle} hintSide="right" /></Surface>
            : null}
        </div>
        {mapTools}
      </div>
      <Popover id={`panel-${String(panel)}-parameters`} open={anchor !== null && canPick} movable unframed anchor={anchor} onClose={() => { setAnchor(null); }} role="dialog" label="Parameters" initialFocus="first" align="start" width="content" className={pickerStyles.parameterPicker}>
        {products === undefined ? null : <ParameterPicker panel={panel} products={products}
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

function LivePanelChip({ panel, layout }: { panel: number; layout: PanelLayout }): ReactNode {
  const active = useMapStore((state) => state.activePanel === panel);
  const radarVisible = useMapStore((state) => panelLayers(state, panel).radar.visible);
  const satelliteVisible = useMapStore((state) => panelLayers(state, panel).satellite.visible);
  const options = useMapStore((state) => panelWeather(state, panel));
  const radar = usePanelRadar(panel);
  const catalog = useMapCatalog().data;
  const products = options.radarScope === "site" ? catalog?.siteProducts : catalog?.radarProducts;
  const product = products?.find((item) => item.key === radar.product) ?? products?.[0];
  const title = radarVisible ? product?.label ?? "Radar" : satelliteVisible ? `GOES ${options.satelliteChannel}` : "Live layers";
  if (layout === 1) return null;
  return <div className={styles.headingStack} data-motion="fade"><Surface elevation="chrome" className={styles.chipSurface}><button type="button" className={styles.chip} aria-pressed={active} aria-label={`Panel ${String(panel + 1)}: ${title}. Select panel.`} data-testid={`panel-chip-${String(panel + 1)}`} onClick={() => {
    useMapStore.getState().setActivePanel(panel);
  }}><span className={styles.product}>{String(panel + 1)} • {title}</span></button></Surface></div>;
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
    const created = new MapRuntime(container, panel);
    setRuntime(created);
    onRuntime?.(created);
    return () => {
      created.dispose();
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
      {isMap && !live ? <>
        <ParameterScale panel={panel} layout={layout} field={field} />
        <PanelChip panel={panel} layout={layout} field={field} mapTools={mapTools} />
        <FieldTooltip panel={panel} field={field} />
      </> : null}
      {isLive && live ? <>
        <RadarScale panel={panel} />
        <LivePanelChip panel={panel} layout={layout} />
        <RadarTooltip panel={panel} />
        <WeatherAlertPopup panel={panel} alerts={field.alerts} />
      </> : null}
      {rendererError === undefined ? null : <div className={styles.notice}>
        <Notice tone="danger" surface="floating" role="alert" title={`Panel ${String(panel + 1)} drawing stopped`}
          message="Reload maps to restore this panel."
          actions={<Action onClick={() => { useGraphicsStore.getState().retryMap(); }}>Reload maps</Action>} />
      </div>}
      {rendererError !== undefined || field.issues.length === 0 ? null : <div className={styles.notice}>
        <Notice tone="warning" surface="floating" role="alert" title={`Panel ${String(panel + 1)} · Missing layers`}
          message={field.issues.join(" ")} actions={<Action onClick={field.retry}>Retry layers</Action>} />
      </div>}
    </div>
  );
}
