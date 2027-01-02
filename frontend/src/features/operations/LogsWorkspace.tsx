import { CaretDownIcon, CheckIcon, CopyIcon, DownloadSimpleIcon, InfoIcon, MagnifyingGlassIcon, TerminalWindowIcon, TrashIcon, WarningCircleIcon, WarningIcon, XIcon } from "@phosphor-icons/react";
import { useState, type CSSProperties, type ReactNode } from "react";
import { Notice } from "../../components/Notice";
import { formatDiagnosticSummary } from "../../lib/diagnostics";
import { MAX_LOG_ENTRIES, useLogStore, type LogEntry, type LogLevel } from "../../stores/logStore";
import { Action, EmptyPanel, IconAction } from "../../ui/Controls";
import { HealthIndicator } from "../toolbar/HealthIndicator";
import { eventSummary, sourceLabel } from "./logDisplay";
import styles from "./LogsWorkspace.module.css";

const LEVELS = [{ value: "all", label: "All Events" }, { value: "error", label: "Errors" }, { value: "warning", label: "Warnings" }, { value: "info", label: "Info" }] as const;
const SEVERITY = {
  error: { icon: WarningCircleIcon, label: "Error" },
  warning: { icon: WarningIcon, label: "Warning" },
  info: { icon: InfoIcon, label: "Info" },
};

const milliseconds = new Intl.NumberFormat("en-US");

function EventDetails({ entry }: { entry: LogEntry }): ReactNode {
  const { request, source, time, message, detail } = entry;
  const durationMs = request?.durationMs;
  return <details className={styles.event} data-motion="details">
    <summary>
      <span>{eventSummary(entry)}</span>
      {durationMs === undefined ? null : <span className={styles.duration} title={message}>
        <span className={styles.track} aria-hidden="true" style={{ "--elapsed": durationMs } as CSSProperties} />
        {milliseconds.format(durationMs)} ms
      </span>}
      <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
    </summary>
    <div className={styles.detail}>
      {durationMs === undefined ? null : <p>{message}</p>}
      {detail ? <p>{detail}</p> : null}
      <code>{source} · {time}</code>
    </div>
  </details>;
}

export function LogsWorkspace(): ReactNode {
  const entries = useLogStore((state) => state.entries);
  const [level, setLevel] = useState<LogLevel | "all">("all");
  const [search, setSearch] = useState("");
  const [exportError, setExportError] = useState("");
  const [copyStatus, setCopyStatus] = useState<{ entryId: number; state: "copying" | "copied" | "error" } | null>(null);
  const query = search.trim().toLowerCase().replaceAll("_", " ").replace(/(\d),(?=\d{3}\b)/g, "$1");
  const counts = { all: 0, error: 0, warning: 0, info: 0 };
  const filtered: LogEntry[] = [];
  let longestMs: number | undefined;
  for (const entry of entries) {
    if (query) {
      const searchable = `${entry.source} ${entry.message} ${entry.detail} ${entry.time} ${entry.request ? eventSummary(entry) : ""}`;
      if (!searchable.toLowerCase().replaceAll("_", " ").includes(query)) continue;
    }
    counts.all++;
    counts[entry.level]++;
    if (level !== "all" && level !== entry.level) continue;
    if (entry.request) longestMs = Math.max(longestMs ?? 0, entry.request.durationMs);
    filtered.push(entry);
  }
  const copyEntry = copyStatus === null ? undefined : filtered.find((item) => item.id === copyStatus.entryId);
  const copyDiagnostic = async (entry: LogEntry): Promise<void> => {
    setCopyStatus({ entryId: entry.id, state: "copying" });
    try {
      await navigator.clipboard.writeText(formatDiagnosticSummary(entry.time, entry.diagnostic));
      if (useLogStore.getState().entries.some((item) => item.id === entry.id)) {
        setCopyStatus({ entryId: entry.id, state: "copied" });
      }
    } catch {
      if (useLogStore.getState().entries.some((item) => item.id === entry.id)) {
        setCopyStatus({ entryId: entry.id, state: "error" });
      }
    }
  };
  const exportLogs = (): void => {
    try {
      const text = filtered.map((entry) => `${entry.time} [${entry.level.toUpperCase()}] ${entry.source}: ${entry.message}${entry.detail ? `\n  ${entry.detail}` : ""}`).join("\n");
      const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
      const link = document.createElement("a");
      link.href = url; link.download = `sharppy-session-${new Date().toISOString().slice(0, 10)}.log`;
      document.body.append(link); link.click(); link.remove();
      window.setTimeout(() => { URL.revokeObjectURL(url); }, 1000);
      setExportError("");
    } catch { setExportError("The log could not be exported. Try again."); }
  };
  return <div className={styles.page}>
    <header className={styles.heading}>
      <TerminalWindowIcon className="icon" aria-hidden="true" /><h1>Logs</h1>
      <HealthIndicator />
      <Action className={styles.export} aria-label="Export View" title="Export View" onClick={exportLogs} disabled={filtered.length === 0}>
        <DownloadSimpleIcon className="icon" aria-hidden="true" /><span>Export View</span>
      </Action>
      <IconAction icon={TrashIcon} size="sm" label="Clear session log" className={styles.clear} disabled={entries.length === 0}
        onClick={() => { useLogStore.getState().clear(); setCopyStatus(null); setExportError(""); }} />
    </header>
    <div className={styles.tools}>
      <div className={styles.filters} role="group" aria-label="Log level">
        {LEVELS.map(({ value, label }) => <button key={value} type="button" aria-pressed={level === value}
          onClick={() => { setLevel(value); }}>{label}<span aria-hidden="true">{counts[value]}</span></button>)}
      </div>
      <label className={styles.search}>
        <MagnifyingGlassIcon className="icon" aria-hidden="true" />
        <input type="search" aria-label="Search logs" placeholder="Search logs" value={search}
          onChange={(event) => { setSearch(event.currentTarget.value); }} />
      </label>
    </div>
    <div className={styles.feedback}>
      {exportError ? <Notice tone="danger" role="alert" icon={DownloadSimpleIcon} title="Log export failed" message={exportError}
        actions={<Action onClick={exportLogs} disabled={filtered.length === 0}>Export Log Again</Action>} /> : null}
      {copyEntry === undefined || copyStatus === null ? null : copyStatus.state === "error"
        ? <Notice tone="danger" role="alert" icon={CopyIcon} title="Diagnostic copy unavailable"
          message="Clipboard access was refused. Try copying again or export the log."
          actions={<Action onClick={() => { void copyDiagnostic(copyEntry); }}>Copy Again</Action>} />
        : <p role="status" className={styles.copyNotice} data-feedback={copyStatus.state === "copying" ? "loading" : undefined}>
          {copyStatus.state === "copying" ? "Copying diagnostic summary…" : "Diagnostic summary copied."}
        </p>}
    </div>
    <div className={styles.logBody} data-empty={filtered.length === 0}>
      {filtered.length === 0
        ? <EmptyPanel icon={TerminalWindowIcon} title={entries.length === 0 ? "No Events Yet" : "No Matching Events"}
          message={entries.length === 0 ? "New requests and errors will appear here." : "Try a different level or search term."}>
          {entries.length === 0 ? null : <Action onClick={() => { setLevel("all"); setSearch(""); }}>
            <XIcon className="icon-sm" aria-hidden="true" />Reset Filters
          </Action>}
        </EmptyPanel>
        : <table className={styles.table} aria-label="Session events" style={{ "--longest": longestMs || 1 } as CSSProperties}>
          <thead><tr>
            <th scope="col">Time · UTC</th><th scope="col">Level</th><th scope="col">Source</th>
            <th scope="col"><div className={styles.eventHeading}>Event
              {longestMs !== undefined ? <span title="Bars compare request times in this view">Duration</span> : null}
            </div></th>
          </tr></thead>
          <tbody>{filtered.map((entry) => {
            const { icon: Icon, label } = SEVERITY[entry.level];
            const copying = copyStatus?.entryId === entry.id && copyStatus.state === "copying";
            return <tr key={entry.id} data-level={entry.level}>
              <td><time dateTime={entry.time} title={entry.time}>{entry.time.slice(11, 19)}</time></td>
              <td><span className={styles.level}><Icon className="icon-sm" aria-hidden="true" />{label}</span></td>
              <td className={styles.source} title={entry.source}>{sourceLabel(entry.source)}</td>
              <td><div className={styles.eventRow}>
                <EventDetails entry={entry} />
                {entry.level === "info" ? null : <IconAction icon={CopyIcon} size="sm" label="Copy diagnostic summary"
                  alternateIcon={{ icon: CheckIcon, active: copyStatus?.entryId === entry.id && copyStatus.state === "copied" }}
                  loading={copying} disabled={copyStatus?.state === "copying"} onClick={() => { void copyDiagnostic(entry); }} />}
              </div></td>
            </tr>;
          })}</tbody>
        </table>}
    </div>
    <footer className={styles.footer}>
      <span role="status">{filtered.length} of {entries.length} events</span>
      <span><span className={styles.zone}>UTC · </span>Newest first<span className={styles.retention}> · Last {MAX_LOG_ENTRIES} events · Clears on reload</span></span>
    </footer>
  </div>;
}
