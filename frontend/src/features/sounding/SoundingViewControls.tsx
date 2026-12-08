import { ArrowsHorizontalIcon, ArrowsOutIcon, CaretDownIcon, MagnifyingGlassMinusIcon, MagnifyingGlassPlusIcon } from "@phosphor-icons/react";
import type { CSSProperties, ReactNode } from "react";
import { Action, IconAction } from "../../ui/Controls";
import { QuickUnits } from "../settings/QuickUnits";
import styles from "./Viewer.module.css";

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
    <summary>View<CaretDownIcon className="chevron icon-sm" aria-hidden="true" /></summary>
    <div className={styles.viewBody}>
      <div className={styles.viewActions}>
        <div className={styles.zoomControls}>
          <IconAction icon={MagnifyingGlassMinusIcon} label="Zoom out" size="sm" onClick={() => { onZoom(scale / 1.25); }} />
          <button className={styles.zoomLabel} type="button" onClick={() => { onZoom(1 / ratio); }} aria-label="Actual pixels (100%)" title="Actual pixels (100%)">{Math.round(scale * ratio * 100)}%</button>
          <IconAction icon={MagnifyingGlassPlusIcon} label="Zoom in" size="sm" onClick={() => { onZoom(scale * 1.25); }} />
        </div>
        <QuickUnits />
      </div>
      <div className={styles.fitControls} data-selection-track={fitted ? "horizontal" : undefined}
        style={{ "--selection-index": fitWidth ? 0 : 1 } as CSSProperties}>
        <Action aria-label="Fit sounding to width" aria-pressed={fitted && fitWidth} onClick={() => { onFit(true); }}><ArrowsHorizontalIcon className="icon-sm" />Fit width</Action>
        <Action aria-label="Fit sounding to view" aria-pressed={fitted && !fitWidth} onClick={() => { onFit(false); }}><ArrowsOutIcon className="icon-sm" />Fit all</Action>
      </div>
    </div>
  </details>;
}
