import { ArrowRightIcon, CaretDownIcon, PulseIcon, StackIcon, WarningCircleIcon, WarningIcon } from "@phosphor-icons/react";
import { useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { useAppStore } from "../../stores/appStore";
import { useLogStore, type LogEntry } from "../../stores/logStore";
import type { ForecastModel } from "../../types/soundings";
import { ModelBackendStatus } from "./ModelBackendStatus";
import { eventSummary, sourceLabel } from "./logDisplay";
import styles from "./OverviewDiagnostics.module.css";

type Panel = "models" | "activity";
const elapsed = new Intl.NumberFormat("en-US");

function Activity({ entries }: { entries: readonly LogEntry[] }): ReactNode {
  const recent = entries.slice(0, 5);
  const error = entries.find((entry) => entry.level === "error");
  const earlierError = error !== undefined && !recent.includes(error);
  if (earlierError) recent.push(error);
  return <>
    <div className={styles.activityHeader}>
      <span><span>Latest Events · </span>UTC</span>
      <button type="button" onClick={() => { useAppStore.getState().setActiveWorkspace("status"); }}>
        View Logs <ArrowRightIcon className="icon-sm" aria-hidden="true" />
      </button>
    </div>
    {entries.length === 0 ? <p className={styles.empty}>No activity recorded yet.</p> :
      <ol className={styles.events} aria-label="Latest Events">
        {recent.map((entry) => {
          const Icon = entry.level === "error" ? WarningCircleIcon : entry.level === "warning" ? WarningIcon : PulseIcon;
          const source = sourceLabel(entry.source);
          return <li key={entry.id} data-level={entry.level}>
            <time dateTime={entry.time}>{entry.time.slice(11, 19)}</time>
            <strong><Icon className="icon-sm" aria-label={entry.level} /><span>{earlierError && entry === error ? "Last error · " : ""}{source}</span></strong>
            <span>{eventSummary(entry)}</span>
            {entry.request ? <small>{elapsed.format(entry.request.durationMs)} ms</small> : null}
          </li>;
        })}
      </ol>}
  </>;
}

export function OverviewDiagnostics({ models }: { models: readonly ForecastModel[] | undefined }): ReactNode {
  const [panel, setPanel] = useState<Panel | null>(null);
  const [visited, setVisited] = useState(false);
  const entries = useLogStore((state) => state.entries);
  const region = useRef<HTMLDivElement>(null);
  const id = useId();
  const soundings = models?.filter((model) => model.soundingsAvailable).length ?? 0;
  const errors = entries.filter((entry) => entry.level === "error").length;
  const warnings = entries.filter((entry) => entry.level === "warning").length;
  const history = entries.slice(0, 21).reverse();
  const maxDuration = Math.max(1, ...history.map((entry) => entry.request?.durationMs ?? 0));
  const toggle = (next: Panel): void => {
    if (next === "models") setVisited(true);
    setPanel((current) => current === next ? null : next);
  };

  useLayoutEffect(() => {
    if (panel !== null && region.current?.clientHeight) region.current.scrollIntoView({ block: "nearest" });
  }, [panel]);

  return <div ref={region} className={styles.tray}>
    {models === undefined ? null : <button type="button" aria-expanded={panel === "models"} aria-controls={id + "-models"}
      aria-labelledby={id + "-models-label"} aria-describedby={id + "-models-info"} onClick={() => { toggle("models"); }}>
      <StackIcon className="icon" aria-hidden="true" />
      <span className={styles.copy}>
        <strong id={id + "-models-label"}>Model Availability</strong>
        <span id={id + "-models-info"}>{soundings} with soundings · <span>{models.length - soundings} maps only</span></span>
      </span>
      <span className={styles.matrix} aria-hidden="true" title="One square per model. Highlighted models support soundings.">
        {models.map((model) => <i key={model.key} data-profile={model.soundingsAvailable} />)}
      </span>
      <CaretDownIcon className="icon-sm chevron" aria-hidden="true" />
    </button>}
    {models === undefined ? null : <div id={id + "-models"} className={styles.panel} hidden={panel !== "models"}>
      {visited ? <ModelBackendStatus models={models} open={panel === "models"} /> : null}
    </div>}
    <button type="button" aria-expanded={panel === "activity"} aria-controls={id + "-activity"}
      aria-labelledby={id + "-activity-label"} aria-describedby={id + "-activity-info"} onClick={() => { toggle("activity"); }}>
      <PulseIcon className="icon" aria-hidden="true" />
      <span className={styles.copy}>
        <strong id={id + "-activity-label"}>Recent Activity</strong>
        <span id={id + "-activity-info"}>{entries.length} {entries.length === 1 ? "event" : "events"}
          {errors > 0 ? <> · <span data-level="error">{errors} {errors === 1 ? "error" : "errors"}</span></> : null}
          {warnings > 0 ? <> · <span data-level="warning">{warnings} {warnings === 1 ? "warning" : "warnings"}</span></> : null}
        </span>
      </span>
      <span className={styles.history} aria-hidden="true" title="Recent request times and issues, newest on the right">
        {history.map((entry) => <i key={entry.id} data-level={entry.level}
          style={{ "--duration": (entry.request?.durationMs ?? 0) / maxDuration } as CSSProperties} />)}
      </span>
      <CaretDownIcon className="icon-sm chevron" aria-hidden="true" />
    </button>
    <div id={id + "-activity"} className={styles.panel} hidden={panel !== "activity"}>
      {panel === "activity" ? <Activity entries={entries} /> : null}
    </div>
  </div>;
}
