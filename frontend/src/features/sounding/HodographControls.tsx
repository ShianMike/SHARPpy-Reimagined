import { useId, type ReactNode } from "react";
import { useSoundingStore } from "../../stores/soundingStore";
import type { SoundingMode } from "../../types/soundingView";
import { SourceSelect } from "./SourceFields";
import styles from "./Viewer.module.css";

export function HodographControls({ mode }: { mode: SoundingMode }): ReactNode {
  const heading = useId();
  const hodograph = useSoundingStore((state) => state.hodograph);
  const setHodograph = useSoundingStore((state) => state.setHodograph);

  return <div className={styles.panelPicker} role="group" aria-labelledby={heading}>
    <h2 id={heading} className={styles.panelHeading}>Hodograph</h2>
    <div className={styles.hodographOptions}>
      <SourceSelect label="Trace top" value={hodograph?.topPressure ?? 150}
        options={[
          { value: 200, label: "200 mb" },
          { value: 150, label: "150 mb" },
          { value: 100, label: "100 mb" },
        ]} onChange={(topPressure) => { setHodograph({ topPressure }); }} />
      <SourceSelect label="Center and zoom" value={hodograph?.frame ?? "fit"}
        options={[
          { value: "fit", label: "Fit trace" },
          { value: "right", label: "Right mover (RM)" },
          { value: "left", label: "Left mover (LM)" },
          { value: "mean", label: "Mean wind" },
          { value: "origin", label: "Wind origin" },
        ]} onChange={(frame) => { setHodograph({ frame }); }} />
      <SourceSelect label="Wind vectors" value={hodograph?.vectors ?? (mode === "winter" ? "none" : "all")}
        options={[
          { value: "all", label: "All vectors", detail: "RM, LM, mean wind, and Corfidi" },
          { value: "movers", label: "RM + LM" },
          { value: "right", label: "Right mover (RM)" },
          { value: "left", label: "Left mover (LM)" },
          { value: "none", label: "Trace only" },
        ]} onChange={(vectors) => { setHodograph({ vectors }); }} />
    </div>
  </div>;
}
