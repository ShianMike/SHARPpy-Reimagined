import { CalendarDotsIcon, CaretDownIcon, CaretLeftIcon, CaretRightIcon, ClockCounterClockwiseIcon, DotsSixIcon, XIcon } from "@phosphor-icons/react";
import { useId, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { useForecastStore } from "../../stores/forecastStore";
import { IconAction } from "../../ui/Controls";
import type { ForecastHourState, useFrameDownload } from "../../map/useFrameDownload";
import { ForecastDownloads } from "../timeline/ForecastDownloads";
import type { ForecastContext } from "../forecast/useForecast";
import { useRunComparisonMode } from "../forecast/runComparison";
import { addHours, compactUtc, forecastLabel, formatUtc, isNsslMpas, releaseTime, resolveModelRun } from "../sounding/soundingTime";
import { isNamArchive, NAM_ARCHIVE_NOTICE } from "../sounding/soundingQueries";
import { ForecastModelPicker } from "./ForecastModelPicker";
import { RunCalendar } from "./RunCalendar";
import styles from "./ForecastControls.module.css";
import time from "./ForecastTimePicker.module.css";

export type ForecastStep = "model" | "run" | "hour";
export const FORECAST_TITLES = { model: "Forecast Model", run: "Model Run", hour: "Forecast Hour" } as const;
type Download = ReturnType<typeof useFrameDownload>;
const dateLabel = new Intl.DateTimeFormat("en-GB", { weekday: "short", day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });

export function ForecastDialog({ context, step, anchor, download, onClose }: {
  context: ForecastContext; step: ForecastStep; anchor: HTMLElement | null; download: Download; onClose: () => void;
}): ReactNode {
  const done = (): void => { onClose(); anchor?.focus(); };
  return <>
    <header className={styles.dialogHeader} data-popover-drag>
      <IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move
        aria-description="Drag to move. Arrow keys move the popup. Home centers it on the screen." />
      <h2>{FORECAST_TITLES[step]}</h2>
      {step === "model" ? null : <span className={time.model}>{context.model.label}</span>}
      <IconAction icon={XIcon} size="sm" label="Close forecast setup" onClick={done} />
    </header>
    {step === "model" ? <ForecastModelPicker models={context.models} selected={context.model} onChoose={(model) => {
      if (model.key !== context.model.key) useForecastStore.getState().setModel(model.key);
      done();
    }} /> : step === "run" ? <RunPicker context={context} done={done} />
      : <HourPicker context={context} download={download} done={done} />}
  </>;
}

function RunPicker({ context, done }: { context: ForecastContext; done: () => void }): ReactNode {
  const { model } = context;
  const [date, setDate] = useState(context.run.slice(0, 10));
  const [calendarOpen, setCalendarOpen] = useState(false);
  const dateButton = useRef<HTMLButtonElement>(null);
  const noticeId = useId();
  const archived = isNamArchive(model.key);
  const listedOnly = isNsslMpas(model.key);
  const newestDate = (model.recentRuns[0] ?? model.suggestedRun).slice(0, 10);
  const listedDates = listedOnly ? model.recentRuns.map((run) => run.slice(0, 10)) : [];
  const oldestDate = listedDates.at(-1) ?? "0001-01-01";
  const day = releaseTime(date, 0);
  const validDate = day !== null && date >= oldestDate && date <= newestDate;
  const previous = listedOnly ? listedDates.find((listed) => listed < date)
    : validDate && date > oldestDate ? addHours(day, -24).slice(0, 10) : undefined;
  const next = listedOnly ? listedDates.findLast((listed) => listed > date)
    : validDate && date < newestDate ? addHours(day, 24).slice(0, 10) : undefined;
  const closeCalendar = (): void => { setCalendarOpen(false); dateButton.current?.focus(); };
  const choose = (run: string): void => {
    useForecastStore.getState().setPlaying(false);
    useForecastStore.getState().setRun(run);
    done();
  };
  const cycles = model.cycles.map((cycle) => {
    const run = releaseTime(date, cycle);
    const disabled = !validDate || run === null || resolveModelRun(model, run) !== run;
    const pending = !disabled && !archived && !listedOnly && run > model.suggestedRun;
    return { cycle, run, disabled, pending };
  });
  const notice = archived ? NAM_ARCHIVE_NOTICE : listedOnly ? model.notes : calendarOpen ? null
    : cycles.some(({ pending }) => pending) ? "Pending cycles may still be publishing."
    : date < newestDate ? "Archive coverage varies by date and forecast hour." : null;
  const latest = model.suggestedRun;
  const columns = cycles.length === 8 ? 4 : Math.min(cycles.length, 6);
  return <>
    <div className={time.dateRow}>
      <IconAction icon={CaretLeftIcon} size="sm" label="Previous run date" disabled={previous === undefined}
        onClick={() => { if (previous !== undefined) setDate(previous); }} />
      <button ref={dateButton} data-autofocus type="button" className={time.dateButton} aria-label="Run date · UTC"
        aria-describedby={notice === null ? undefined : noticeId} aria-expanded={calendarOpen}
        onClick={() => { setCalendarOpen(!calendarOpen); }}>
        <CalendarDotsIcon className="icon" aria-hidden="true" />
        {day === null ? date : dateLabel.format(new Date(day))}
        <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
      </button>
      <IconAction icon={CaretRightIcon} size="sm" label="Next run date" disabled={next === undefined}
        onClick={() => { if (next !== undefined) setDate(next); }} />
    </div>
    <div className={time.body}>
      {calendarOpen ? <RunCalendar key={date} value={date} min={oldestDate} max={newestDate} onChange={setDate} onClose={closeCalendar} /> : <>
        <div className={time.cycleHeading}>
          <h3>Cycles · UTC</h3>
          <button className={time.latest} type="button" onClick={() => { choose(latest); }}
            aria-label={archived || listedOnly ? "Use latest archived run" : "Use latest suggested run"}
            aria-description={formatUtc(latest)}>
            <ClockCounterClockwiseIcon className="icon-sm" aria-hidden="true" />
            {archived || listedOnly ? "Latest Archive" : "Suggested"} <strong>{compactUtc(latest)}</strong>
          </button>
        </div>
        {!validDate ? <p className={time.hint} role="status" data-feedback="warning">Choose a valid date on or before {newestDate}.</p> : null}
        {listedOnly && validDate && !listedDates.includes(date) ? <p className={time.hint} role="status" data-feedback="warning">No published runs on this date.</p> : null}
        <div className={time.choices} style={{ "--time-columns": columns } as CSSProperties}>
          {cycles.map(({ cycle, run, disabled, pending }) => {
            const label = `${String(cycle).padStart(2, "0")}Z`;
            const range = forecastLabel(model.maxForecastHours[cycle] ?? 0);
            const description = disabled ? (archived || listedOnly ? "Cycle unavailable" : "Cycle has not occurred")
              : pending ? "May still be publishing" : `Forecast through ${range}`;
            return <button type="button" key={cycle} aria-label={run === null ? `${label} cycle` : `Run ${compactUtc(run)}`}
              className={time.choice} aria-pressed={run === context.run} disabled={disabled} title={description}
              aria-description={description} onClick={() => { if (run !== null) choose(run); }}>
              <strong>{label}</strong>
              {disabled ? null : <small className={pending ? time.pending : undefined}>{pending ? "Pending" : range}</small>}
            </button>;
          })}
        </div>
      </>}
      {notice === null ? null : <p id={noticeId} className={time.notice}>{notice}</p>}
    </div>
  </>;
}

const cacheLabels: Record<ForecastHourState, string> = {
  cached: "Downloaded or cached",
  loading: "Downloading",
  failed: "Download failed. Select to retry",
  missing: "Not cached or unavailable for this run",
  unknown: "Cache status unknown",
};

function HourPicker({ context, download, done }: {
  context: ForecastContext; download: Download; done: () => void;
}): ReactNode {
  const comparing = useRunComparisonMode() !== null;
  const days = new Map<string, { hour: number; valid: string }[]>();
  const states = new Map(download.hourStates.map(({ hour, state }) => [hour, state] as const));
  for (const hour of context.hours) {
    const valid = addHours(context.run, hour);
    const date = valid.slice(0, 10);
    const entries = days.get(date) ?? [];
    entries.push({ hour, valid });
    days.set(date, entries);
  }
  return <>
    <div className={time.summary}>
      <strong>{forecastLabel(context.hour)}</strong>
      <span>Valid</span>
      <time dateTime={context.validTime}>{dateLabel.format(new Date(context.validTime))} · {context.validTime.slice(11, 13)}Z</time>
    </div>
    <div className={time.body}>
      {[...days].map(([date, hours]) => (
        <section className={time.day} key={date} aria-label={`Valid ${date}`}>
          {days.size === 1 ? null : <h3>{dateLabel.format(new Date(date))}<span>Valid · UTC</span></h3>}
          <div className={time.choices}>
            {hours.map(({ hour, valid }) => {
              const state = states.get(hour) ?? "unknown";
              const description = `${formatUtc(valid)} · ${cacheLabels[state]}`;
              return <button type="button" key={hour} className={time.choice} data-hour-state={state}
                data-autofocus={hour === context.hour ? true : undefined} aria-pressed={hour === context.hour}
                aria-label={`${state === "failed" ? "Retry" : "Select"} forecast hour ${String(hour)}`}
                aria-description={description} title={description} onClick={() => {
                  useForecastStore.getState().setPlaying(false);
                  useForecastStore.getState().setHour(hour);
                  if (state === "failed") void download.retryHour(hour);
                  else done();
                }}>
                <strong>{forecastLabel(hour)}</strong>
                <small>{valid.slice(11, 13)}Z</small>
              </button>;
            })}
          </div>
        </section>
      ))}
    </div>
    <div className={time.range}>
      <span>Run <strong>{compactUtc(context.run)}</strong></span>
      <span>{context.hours.length} {context.hours.length === 1 ? "frame" : "frames"} · {forecastLabel(context.hours[0] ?? 0)}–{forecastLabel(context.hours.at(-1) ?? 0)}</span>
    </div>
    {comparing ? null : <div className={time.downloads}><ForecastDownloads download={download} /></div>}
  </>;
}
