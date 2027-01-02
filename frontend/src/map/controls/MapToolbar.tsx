// The viewer's zoom, layout, and sounding tools share one map toolbar.

import { MapPinIcon, MinusIcon, PlusIcon, SelectionIcon } from "@phosphor-icons/react";
import type { CSSProperties, ReactNode } from "react";
import { PanelLayoutPicker } from "./PanelLayoutPicker";
import { RegionPicker } from "./RegionPicker";
import type { RegionBounds } from "../runtime/camera";
import { Surface } from "../../ui/Surface";
import { IconAction } from "../../ui/Controls";
import { useAppStore } from "../../stores/appStore";
import { useMapStore, type PanelLayout } from "../../stores/mapStore";
import { useBoxSoundingStore } from "../../stores/boxSoundingStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { useForecastStore } from "../../stores/forecastStore";
import { ForecastDrawingTools } from "../forecastDrawing/ForecastDrawingTools";
import styles from "./MapToolbar.module.css";
import mapTools from "../../ui/MapTools.module.css";
import { cx } from "../../lib/cx";

export interface MapToolbarProps {
  inPanel?: boolean;
  feedbackTarget: HTMLElement | null;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onRegionChange: (bounds: RegionBounds) => void;
  onLayoutChange: (layout: PanelLayout) => void;
}

export function MapToolbar({ inPanel = false, feedbackTarget, onZoomIn, onZoomOut, onRegionChange, onLayoutChange }: MapToolbarProps): ReactNode {
  const live = useMapStore((state) => state.view === "live");
  const forecastMap = useAppStore((state) => state.activeWorkspace === "map");
  const mode = useBoxSoundingStore((state) => state.mode);
  const drawing = useForecastDrawingStore((state) => !live && forecastMap && state.enabled);
  return <Surface role="toolbar" aria-label="Map" aria-orientation="vertical" elevation="floating"
    className={cx(styles.toolbar, mapTools.tools)} data-in-panel={inPanel || undefined}>
    <div className={styles.zoom} role="group" aria-label="Map zoom">
      <IconAction icon={PlusIcon} label="Zoom in" hintSide="right" onClick={onZoomIn} />
      <IconAction icon={MinusIcon} label="Zoom out" hintSide="right" onClick={onZoomOut} />
      <RegionPicker onRegionChange={onRegionChange} />
    </div>
    <div className={styles.views}>
      <PanelLayoutPicker forecast={!live && forecastMap} onLayoutChange={onLayoutChange} />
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
