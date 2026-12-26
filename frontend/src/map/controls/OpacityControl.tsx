// A layer's opacity slider, 0 to 100 percent in 1 percent steps.

import type { CSSProperties, ReactNode } from "react";
import { RangeControl } from "../../ui/Controls";
import styles from "./LayerPanel.module.css";

export interface OpacityControlProps {
  label: string;
  /** 0 to 1. */
  value: number;
  onChange: (value: number) => void;
  disabled?: boolean;
}

const percent = (value: number): string => `${String(Math.round(value * 100))}%`;

export function OpacityControl({ label, value, onChange, disabled = false }: OpacityControlProps): ReactNode {
  return (
    <div className={styles.opacity} style={{ "--level": percent(value) } as CSSProperties}>
      <RangeControl label={label} value={value} min={0} max={1} step={0.01} onChange={onChange}
        formatValue={percent} disabled={disabled} visibleLabel="Opacity" />
    </div>
  );
}
