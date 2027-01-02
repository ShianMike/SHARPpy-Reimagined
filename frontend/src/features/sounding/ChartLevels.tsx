import { CaretDownIcon, CaretUpIcon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { IconAction } from "../../ui/Controls";
import styles from "./Viewer.module.css";

/** One linked readout below the chart, leaving the plotted levels unobstructed. */
export function ChartLevels({ index, count, readings, active, plotted, onSelect }: {
  index: number; count: number; readings: [string, string][]; active: boolean; plotted: boolean;
  onSelect: (index: number) => void;
}): ReactNode {
  const [pressure, height, ...values] = readings;
  return <section className={styles.levels} aria-label="Sounding level">
    <div className={styles.levelSteps}>
      <IconAction icon={CaretDownIcon} label="Lower level" disabled={index === 0} onClick={() => { onSelect(index - 1); }} />
      <div role="status" aria-atomic="true" aria-label="Selected level">
        <strong>{pressure?.[1]}</strong>
        <span>{height?.[1]}</span>
      </div>
      <IconAction icon={CaretUpIcon} label="Higher level" disabled={index === count - 1} onClick={() => { onSelect(index + 1); }} />
    </div>
    <dl>
      {values.map(([name, value]) => <div key={name}><dt>{name}</dt><dd>{value}</dd></div>)}
    </dl>
    <p>{!active ? "Tap a chart to inspect a level." : !plotted ? "No hodograph point at this level."
      : `Level ${String(index + 1)} of ${String(count)}`}</p>
  </section>;
}
