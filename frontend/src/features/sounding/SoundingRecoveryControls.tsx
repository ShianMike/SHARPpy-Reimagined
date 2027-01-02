import { ArrowCounterClockwiseIcon, CaretDownIcon, CaretRightIcon } from "@phosphor-icons/react";
import { useId, useState, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { Notice } from "../../components/Notice";
import { stationLocation } from "../../stations/stationFormat";
import { useSoundingRecoveryStore } from "../../stores/soundingRecoveryStore";
import { useUiStore } from "../../stores/uiStore";
import { Action } from "../../ui/Controls";
import type { RecoverySession } from "./recoverySession";
import { formatUtc } from "./soundingTime";
import styles from "./SoundingRecovery.module.css";

const RECOVERY_STATUS = {
  starting: "Starting autosave…",
  idle: "Autosave on",
  saving: "Saving session…",
  saved: "Session saved locally",
  restoring: "Restoring session…",
};

export function SoundingRecoveryPrompt(): ReactNode {
  const previous = useSoundingRecoveryStore(state => state.previous);
  const prompt = useSoundingRecoveryStore(state => state.prompt);
  const whatsNewOpen = useUiStore(state => state.whatsNewOpen);
  return previous === null || !prompt || whatsNewOpen ? null : <RecoveryDialog session={previous} />;
}

function RecoveryDialog({ session }: { session: RecoverySession }): ReactNode {
  const { status, restore, discard, message } = useSoundingRecoveryStore();
  const [anchor] = useState(() => document.activeElement instanceof HTMLElement ? document.activeElement : document.body);
  const id = useId();
  const count = session.open.length;
  const activeIndex = Math.max(0, session.open.findIndex(item => item.soundingId === session.activeId));
  const profiles = session.open.map(item => {
    const { soundingId, stationId, stationName, title, times } = item;
    const validTime = times === undefined ? item.validTime : times[session.timeIndices[soundingId] ?? 0] ?? null;
    const name = stationId !== null && stationName !== null && title === `${stationId} ${stationName}`
      ? stationLocation(stationName) : title;
    return <span className={styles.profile} key={soundingId}>
      <span className={styles.profileTitle} title={title}>{name}</span>
      <span className={styles.profileTime}>
        {validTime === null ? "Undated" : <time dateTime={validTime}>{formatUtc(validTime)}</time>}
      </span>
    </span>;
  });
  const restoring = status === "restoring";
  const busy = restoring || status === "saving";
  const later = (): void => { if (!busy) useSoundingRecoveryStore.setState({ prompt: false }); };
  return <Popover open anchor={anchor} role="dialog" labelledBy={`${id}-title`} initialFocus="first" movable backdrop
    onClose={later} className={styles.prompt}>
    <header className={styles.header} data-popover-drag>
      <h2 id={`${id}-title`}>{count === 1 ? "Restore sounding?" : `Restore ${String(count)} soundings?`}</h2>
    </header>
    <div className={styles.body}>
      {count === 1 ? profiles[0] : <details className={styles.more}>
        <summary aria-description="Show or hide the other saved soundings">
          {profiles[activeIndex]}
          <CaretDownIcon className="icon-sm" aria-hidden="true" />
        </summary>
        <div className={styles.list} tabIndex={0}>
          {profiles.filter((_, index) => index !== activeIndex)}
        </div>
      </details>}
      {status === "error" ? <Notice tone="danger" role="alert" title="Couldn’t update the saved session" message={message ?? "Your saved copy is still available. Try again."} /> : null}
      {busy ? <p className={styles.detail} role="status" data-feedback="loading">{message ?? (restoring ? "Restoring saved profiles…" : "Updating the saved copy…")}</p> : null}
    </div>
    <footer className={styles.footer}>
      <div className={styles.actions}>
        <Action className={styles.discard} disabled={busy} onClick={() => { void discard(); }} aria-description="Delete the saved copy from this device">Discard copy</Action>
        <div className={styles.primaryActions}>
          <Action data-autofocus disabled={busy} onClick={() => { later(); if (anchor.isConnected) anchor.focus(); }}>Not now</Action>
          <Action disabled={busy} tone="accent" onClick={() => { void restore(); }}>{restoring ? "Restoring…" : "Restore"}</Action>
        </div>
      </div>
    </footer>
  </Popover>;
}

export function SoundingRecoveryStatus(): ReactNode {
  const { status, previous, prompt, message, retrySave } = useSoundingRecoveryStore();
  const busy = status === "restoring";
  return <div className={styles.status}>
    {previous === null ? null : <Action className={styles.restoreCard} disabled={busy} aria-label="Restore previous session" aria-haspopup="dialog" aria-expanded={prompt}
      onClick={() => { useSoundingRecoveryStore.setState({ prompt: true }); }}>
      <span className={styles.statusIcon}><ArrowCounterClockwiseIcon className="icon-sm" aria-hidden="true" /></span>
      <span className={styles.statusText}>
        <strong>Restore previous session</strong>
        <span className={styles.detail}>{previous.open.length} saved {previous.open.length === 1 ? "sounding" : "soundings"}</span>
      </span>
      <CaretRightIcon className="icon-sm" aria-hidden="true" />
    </Action>}
    {status === "error" || status === "unavailable" ? <Notice tone="danger" title="Recovery copy unavailable" message={message ?? "Keep this app open and retry saving your session."}
      actions={status === "error" && retrySave !== null ? <Action onClick={retrySave}>Retry recovery save</Action> : undefined} />
      : previous !== null && status === "idle" ? null : <p className={styles.saveDetail} role="status" data-feedback={status === "starting" || status === "saving" || status === "restoring" ? "loading" : undefined}>
        {status === "saved" && previous !== null ? "Current session saved" : RECOVERY_STATUS[status]}
      </p>}
  </div>;
}
