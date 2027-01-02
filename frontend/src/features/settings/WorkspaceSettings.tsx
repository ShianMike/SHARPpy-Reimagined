import { CheckIcon, MapTrifoldIcon, ArrowCounterClockwiseIcon, PulseIcon, SlidersHorizontalIcon } from "@phosphor-icons/react";
import { useId, useRef, useState, type ReactNode } from "react";
import { useMapStore } from "../../stores/mapStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { resetAllSettings } from "../../stores/preferences";
import { useUiStore } from "../../stores/uiStore";
import { Action } from "../../ui/Controls";
import styles from "./WorkspaceSettings.module.css";

export function WorkspaceSettings(): ReactNode {
  const [confirm, setConfirm] = useState(false);
  const [reset, setReset] = useState(false);
  const resetButton = useRef<HTMLButtonElement>(null);
  const confirmationId = useId();
  const panelLayout = useMapStore((state) => state.panelLayout);
  const theme = useUiStore((state) => state.theme);
  const layout = useUiStore((state) => state.soundingLayout);
  const mode = useSoundingStore((state) => state.mode);
  const choice = useSoundingStore((state) => state.choice);
  const quality = useSoundingStore((state) => state.quality);
  return <div className={styles.workspace}>
    <section className={styles.saved} aria-labelledby="workspace-saved-title">
      <header className={styles.heading}>
        <h3 id="workspace-saved-title">Saved Automatically</h3>
        <span className={styles.location}>On this device</span>
      </header>
      <dl className={styles.summary}>
        <div><MapTrifoldIcon className="icon" aria-hidden="true" /><dt><strong>Map setup</strong><span>Panels, layers & overlays</span></dt><dd>{String(panelLayout)} {panelLayout === 1 ? "panel" : "panels"}</dd></div>
        <div>
          <PulseIcon className="icon" aria-hidden="true" />
          <dt><strong>Soundings</strong><span>Tools, charts, hodograph, zoom & export</span></dt>
          <dd>{layout === "beta" ? "Beta" : "Classic"} · {mode === "severe" ? `Severe · ${choice}` : "Winter"} · {quality.toUpperCase()}</dd>
        </div>
        <div><SlidersHorizontalIcon className="icon" aria-hidden="true" /><dt><strong>App preferences</strong><span>Appearance, units & playback</span></dt><dd>{theme === "system" ? "System" : theme === "dark" ? "Dark" : "Light"} theme</dd></div>
      </dl>
      <p className={styles.note}>The app reopens with this setup and the model’s latest suggested run.</p>
    </section>
    <section className={styles.reset} aria-labelledby="workspace-reset-title">
      <header className={styles.heading}>
        <div><h3 id="workspace-reset-title">Restore Default Settings</h3><p>Reset preferences and setup for every panel.</p></div>
      </header>
      <div className={styles.resetFooter}>
        <p className={styles.kept}>Your files, open soundings, cache and map location are kept.</p>
        <Action ref={resetButton} className={styles.resetAction} aria-expanded={confirm} aria-controls={confirm ? confirmationId : undefined} onClick={() => { setReset(false); setConfirm(true); }}>
          <ArrowCounterClockwiseIcon className="icon-sm" aria-hidden="true" />Reset all settings…
        </Action>
      </div>
      {confirm ? <div id={confirmationId} className={styles.confirm} role="group" aria-labelledby={`${confirmationId}-title`}>
        <p id={`${confirmationId}-title`}>Reset all settings to their defaults?</p>
        <div className={styles.actions}>
          <Action onClick={() => { setConfirm(false); resetButton.current?.focus(); }}>Cancel</Action>
          <Action tone="accent" onClick={() => { resetAllSettings(); setConfirm(false); setReset(true); resetButton.current?.focus(); }}>Reset now</Action>
        </div>
      </div> : null}
      {reset ? <p className={styles.feedback} role="status"><CheckIcon className="icon-sm" aria-hidden="true" />Settings reset to defaults.</p> : null}
    </section>
  </div>;
}
