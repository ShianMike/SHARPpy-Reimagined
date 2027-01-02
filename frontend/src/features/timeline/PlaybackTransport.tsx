import { CaretUpIcon, IntersectIcon, LightningIcon, PauseIcon, PlayIcon, RepeatIcon, SkipBackIcon, SkipForwardIcon } from "@phosphor-icons/react";
import { useId, useState, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { PLAYBACK_SPEEDS, useUiStore } from "../../stores/uiStore";
import { IconAction, Toggle } from "../../ui/Controls";
import hints from "../../ui/HoverHint.module.css";
import mapTools from "../../ui/MapTools.module.css";
import { Surface } from "../../ui/Surface";
import { MapInteractionControls } from "./MapInteractionControls";
import playback from "./PlaybackSettings.module.css";
import styles from "./TimelineRegion.module.css";

export function PlaybackTimeline({ live = false, className, children }: {
  live?: boolean;
  className?: string | undefined;
  children: ReactNode;
}): ReactNode {
  return <div className={styles.viewport}>
    <Surface as="section" data-motion="fade" className={cx(styles.timeline, mapTools.tools, className)}
      aria-label={live ? "Live Tracking timeline" : "Forecast timeline"} data-testid={live ? "live-timeline" : "timeline"}>
      <MapInteractionControls />
      {children}
    </Surface>
  </div>;
}

export function PlaybackTransport({ playing, playDisabled = false, onToggle, onPrevious, onNext }: {
  playing: boolean;
  playDisabled?: boolean;
  onToggle: () => void;
  onPrevious: (() => void) | undefined;
  onNext: (() => void) | undefined;
}): ReactNode {
  return <div className={styles.transport} role="group" aria-label="Playback">
    <IconAction icon={SkipBackIcon} size="sm" label="Previous frame" hintSide="top" disabled={onPrevious === undefined} onClick={onPrevious} />
    <IconAction className={styles.play} icon={PlayIcon} alternateIcon={{ icon: PauseIcon, active: playing }} data-playing={playing}
      label={playing ? "Pause" : "Play"} hintSide="top" disabled={playDisabled} onClick={onToggle} />
    <IconAction icon={SkipForwardIcon} size="sm" label="Next frame" hintSide="top" disabled={onNext === undefined} onClick={onNext} />
  </div>;
}

export function PlaybackOptions({ loopLabel, smooth, children }: { loopLabel: string; smooth?: boolean; children: ReactNode }): ReactNode {
  const speed = useUiStore((state) => state.speed);
  const loop = useUiStore((state) => state.loop);
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const settingsId = useId();
  return <div className={styles.options} role="group" aria-label="Playback options">
    <div className={styles.inlineSettings}>
      <button type="button" className={cx(styles.speed, hints.target)} aria-label={`Playback speed ${String(speed)} times`} onClick={() => {
        const current = PLAYBACK_SPEEDS.findIndex((item) => item === speed);
        useUiStore.getState().setSpeed(PLAYBACK_SPEEDS[(current + 1) % PLAYBACK_SPEEDS.length] ?? 1);
      }}>{speed}×<span className={hints.hint} data-side="top" aria-hidden="true">Change playback speed · {speed}×</span></button>
      <IconAction icon={RepeatIcon} size="sm" label={loopLabel} hintSide="top" aria-pressed={loop} onClick={() => { useUiStore.getState().setLoop(!loop); }} />
      {smooth === undefined ? null : <IconAction size="sm" icon={LightningIcon} alternateIcon={{ icon: IntersectIcon, active: smooth }}
        label="Smooth Playback" hintSide="top" hintText={smooth ? "Smooth · Blend Between Frames" : "Fast · Switch Frames Instantly"}
        aria-pressed={smooth} onClick={() => { useUiStore.getState().setSmoothPlayback(!smooth); }} />}
    </div>
    <button type="button" className={cx(styles.speed, styles.settingsTrigger, hints.target)} aria-label={`Playback settings, ${String(speed)}×`}
      aria-haspopup="dialog" aria-expanded={anchor !== null} aria-controls={anchor === null ? undefined : settingsId}
      onClick={(event) => { setAnchor(anchor === null ? event.currentTarget : null); }}>
      {speed}×<CaretUpIcon className="icon-sm" aria-hidden="true" />
      <span className={hints.hint} data-side="top" aria-hidden="true">Playback settings</span>
    </button>
    <Popover id={settingsId} role="dialog" label="Playback settings" open={anchor !== null} anchor={anchor} onClose={() => { setAnchor(null); }}
      initialFocus="first" side="top" align="end" className={cx(styles.settings, playback.panel)}>
      <h3 id={`${settingsId}-speed`}>Playback speed</h3>
      <div className={styles.speeds} role="radiogroup" aria-labelledby={`${settingsId}-speed`}>
        {PLAYBACK_SPEEDS.map((rate) => <label key={rate}>
          <input type="radio" name={settingsId} checked={rate === speed} tabIndex={rate === speed ? 0 : -1}
            onChange={() => { useUiStore.getState().setSpeed(rate); }} />
          {rate}×
        </label>)}
      </div>
      <div className={playback.switches}>
        <Toggle label="Loop animation" checked={loop} onChange={(value) => { useUiStore.getState().setLoop(value); }} />
        {smooth === undefined ? null : <Toggle label="Smooth playback" checked={smooth} onChange={(value) => { useUiStore.getState().setSmoothPlayback(value); }} />}
      </div>
    </Popover>
    {children}
  </div>;
}
