import { ArrowsHorizontalIcon, ArrowsOutIcon, CaretDownIcon, MagnifyingGlassMinusIcon, MagnifyingGlassPlusIcon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { IconAction } from "../../ui/Controls";
import { QuickUnits } from "../settings/QuickUnits";
import styles from "./SoundingControls.module.css";

export function SoundingViewControls({ open, scale, ratio, fitted, fitWidth, onZoom, onFit }: {
  open: boolean;
  scale: number;
  ratio: number;
  fitted: boolean;
  fitWidth: boolean;
  onZoom: (scale: number) => void;
  onFit: (width: boolean) => void;
}): ReactNode {
  return <details className={styles.viewControls} aria-label="View controls" data-motion="details" open={open}>
    <summary>
      View<span className={styles.fitLabel}>{fitted ? fitWidth ? "Fit width" : "Fit all" : "Manual zoom"}</span>
      <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
    </summary>
    <div className={styles.viewActions}>
      <IconAction icon={MagnifyingGlassMinusIcon} label="Zoom out" size="sm" onClick={() => { onZoom(scale / 1.25); }} />
      <button className={styles.zoomLabel} type="button" onClick={() => { onZoom(1 / ratio); }} aria-label="Actual pixels (100%)" title="Actual pixels (100%)">{Math.round(scale * ratio * 100)}%</button>
      <IconAction icon={MagnifyingGlassPlusIcon} label="Zoom in" size="sm" onClick={() => { onZoom(scale * 1.25); }} />
      <IconAction icon={ArrowsHorizontalIcon} label="Fit sounding to width" size="sm" aria-pressed={fitted && fitWidth} onClick={() => { onFit(true); }} />
      <IconAction icon={ArrowsOutIcon} label="Fit sounding to view" size="sm" aria-pressed={fitted && !fitWidth} onClick={() => { onFit(false); }} />
      <QuickUnits />
    </div>
  </details>;
}
