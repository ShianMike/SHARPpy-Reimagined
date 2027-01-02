import { useId, useMemo, useRef, type ReactNode } from "react";
import { addHours, forecastLabel, formatUtc } from "../sounding/soundingTime";
import styles from "./ForecastHourSelection.module.css";

const dateLabel = new Intl.DateTimeFormat("en-GB", { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" });

function groupHours(run: string, hours: readonly number[]) {
  const days = new Map<string, { hour: number; valid: string }[]>();
  for (const hour of hours) {
    const valid = addHours(run, hour);
    const date = valid.slice(0, 10);
    const group = days.get(date);
    if (group) group.push({ hour, valid });
    else days.set(date, [{ hour, valid }]);
  }
  return [...days];
}

export function ForecastHourSelection({ run, hours, currentHour, selected, disabled, onChange }: {
  run: string; hours: readonly number[]; currentHour: number; selected: readonly number[]; disabled: boolean;
  onChange: (hours: number[]) => void;
}): ReactNode {
  const hint = useId();
  const anchor = useRef<number | null>(null);
  const shift = useRef(false);
  const days = useMemo(() => groupHours(run, hours), [run, hours]);
  const chosen = new Set(selected);
  const selection = hours.filter(hour => chosen.has(hour));
  const choose = (next: number[]): void => { anchor.current = null; onChange(next); };
  return <fieldset disabled={disabled} className={styles.hoursSection}>
    <legend>Forecast hours <span>{selection.length} of {hours.length}</span></legend>
    <div className={styles.hourActions}>
      <button type="button" aria-label="Select all" onClick={() => { choose([...hours]); }}>All</button>
      <button type="button" onClick={() => { choose([]); }}>Clear</button>
      {[6, 12].map(length => <button type="button" key={length}
        onClick={() => { choose(hours.filter(hour => hour >= currentHour && hour <= currentHour + length)); }}
        aria-label={`Next ${String(length)} hours`} title={`From ${forecastLabel(currentHour)} through ${forecastLabel(currentHour + length)}`}>Next {length}h</button>)}
      <button type="button" disabled={selection.length < 2} onClick={() => { const first = selection[0];
        if (first !== undefined) choose(selection.filter(hour => (hour - first) % 3 === 0));
      }} aria-label="Every 3 hours" title="Keep every third hour from the start of the selection">Every 3h</button>
    </div>
    <div className={styles.schedule} role="group" aria-label="Hours to export" aria-describedby={hint}>
      {days.map(([date, entries]) => <section key={date} aria-label={date}>
        <div className={styles.day}><time dateTime={date}>{dateLabel.format(new Date(date))}</time><span>Valid UTC</span></div>
        <div className={styles.hours}>{entries.map(({ hour, valid }) => <label key={hour}>
          <input type="checkbox" aria-label={`Export forecast hour ${String(hour)}`} aria-description={formatUtc(valid)} checked={chosen.has(hour)}
            onClick={event => { shift.current = event.shiftKey; }} onChange={event => {
              if (!shift.current || anchor.current === null || !hours.includes(anchor.current)) anchor.current = hour;
              const start = anchor.current;
              const next = new Set(selected);
              for (const value of hours) if (value >= Math.min(start, hour) && value <= Math.max(start, hour)) {
                if (event.currentTarget.checked) next.add(value); else next.delete(value);
              }
              shift.current = false;
              onChange(hours.filter(value => next.has(value)));
            }} />
          <span><strong>{forecastLabel(hour)}</strong><time dateTime={valid}>{valid.slice(11, 13)}Z</time></span>
        </label>)}</div>
      </section>)}
      {hours.length === 0 ? <p>No hours are available for this selection.</p> : null}
    </div>
    <p id={hint} className={styles.hourHint}>Shift-click to select or clear a range.</p>
  </fieldset>;
}
