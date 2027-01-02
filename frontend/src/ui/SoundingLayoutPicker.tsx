import { useUiStore } from "../stores/uiStore";
import styles from "./SoundingLayoutPicker.module.css";

export function SoundingLayoutPicker() {
  const layout = useUiStore((state) => state.soundingLayout);
  const select = (value: typeof layout) => { useUiStore.getState().setSoundingLayout(value); };
  return <div className={styles.picker} role="group" aria-label="Sounding image layout">
    <span>Layout</span>
    <button type="button" aria-pressed={layout === "classic"} onClick={() => { select("classic"); }}>
      <svg viewBox="0 0 26 19" aria-hidden="true"><path d="M1 1h24v17H1zM1 13h24M14 1v12M8 13v5m9-5v5M4 10l4-4-1-2" /></svg>
      Classic
    </button>
    <button type="button" aria-pressed={layout === "beta"} onClick={() => { select("beta"); }}>
      <svg viewBox="0 0 26 19" aria-hidden="true"><path d="M1 17l4-6-2-3 6-6m-3 15 5-6-3-3 5-6M14 17h10m-10-3h10" />
        <circle cx="19" cy="6.5" r="4.5" /><path d="m16 8 4-3 2 2" /></svg>
      Beta
    </button>
  </div>;
}
