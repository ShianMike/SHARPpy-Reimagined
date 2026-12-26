// The sounding source as a tab list over one form.
import type { KeyboardEvent, ReactNode } from "react";
import { CellTowerIcon, CloudSunIcon, ClockCounterClockwiseIcon, FileArrowUpIcon, type Icon } from "@phosphor-icons/react";
import { useSoundingStore, type SoundingSource } from "../../stores/soundingStore";
import { FileForm } from "./FileForm";
import { ModelForm } from "./ModelForm";
import { ObservedForm } from "./ObservedForm";
import { Era5Form } from "./Era5Form";
import styles from "./SourcePanel.module.css";

const SOURCES: readonly { id: SoundingSource; label: string; icon: Icon }[] = [
  { id: "observed", label: "Obs.", icon: CellTowerIcon },
  { id: "model", label: "Model", icon: CloudSunIcon },
  { id: "era5", label: "ERA5", icon: ClockCounterClockwiseIcon },
  { id: "file", label: "File", icon: FileArrowUpIcon },
];

export function SourcePanel(): ReactNode {
  const source = useSoundingStore((state) => state.source);
  const setSource = useSoundingStore((state) => state.setSource);
  const index = SOURCES.findIndex((item) => item.id === source);
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    if (!["ArrowRight", "ArrowLeft", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const step = event.key === "ArrowRight" ? 1 : SOURCES.length - 1;
    const next = event.key === "Home" ? SOURCES[0] : event.key === "End" ? SOURCES.at(-1) : SOURCES[(index + step) % SOURCES.length];
    if (next !== undefined) {
      setSource(next.id);
      document.getElementById(`sounding-source-${next.id}`)?.focus();
    }
  };
  return (
    <section className={styles.section} aria-label="Open a sounding">
      <div className={styles.tabs} role="tablist" aria-label="Source" onKeyDown={onKeyDown}>
        {SOURCES.map((item) => (
          <button
            key={item.id}
            id={`sounding-source-${item.id}`}
            type="button"
            role="tab"
            className={styles.tab}
            aria-selected={source === item.id}
            aria-controls="sounding-source-panel"
            tabIndex={source === item.id ? 0 : -1}
            onClick={() => {
              setSource(item.id);
            }}
          >
            <item.icon className="icon" aria-hidden="true" />
            {item.label}
          </button>
        ))}
      </div>
      <div key={source} data-motion="fade" id="sounding-source-panel" role="tabpanel" aria-labelledby={`sounding-source-${source}`}>
        {source === "observed" ? <ObservedForm /> : source === "model" ? <ModelForm /> : source === "era5" ? <Era5Form /> : <FileForm />}
      </div>
    </section>
  );
}
