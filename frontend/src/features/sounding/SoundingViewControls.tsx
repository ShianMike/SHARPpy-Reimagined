import { ArrowsHorizontalIcon, ArrowsOutIcon, CaretDownIcon, MagnifyingGlassMinusIcon, MagnifyingGlassPlusIcon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { IconAction } from "../../ui/Controls";
import { QuickUnits } from "../settings/QuickUnits";
import { useSoundingStore } from "../../stores/soundingStore";
import { useSoundingSection } from "./useSoundingSection";
import styles from "./SoundingControls.module.css";

interface ZoomProps {
  scale: number;
  ratio: number;
  fitted: boolean;
  fitWidth: boolean;
  onZoom: (scale: number) => void;
  onFit: (width: boolean) => void;
}

export function ZoomActions({ scale, ratio, fitted, fitWidth, onZoom, onFit }: ZoomProps): ReactNode {
  return <>
    <IconAction icon={MagnifyingGlassMinusIcon} label="Zoom out" size="sm" onClick={() => { onZoom(scale / 1.25); }} />
    <button className={styles.zoomLabel} type="button" onClick={() => { onZoom(1 / ratio); }} aria-label="Actual pixels (100%)"
      aria-description={`Current zoom ${String(Math.round(scale * ratio * 100))}%`} title="Actual pixels (100%)">{Math.round(scale * ratio * 100)}%</button>
    <IconAction icon={MagnifyingGlassPlusIcon} label="Zoom in" size="sm" onClick={() => { onZoom(scale * 1.25); }} />
    <IconAction icon={ArrowsHorizontalIcon} label="Fit sounding to width" size="sm" aria-pressed={fitted && fitWidth} onClick={() => { onFit(true); }} />
    <IconAction icon={ArrowsOutIcon} label="Fit sounding to view" size="sm" aria-pressed={fitted && !fitWidth} onClick={() => { onFit(false); }} />
  </>;
}

export function SoundingViewControls(zoom: ZoomProps): ReactNode {
  const section = useSoundingSection("view");
  const plot = useSoundingStore(state => state.zoom === "plot");
  return <details className={styles.viewControls} aria-label="View controls" data-motion="details" {...section}>
    <summary>
      View<span className={styles.fitLabel}>{zoom.fitted ? zoom.fitWidth ? "Fit width" : "Fit all" : plot ? "Fit Skew-T" : "Manual zoom"}</span>
      <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
    </summary>
    <div className={styles.viewActions}>
      <ZoomActions {...zoom} />
      <QuickUnits />
    </div>
  </details>;
}
