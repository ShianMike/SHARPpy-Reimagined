import { CheckIcon, ClockCounterClockwiseIcon, MagnifyingGlassIcon, XIcon } from "@phosphor-icons/react";
import { useId, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { ForecastModel } from "../../types/soundings";
import { IconAction } from "../../ui/Controls";
import { modelDisplay } from "../sounding/modelDisplay";
import { isNamArchive, MODEL_CATEGORIES, modelCategory, NAM_ARCHIVE_NOTICE } from "../sounding/soundingQueries";
import styles from "./ForecastModelPicker.module.css";

export function ForecastModelPicker({ models, selected, onChoose }: {
  models: readonly ForecastModel[];
  selected: ForecastModel;
  onChoose: (model: ForecastModel) => void;
}): ReactNode {
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState(() => modelCategory(selected));
  const categoryName = useId();
  const archiveNoticeId = useId();
  const search = useRef<HTMLInputElement>(null);
  const term = query.trim().toLowerCase();
  const groups = MODEL_CATEGORIES.map((name) => {
    const members = models.filter((model) => modelCategory(model) === name);
    const matches = term === "" ? (category === name ? members : []) : members.filter((model) =>
      `${model.label} ${model.domain} ${name}`.toLowerCase().includes(term));
    return { name, count: members.length, matches };
  });
  const results = groups.flatMap(({ matches }) => matches);

  return <>
    <div className={styles.search}>
      <MagnifyingGlassIcon className="icon" aria-hidden="true" />
      <input ref={search} data-autofocus type="search" aria-label="Search models" placeholder="Search all models"
        value={query} onChange={(event) => { setQuery(event.target.value); }} />
      <span role="status">{term === "" ? null : `${String(results.length)} ${results.length === 1 ? "result" : "results"}`}</span>
      {query === "" ? null : <IconAction icon={XIcon} size="sm" label="Clear search" onClick={() => {
        setQuery("");
        search.current?.focus();
      }} />}
    </div>
    <fieldset className={styles.categories} aria-label="Model category" data-selection-track="horizontal"
      style={{ "--selection-index": MODEL_CATEGORIES.indexOf(category) } as CSSProperties}>
      {groups.map(({ name, count }, index) => <label key={name}>
        <input type="radio" name={categoryName} aria-label={name} checked={term === "" && category === name}
          tabIndex={(term === "" ? category === name : index === 0) ? 0 : -1}
          onChange={() => { setCategory(name); setQuery(""); }} />
        {name}<small aria-hidden="true">{count}</small>
      </label>)}
    </fieldset>
    <div className={styles.results} key={term || category}>
      {results.length === 0 ? <p className={styles.empty}>No models found.</p> : null}
      {groups.map(({ name, matches }) => matches.length === 0 ? null : (
        <section key={name} aria-label={name} role="group" className={styles.group}>
          {term === "" ? null : <h3>{name}<span>{matches.length}</span></h3>}
          {matches.map((model) => {
            const current = model.key === selected.key;
            const archived = isNamArchive(model.key);
            const availability = archived ? "Archive" : !model.soundingsAvailable ? "Maps only" : null;
            const { grid, name: modelName } = modelDisplay(model);
            const spacing = grid ?? "—";
            return <button key={model.key} type="button" className={styles.row}
              aria-pressed={current}
              aria-label={`Choose ${model.label}`} aria-describedby={archived ? archiveNoticeId : undefined}
              aria-description={`${availability === null ? "" : availability + ". "}Grid spacing ${spacing}`}
              title={model.notes} onClick={() => { onChoose(model); }}>
              <span className={styles.identity}>
                <strong>{modelName}{current ? <CheckIcon className="icon-sm" weight="bold" aria-hidden="true" /> : null}</strong>
                {(name === "Regional" && model.soundingsAvailable) || name === "Ensemble" ? <small>{model.domain}</small> : null}
              </span>
              {availability === null ? null : <span className={styles.availability}>{availability}</span>}
              <span className={styles.grid} title="Grid spacing">{spacing}</span>
            </button>;
          })}
        </section>
      ))}
      {results.some((model) => isNamArchive(model.key)) ? <div className={styles.notice}>
        <ClockCounterClockwiseIcon className="icon" aria-hidden="true" />
        <p id={archiveNoticeId}>{NAM_ARCHIVE_NOTICE}</p>
      </div> : null}
    </div>
    {results.some((model) => model.key === selected.key) ? null : <footer className={styles.current}>
      <span>Selected</span><strong>{selected.label}</strong><span>{modelCategory(selected)}</span>
    </footer>}
  </>;
}
