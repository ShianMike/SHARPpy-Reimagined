import type { ReactNode } from "react";
import styles from "./SoundingRenderStatus.module.css";

export type SoundingRenderPhase = "initial" | "recalculating" | "updating" | "refining";

const windPath = "M12 30Q7 24 14 21L20 19 18 16 24 12 31 10";

const messages = {
  initial: "Drawing Skew-T and hodograph",
  recalculating: "Recalculating edited levels",
  updating: "Redrawing sounding",
  refining: "Adding map locator",
} satisfies Record<SoundingRenderPhase, string>;

export function SoundingRenderStatus({ phase, overImage, title }: { phase: SoundingRenderPhase; overImage: boolean; title?: string }): ReactNode {
  return <div className={styles.status} role="status" aria-live="polite" aria-atomic="true"
    data-feedback="loading" data-phase={phase} data-chart-overlay={overImage || undefined} data-testid="sounding-render-status">
    <svg className={styles.plot} viewBox="0 0 40 40" fill="none" aria-hidden="true">
      <g className={styles.guide}>
        <circle cx="20" cy="20" r="16" /><circle cx="20" cy="20" r="8" />
        <path d="M1 20H39M20 1V39" />
      </g>
      <path className={styles.reference} d={windPath} />
      <path className={styles.track} pathLength="1" d={windPath} />
      <circle className={styles.tip} cx="31" cy="10" r="2.5" />
    </svg>
    <span className={styles.copy}>
      {!overImage && title ? <strong>{title}</strong> : null}
      <span>{messages[phase]}</span>
    </span>
  </div>;
}
