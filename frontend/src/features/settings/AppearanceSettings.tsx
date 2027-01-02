import { ArrowCounterClockwiseIcon, CheckIcon, RepeatIcon } from "@phosphor-icons/react";
import { useId, useState, type PointerEvent, type ReactNode } from "react";
import { DEFAULT_UI_SCALE, MAX_UI_SCALE, MIN_UI_SCALE, PLAYBACK_SPEEDS, UI_SCALE_STEP, useUiStore } from "../../stores/uiStore";
import { SoundingLayoutPicker } from "../../ui/SoundingLayoutPicker";
import { Toggle } from "../../ui/Controls";
import { ThemePreview, SoundingPreview } from "./AppearancePreview";
import styles from "./SettingsView.module.css";
import choices from "./PreferenceChoices.module.css";

const THEMES = [
  { value: "system", label: "System", hint: "Follow your computer" },
  { value: "light", label: "Light", hint: "A bright workspace" },
  { value: "dark", label: "Dark", hint: "A dimmed workspace" },
] as const;
const SOUNDING_STYLES = [
  { value: "standard", label: "Dark" },
  { value: "inverted", label: "Light" },
  { value: "protanopia", label: "Protanopia" },
] as const;

const RESET_SCALE = `Reset to ${String(DEFAULT_UI_SCALE)}%`;
const SCALE_MARKS = Array.from({ length: (MAX_UI_SCALE - MIN_UI_SCALE) / UI_SCALE_STEP + 1 },
  (_, index) => MIN_UI_SCALE + index * UI_SCALE_STEP);

function UiScaleControl(): ReactNode {
  const id = useId();
  const uiScale = useUiStore((state) => state.uiScale);
  // Keep the track stationary until the captured pointer is released.
  const [drag, setDrag] = useState<{ pointerId: number; value: number } | null>(null);
  const value = drag?.value ?? uiScale;
  const cancelDrag = (event: PointerEvent<HTMLInputElement>): void => {
    if (drag?.pointerId === event.pointerId) setDrag(null);
  };
  return <div className={choices.uiScale}>
    <label htmlFor={id}>UI scale</label>
    <output htmlFor={id} className="tabular">{value}%</output>
    <button type="button" aria-label={RESET_SCALE} title={RESET_SCALE}
      disabled={uiScale === DEFAULT_UI_SCALE} onClick={() => { useUiStore.getState().setUiScale(DEFAULT_UI_SCALE); }}>
      <ArrowCounterClockwiseIcon className="icon-sm" weight="bold" aria-hidden="true" /><span>Reset</span>
    </button>
    <div className={choices.ruler}>
      <input id={id} type="range" value={value} aria-valuetext={`${String(value)}%`}
        min={MIN_UI_SCALE} max={MAX_UI_SCALE} step={UI_SCALE_STEP}
        onPointerDown={(event) => {
          if (event.button !== 0 || drag !== null) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          setDrag({ pointerId: event.pointerId, value: uiScale });
        }}
        onChange={(event) => {
          const next = event.currentTarget.valueAsNumber;
          if (drag === null) useUiStore.getState().setUiScale(next);
          else setDrag({ ...drag, value: next });
        }}
        onPointerUp={(event) => {
          if (drag?.pointerId !== event.pointerId) return;
          setDrag(null);
          if (value !== uiScale) useUiStore.getState().setUiScale(value);
        }}
        onPointerCancel={cancelDrag} onLostPointerCapture={cancelDrag} />
      <div className={choices.marks} aria-hidden="true">
        {SCALE_MARKS.map((mark) => <span key={mark} data-active={mark === value} data-filled={mark <= value}>
          {mark === MIN_UI_SCALE || mark === MAX_UI_SCALE || mark === DEFAULT_UI_SCALE || mark === 100
            ? <b>{mark}%</b> : null}
        </span>)}
      </div>
    </div>
  </div>;
}

export function AppearanceSettings(): ReactNode {
  const theme = useUiStore((state) => state.theme);
  const soundingColorStyle = useUiStore((state) => state.soundingColorStyle);
  const beta = useUiStore((state) => state.soundingLayout === "beta");
  return <>
    <UiScaleControl />
    <fieldset className={choices.fieldset} aria-describedby="theme-hint">
      <legend>Workspace theme</legend>
      <p id="theme-hint" className={choices.legendHint}>System follows your device.</p>
      <div className={choices.options}>{THEMES.map(({ value, label, hint }) =>
        <label key={value} className={choices.visualChoice}>
          <input type="radio" name="theme" aria-label={`${label} ${hint}`} value={value} checked={theme === value}
            onChange={() => { useUiStore.getState().setTheme(value); }} />
          <ThemePreview theme={value} />
          <strong>{label}{theme === value ? <CheckIcon className="icon-sm" weight="bold" aria-hidden="true" /> : null}</strong>
        </label>)}
      </div>
    </fieldset>
    <fieldset className={choices.fieldset} aria-describedby="sounding-hint">
      <legend>Sounding display</legend>
      <p id="sounding-hint" className={choices.legendHint}>Protanopia uses red and cyan traces.</p>
      <SoundingLayoutPicker />
      <div className={choices.options}>{SOUNDING_STYLES.map(({ value, label }) =>
        <label key={value} className={choices.visualChoice}>
          <input type="radio" name="sounding-color-style" aria-label={`Sounding ${label}`} value={value}
            checked={soundingColorStyle === value} onChange={() => { useUiStore.getState().setSoundingColorStyle(value); }} />
          <SoundingPreview palette={value} beta={beta} />
          <strong>{label}{soundingColorStyle === value ? <CheckIcon className="icon-sm" weight="bold" aria-hidden="true" /> : null}</strong>
        </label>)}
      </div>
    </fieldset>
  </>;
}

export function PlaybackSettings(): ReactNode {
  const speed = useUiStore((state) => state.speed);
  const loop = useUiStore((state) => state.loop);
  return <section className={choices.section} aria-label="Playback preferences">
    <fieldset className={choices.fieldset}>
      <legend>Playback speed</legend>
      <div className={choices.speedOptions}>{PLAYBACK_SPEEDS.map((value) => <label key={value} className={choices.speedChoice}>
        <input type="radio" name="speed" value={value} checked={speed === value} onChange={() => { useUiStore.getState().setSpeed(value); }} />
        <strong>{value}×</strong>
      </label>)}</div>
    </fieldset>
    <p className={styles.hint}>Model Viewer and Live Tracking wait for each frame to load.</p>
    <div className={choices.loopRow}>
      <RepeatIcon className="icon" aria-hidden="true" />
      <div>
        <Toggle label="Loop forecast animation" checked={loop} onChange={(value) => { useUiStore.getState().setLoop(value); }} />
        <p className={styles.hint}>Return to the first frame when playback ends.</p>
      </div>
    </div>
  </section>;
}
