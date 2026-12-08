import { CalendarDotsIcon, CaretLeftIcon, CaretRightIcon, DotsSixIcon, MagnifyingGlassIcon, XIcon } from "@phosphor-icons/react";
import { useId, useState, type CSSProperties, type ReactNode } from "react";
import { useForecastStore } from "../../stores/forecastStore";
import { IconAction } from "../../ui/Controls";
import type { useFrameDownload } from "../../map/useFrameDownload";
import { ForecastDownloads } from "../timeline/ForecastDownloads";
import type { ForecastContext } from "../forecast/useForecast";
import { useRunComparisonMode } from "../forecast/runComparison";
import type { ForecastModel } from "../../types/soundings";
import { addHours, compactUtc, forecastLabel, formatUtc, isNsslMpas, releaseTime, resolveModelRun, utcDate } from "../sounding/soundingTime";
import { isNamArchive, MODEL_REGIONS, modelRegion, NAM_ARCHIVE_NOTICE } from "../sounding/soundingQueries";
import styles from "./ForecastControls.module.css";
import { RunCalendar } from "./RunCalendar";

export type ForecastStep = "model" | "run" | "hour";
export const FORECAST_TITLES = { model: "Forecast model", run: "Model run", hour: "Forecast hour" } as const;
const MODEL_CATEGORIES = [...MODEL_REGIONS, "Ensemble"] as const;

function modelCategory(model: ForecastModel): (typeof MODEL_CATEGORIES)[number] {
  return model.key === "refs" || model.key.startsWith("refs-m") ? "Ensemble" : modelRegion(model);
}

export function ForecastDialog({ context, step, anchor, download, onClose }: {
  context: ForecastContext; step: ForecastStep; anchor: HTMLElement | null; download: ReturnType<typeof useFrameDownload>; onClose: () => void;
}): ReactNode {
  const comparing = useRunComparisonMode() !== null;
  const [query, setQuery] = useState("");
  const [selectedCategory, setSelectedCategory] = useState(() => modelCategory(context.model));
  const categoryName = useId();
  const archiveNoticeId = useId();
  const [date, setDate] = useState(context.run.slice(0, 10));
  const [calendarOpen, setCalendarOpen] = useState(false);
  const archivedModel = isNamArchive(context.model.key);
  const listedRunsOnly = isNsslMpas(context.model.key);
  const archiveRun = archivedModel || listedRunsOnly;
  const showRunNotice = archiveRun || !calendarOpen;
  const closeCalendar = (): void => { setCalendarOpen(false); document.getElementById("forecast-run-date")?.focus(); };
  const newestDate = (context.model.recentRuns[0] ?? context.model.suggestedRun).slice(0, 10);
  const listedDates = listedRunsOnly ? context.model.recentRuns.map((run) => run.slice(0, 10)) : [];
  const oldestDate = listedDates.at(-1) ?? "0001-01-01";
  const day = releaseTime(date, 0);
  const validDate = day !== null && date >= oldestDate && date <= newestDate;
  const previousDate = listedRunsOnly ? listedDates.find((listed) => listed < date)
    : validDate && date > oldestDate ? addHours(day, -24).slice(0, 10) : undefined;
  const nextDate = listedRunsOnly ? listedDates.findLast((listed) => listed > date)
    : validDate && date < newestDate ? addHours(day, 24).slice(0, 10) : undefined;
  const searching = query.trim().length > 0;
  const models = context.models.filter((model) => searching
    ? `${model.label} ${model.domain} ${modelCategory(model)}`.toLowerCase().includes(query.trim().toLowerCase())
    : modelCategory(model) === selectedCategory);
  const days = new Map<string, number[]>();
  const hourStates = new Map(download.hourStates.map(({ hour, state }) => [hour, state] as const));
  for (const hour of context.hours) {
    const validDate = utcDate(new Date(addHours(context.run, hour)));
    const hours = days.get(validDate) ?? [];
    hours.push(hour);
    days.set(validDate, hours);
  }
  const done = (): void => { onClose(); anchor?.focus(); };
  const chooseRun = (run: string): void => {
    useForecastStore.getState().setPlaying(false); useForecastStore.getState().setRun(run); done();
  };
  return <>
    <header className={styles.dialogHeader} data-popover-drag><IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move aria-description="Drag to move. Arrow keys move the popup; Home centers it on the screen." /><h2>{FORECAST_TITLES[step]}</h2>{step === "model" ? null : <span className={styles.badge}>{context.model.label}</span>}<IconAction icon={XIcon} size="sm" label="Close forecast setup" onClick={done} /></header>
    {step === "model" ? <>
      <fieldset className={styles.modelCategories} aria-label="Model category" data-selection-track="horizontal"
        style={{ "--selection-index": MODEL_CATEGORIES.indexOf(selectedCategory), "--model-category-count": MODEL_CATEGORIES.length } as CSSProperties}>
        {MODEL_CATEGORIES.map((category, index) => <label key={category} className={styles.categoryChoice}>
          <input type="radio" name={categoryName} aria-label={category} checked={!searching && selectedCategory === category}
            tabIndex={searching ? (index === 0 ? 0 : -1) : (selectedCategory === category ? 0 : -1)}
            onChange={() => { setSelectedCategory(category); setQuery(""); }} />
          <span>{category}</span><small aria-hidden="true">{context.models.filter((model) => modelCategory(model) === category).length}</small>
        </label>)}
      </fieldset>
      <div className={styles.search}>
        <MagnifyingGlassIcon className="icon-sm" aria-hidden="true" />
        <input data-autofocus type="search" aria-label="Search models" placeholder="Search all models" value={query} onChange={(event) => { setQuery(event.target.value); }} />
        {query.length > 0 ? <IconAction icon={XIcon} size="sm" label="Clear search" onClick={(event) => {
          setQuery("");
          event.currentTarget.parentElement?.querySelector("input")?.focus();
        }} /> : null}
      </div>
      {models.some((model) => isNamArchive(model.key))
        ? <p id={archiveNoticeId} className={styles.archiveNotice}>{NAM_ARCHIVE_NOTICE}</p>
        : null}
      <div key={searching ? query : selectedCategory} className={styles.dialogBody}>
        {models.length === 0 ? <div className={styles.empty}><p>No models found.</p></div> : <>
          <div className={styles.listHeading}>
            <span>{searching ? `${String(models.length)} ${models.length === 1 ? "result" : "results"}` : "Model"}</span>
            <span>Grid spacing</span>
          </div>
          <div className={styles.modelChoices} data-motion={searching ? undefined : "fade"}>
            {MODEL_CATEGORIES.map((category) => {
              const members = models.filter((model) => modelCategory(model) === category);
              if (category === "Ensemble") members.sort((left, right) => left.label.localeCompare(right.label));
              return members.length === 0 ? null : <section key={category} role="group" aria-label={category} className={styles.modelGroup}>
                {searching ? <h3>{category}<span>{members.length}</span></h3> : null}
                {members.map((model) => {
                  const archived = isNamArchive(model.key);
                  return <button key={model.key} aria-label={`Choose ${model.label}`} aria-describedby={archived ? archiveNoticeId : undefined}
                    type="button" className={styles.modelChoice} aria-pressed={model.key === context.model.key} title={model.notes} onClick={() => {
                      if (model.key !== context.model.key) useForecastStore.getState().setModel(model.key);
                      done();
                    }}>
                    <span className={styles.modelIdentity}>
                      <span className={styles.modelTitle}>
                        <strong>{model.label}</strong>
                        {archived ? <span className={styles.badge}>Archive</span> : null}
                      </span>
                      {!model.soundingsAvailable ? <small>Maps only</small> : category === "Regional" ? <small>{model.domain}</small> : null}
                    </span>
                    <span className={styles.modelResolution}>{model.gridSpacingKm === null ? "—" : `${String(model.gridSpacingKm)} km`}</span>
                  </button>;
                })}
              </section>;
            })}
          </div>
        </>}
      </div>
      <footer className={styles.pickerFooter}><span>Selected <strong>{context.model.label}</strong></span><span>{modelCategory(context.model)}</span></footer>
    </> : step === "run" ? <>
      <div className={styles.dateSection}>
        <label className={styles.name} htmlFor="forecast-run-date">Run date · UTC</label>
        <div className={styles.dateRow}>
          <IconAction icon={CaretLeftIcon} size="sm" label="Previous run date" disabled={previousDate === undefined} onClick={() => { if (previousDate !== undefined) setDate(previousDate); }} />
          <button data-autofocus id="forecast-run-date" type="button" className={styles.dateButton} aria-label="Run date · UTC"
            aria-describedby={showRunNotice ? archiveNoticeId : undefined} aria-expanded={calendarOpen} onClick={() => { setCalendarOpen(!calendarOpen); }}>
            <CalendarDotsIcon className="icon-sm" aria-hidden="true" />
            <span>{day === null ? date : new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }).format(new Date(day))}</span>
            <small>UTC</small>
          </button>
          <IconAction icon={CaretRightIcon} size="sm" label="Next run date" disabled={nextDate === undefined} onClick={() => { if (nextDate !== undefined) setDate(nextDate); }} />
        </div>
        {calendarOpen ? null : <button className={styles.latestRun} type="button"
          aria-label={archivedModel ? "Use latest archived run" : "Use latest suggested run"} onClick={() => { chooseRun(context.model.suggestedRun); }}>
          <span>{archivedModel ? "Latest archived run" : "Latest suggested"}</span>
          <strong>{compactUtc(context.model.suggestedRun)}</strong>
          <CaretRightIcon className="icon-sm" aria-hidden="true" />
        </button>}
      </div>
      {calendarOpen ? null : <div className={styles.listHeading}><span>Cycle · UTC</span><span>Forecast range</span></div>}
      <div className={styles.dialogBody}>
        {calendarOpen ? <RunCalendar key={date} value={date} min={oldestDate} max={newestDate} onChange={setDate} onClose={closeCalendar} /> : <>
        {!validDate ? <p className={styles.hint} role="status">Choose a valid date on or before {newestDate}.</p> : null}
        {listedRunsOnly && validDate && !listedDates.includes(date) ? <p className={styles.hint} role="status">No published runs on this date.</p> : null}
        <div className={styles.runChoices}>{context.model.cycles.map((cycle) => {
          const run = releaseTime(date, cycle);
          const disabled = !validDate || run === null || resolveModelRun(context.model, run) !== run;
          const publishing = !archiveRun && run !== null && run > context.model.suggestedRun;
          return <button type="button" key={cycle} aria-label={run === null ? `${String(cycle).padStart(2, "0")}Z cycle` : `Run ${compactUtc(run)}`} className={styles.choice} aria-pressed={run === context.run} disabled={disabled}
            title={disabled ? (archiveRun ? "Cycle unavailable" : "Cycle has not occurred") : publishing ? "May still be publishing" : formatUtc(run)} onClick={() => { if (run !== null) chooseRun(run); }}>
            <strong>{String(cycle).padStart(2, "0")}Z</strong><small>{disabled ? "—" : publishing ? "Pending" : forecastLabel(context.model.maxForecastHours[cycle] ?? 0)}</small>
          </button>;
        })}</div></>}
      </div>
      {showRunNotice ? <footer id={archiveNoticeId} className={styles.pickerFooter}>
        {archivedModel ? NAM_ARCHIVE_NOTICE : listedRunsOnly ? context.model.notes : "Choose a cycle to load. Archive coverage varies by model and date; recent cycles may still be publishing."}
      </footer> : null}
    </> : <>
      <div className={styles.selectionSummary}><span><strong>{forecastLabel(context.hour)}</strong><small>Selected hour</small></span><span><strong>{formatUtc(context.validTime)}</strong><small>Valid · UTC</small></span></div>
      <div className={styles.dialogBody}>{[...days].map(([validDate, hours]) => <section className={styles.hourDay} key={validDate} aria-label={`Valid ${validDate}`}>
        <h3>{validDate}<span>Valid · UTC</span></h3><div className={styles.hourChoices}>
          {hours.map((hour) => {
            const state = hourStates.get(hour) ?? "unknown";
            const status = state === "cached" ? "Downloaded or cached" : state === "loading" ? "Downloading" : state === "failed" ? "Download failed. Select to retry" : state === "missing" ? "Not cached or unavailable for this run" : "Cache status unknown";
            return <button type="button" key={hour} data-autofocus={hour === context.hour ? true : undefined} data-hour-state={state}
              aria-label={`${state === "failed" ? "Retry" : "Select"} forecast hour ${String(hour)}`} aria-description={status}
              title={`${formatUtc(addHours(context.run, hour))} · ${status}`} className={styles.choice} aria-pressed={hour === context.hour} onClick={() => {
                useForecastStore.getState().setPlaying(false); useForecastStore.getState().setHour(hour);
                if (state === "failed") void download.retryHour(hour);
                else done();
              }}><strong>{forecastLabel(hour)}</strong><small>{addHours(context.run, hour).slice(11, 13)}Z</small></button>;
          })}
        </div>
      </section>)}</div>
      <footer className={styles.pickerFooter}>{compactUtc(context.run)} run · {context.hours.length} frames · {forecastLabel(context.hours[0] ?? 0)}–{forecastLabel(context.hours.at(-1) ?? 0)}</footer>
      {comparing ? null : <ForecastDownloads download={download} />}
    </>}
  </>;
}
