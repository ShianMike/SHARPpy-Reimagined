// The viewer's zoom, layout, and sounding tools share one map toolbar.

import { ColumnsIcon, GitDiffIcon, GridFourIcon, MapPinIcon, MinusIcon, PlusIcon, RowsIcon, ScanIcon, SquareIcon, SelectionIcon, type Icon } from "@phosphor-icons/react";
import type { CSSProperties, ReactNode } from "react";
import { useForecastContext } from "../../features/forecast/useForecast";
import { Surface } from "../../ui/Surface";
import { IconAction } from "../../ui/Controls";
import { useAppStore } from "../../stores/appStore";
import { useMapStore, type PanelLayout } from "../../stores/mapStore";
import { useBoxSoundingStore } from "../../stores/boxSoundingStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { useForecastStore } from "../../stores/forecastStore";
import { ForecastDrawingTools } from "../forecastDrawing/ForecastDrawingTools";
import { usePanelField } from "../panelField";
import styles from "./MapToolbar.module.css";

export interface MapToolbarProps {
  inPanel?: boolean;
  feedbackTarget: HTMLElement | null;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onResetView: () => void;
  onLayoutChange: (layout: PanelLayout) => void;
}

const LAYOUTS: readonly { layout: PanelLayout; icon: Icon; label: string }[] = [
  { layout: 1, icon: SquareIcon, label: "One map" },
  { layout: 2, icon: ColumnsIcon, label: "Two synchronized panels" },
  { layout: 4, icon: GridFourIcon, label: "Four synchronized panels" },
];

function CompareRunsControls({ layout }: { layout: PanelLayout }): ReactNode {
  const panel = useMapStore((state) => state.activePanel);
  const comparison = useForecastStore((state) => state.runComparison);
  const setRunComparison = useForecastStore((state) => state.setRunComparison);
  const exporting = useForecastStore((state) => state.exporting);
  const context = useForecastContext();
  const field = usePanelField(panel);
  const primary = field.variant?.key ?? field.product?.key;
  const canCompare = context?.fieldsAvailable === true && primary !== undefined;
  const alternate = layout === 4 && comparison?.secondary === null
    ? field.selectableProducts.find(({ key, variants }) => key !== comparison.primary
      && !variants?.some((variant) => variant.key === comparison.primary))
    : undefined;
  return <>
    <IconAction icon={GitDiffIcon} label="Compare runs" hintSide="right"
      aria-pressed={comparison !== null} disabled={exporting || (comparison === null && !canCompare)}
      onClick={() => {
        if (comparison !== null) setRunComparison(null);
        else if (canCompare) setRunComparison({ primary, secondary: null }, context.hour);
      }} />
    {layout === 4 && comparison !== null ? <IconAction icon={RowsIcon} label="Compare two parameters" hintSide="right"
      aria-pressed={comparison.secondary !== null} disabled={exporting || (comparison.secondary === null && alternate === undefined)}
      onClick={() => {
        if (comparison.secondary !== null) setRunComparison({ ...comparison, secondary: null });
        else if (alternate !== undefined) setRunComparison({ ...comparison, secondary: alternate.key });
      }} /> : null}
  </>;
}

export function MapToolbar({ inPanel = false, feedbackTarget, onZoomIn, onZoomOut, onResetView, onLayoutChange }: MapToolbarProps): ReactNode {
  const current = useMapStore((state) => state.panelLayout);
  const live = useMapStore((state) => state.view === "live");
  const forecastMap = useAppStore((state) => state.activeWorkspace === "map");
  const mode = useBoxSoundingStore((state) => state.mode);
  const drawing = useForecastDrawingStore((state) => !live && forecastMap && state.enabled);
  return <Surface role="toolbar" aria-label="Map" aria-orientation="vertical" elevation="floating"
    className={styles.toolbar} data-in-panel={inPanel || undefined}>
    <div className={styles.zoom} role="group" aria-label="Map zoom">
      <IconAction icon={PlusIcon} label="Zoom in" hintSide="right" onClick={onZoomIn} />
      <IconAction icon={MinusIcon} label="Zoom out" hintSide="right" onClick={onZoomOut} />
      <IconAction icon={ScanIcon} label="Reset view" hintSide="right" onClick={onResetView} />
    </div>
    <div className={styles.views}>
      <div className={styles.layouts} role="group" aria-label="Map layout" data-selection-track="vertical"
          style={{ "--selection-index": LAYOUTS.findIndex(({ layout }) => layout === current) } as CSSProperties}>
        {LAYOUTS.map(({ layout, icon, label }) => <IconAction key={layout} icon={icon} label={label} hintSide="right" data-map-layout={layout}
            aria-pressed={current === layout} onClick={() => {
              if (layout === 1) {
                const forecast = useForecastStore.getState();
                if (forecast.runComparison !== null) forecast.setRunComparison(null);
              }
              onLayoutChange(layout);
            }} />)}
      </div>
      {!live && forecastMap && current > 1 ? <CompareRunsControls layout={current} /> : null}
    </div>
    {live ? null : <div className={styles.analysis}>
      {drawing ? <ForecastDrawingTools feedbackTarget={feedbackTarget} />
        : <div className={styles.layouts} role="group" aria-label="Sounding selection" data-motion="enter" data-selection-track="vertical"
          style={{ "--selection-index": mode === "point" ? 0 : 1 } as CSSProperties}>
          <IconAction icon={MapPinIcon} label="Point sounding" hintSide="right" aria-pressed={mode === "point"}
            onClick={() => { useBoxSoundingStore.getState().setMode("point"); }} />
          <IconAction icon={SelectionIcon} label="Box sounding" hintSide="right" aria-pressed={mode === "box"}
            onClick={() => { useForecastStore.getState().setPlaying(false); useBoxSoundingStore.getState().setMode("box"); }} />
        </div>}
    </div>}
  </Surface>;
}
