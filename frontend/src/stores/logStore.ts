import { create } from "zustand";
import { diagnosticMetadata, type DiagnosticInput, type DiagnosticMetadata } from "../lib/diagnostics";

export type LogLevel = "info" | "warning" | "error";
const REQUEST_FIELDS = ["product", "model", "runTime", "forecastHour", "validTime"] as const;
interface RequestLog {
  durationMs: number;
  parameters: readonly { key: typeof REQUEST_FIELDS[number]; value: string }[];
}
export interface LogEntry {
  id: number;
  time: string;
  level: LogLevel;
  source: string;
  message: string;
  detail: string;
  request?: RequestLog;
  diagnostic?: DiagnosticMetadata;
}

export const MAX_LOG_ENTRIES = 500;
// shortcut: keep a bounded log for this session; use the desktop log file for older backend history.
export const useLogStore = create<{ entries: readonly LogEntry[]; nextId: number; clear: () => void }>((set) => ({
  entries: [], nextId: 1,
  clear: () => { set({ entries: [] }); },
}));

function append(entry: Omit<LogEntry, "id" | "time">): void {
  useLogStore.setState(({ nextId, entries }) => ({
    nextId: nextId + 1,
    entries: [{ ...entry, id: nextId, time: new Date().toISOString() }, ...entries].slice(0, MAX_LOG_ENTRIES),
  }));
}

export function recordLog(level: LogLevel, source: string, message: string, detail = "", diagnostic?: DiagnosticInput): void {
  append({
    level, source, message: message.slice(0, 4000), detail: detail.slice(0, 8000),
    ...(level === "info" ? {} : { diagnostic: diagnosticMetadata(source, diagnostic) }),
  });
}

export function recordCompletedRequest(source: string, durationMs: number, args?: Readonly<Record<string, unknown>>): void {
  // Keep only the forecast fields permitted in the session log. Never retain the request payload.
  const parameters = REQUEST_FIELDS.flatMap((key) => {
    const value = args?.[key];
    return typeof value === "string" || typeof value === "number" ? [{ key, value: String(value) }] : [];
  });
  append({
    level: "info", source, message: `Request completed in ${String(durationMs)} ms`,
    detail: parameters.map(({ key, value }) => `${key}: ${value}`).join(" · ").slice(0, 8000),
    request: { durationMs, parameters },
  });
}

/** Install once at startup, before requests and rendering can fail. */
export function startSessionLog(): () => void {
  recordLog("info", "Workspace", "Session started");
  const onError = (event: ErrorEvent): void => { recordLog("error", "Application", event.message || "An application error occurred", event.filename ? `${event.filename}:${String(event.lineno)}` : ""); };
  const onRejection = (event: PromiseRejectionEvent): void => {
    // Backend failures have already been recorded by the shared client.
    if (event.reason instanceof Error && event.reason.name === "BackendFailure") return;
    recordLog("error", "Application", event.reason instanceof Error ? event.reason.message : "An operation failed unexpectedly");
  };
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);
  return () => { window.removeEventListener("error", onError); window.removeEventListener("unhandledrejection", onRejection); };
}
