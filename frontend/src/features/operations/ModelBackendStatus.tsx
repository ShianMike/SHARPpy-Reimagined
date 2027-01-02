import { useQueries } from "@tanstack/react-query";
import { ArrowClockwiseIcon, CaretDownIcon } from "@phosphor-icons/react";
import { useRef, useState, type ReactNode } from "react";
import { useBackendClient, useBackendHealth } from "../../lib/backend/BackendProvider";
import type { ForecastModel, ModelStatus } from "../../types/soundings";
import { Action } from "../../ui/Controls";
import { useModelCatalog } from "../sounding/soundingQueries";
import { compactUtc, forecastLabel, formatUtc } from "../sounding/soundingTime";
import { SoundingErrorNotice } from "../sounding/SoundingErrorNotice";
import styles from "./ModelBackendStatus.module.css";

const LABELS: Record<ModelStatus["state"] | "error" | "checking" | "waiting", string> = {
  available: "Available", partial: "Partial", unavailable: "Not found", unknown: "Unconfirmed",
  configured: "Configured", error: "Check failed", checking: "Checking…", waiting: "Waiting",
};
const FILTERS = [
  { key: "all", label: "All Models", short: "All" },
  { key: "available", label: "Available", short: "Available" },
  { key: "attention", label: "Needs Attention", short: "Attention" },
] as const;

export function ModelBackendStatus({ models, open = true }: { models: readonly ForecastModel[]; open?: boolean }): ReactNode {
  const client = useBackendClient();
  const health = useBackendHealth();
  const catalog = useModelCatalog({ enabled: false });
  const [filter, setFilter] = useState<(typeof FILTERS)[number]["key"]>("all");
  const list = useRef<HTMLUListElement>(null);
  const enabled = open && health.data?.bridge.status === "up";
  const queries = useQueries({ queries: models.map((model) => ({
    queryKey: ["models", "status", model.key, model.suggestedRun, model.defaultForecastHour],
    queryFn: () => client.getModelStatus(model.key, model.suggestedRun, model.defaultForecastHour),
    enabled, staleTime: 2 * 60_000, retry: false, refetchOnWindowFocus: false,
  })) });
  const checking = catalog.isFetching || queries.some((query) => query.isFetching);
  const rows = models.map((model, index) => {
    const query = queries[index];
    const status = query?.data;
    // Keep the last result visible during refresh so filtered rows stay in place.
    const state = query?.isError ? "error" : status?.state ?? (query?.isFetching ? "checking" : "waiting");
    const label = LABELS[state];
    const attention = ["partial", "unavailable", "unknown", "error"].includes(state);
    return { model, query, status, state, label, attention };
  });
  const counts = { all: rows.length, available: rows.filter((row) => row.state === "available").length, attention: rows.filter((row) => row.attention).length };
  const visible = rows.filter((row) => filter === "all" || (filter === "attention" ? row.attention : row.state === "available"));
  const checked = queries.filter((query) => !query.isFetching && (query.data !== undefined || query.isError)).length;
  return <section className={styles.backends} aria-label="Model backends">
    <div className={styles.toolbar}>
      <div className={styles.filters} role="group" aria-label="Filter model statuses">
        {FILTERS.map((item) => <button key={item.key} type="button" aria-label={item.label} aria-pressed={filter === item.key}
          onClick={() => { setFilter(item.key); if (list.current) list.current.scrollTop = 0; }}>
          <span>{item.label}</span><span>{item.short}</span><span aria-hidden="true">{counts[item.key]}</span>
        </button>)}
      </div>
      <button className={styles.refresh} type="button" aria-label="Refresh statuses" disabled={!enabled || checking}
        onClick={() => {
          // MPAS runs can be absent from the original list until NOAA publishes the archives.
          void catalog.refetch({ cancelRefetch: false });
          for (const query of queries) void query.refetch();
        }}>
        <ArrowClockwiseIcon className="icon-sm" aria-hidden="true" />
        <span>Refresh</span>
      </button>
    </div>
    <div className={styles.columns} aria-hidden="true">
      <span>Model</span><span>Provider</span><span>Run · UTC</span><span>Hour</span><span>Status</span>
    </div>
    <ul className={styles.list} aria-label="Model backend statuses" ref={list}>
      {visible.map(({ model, query, status, state, label }) => <li key={model.key}>
        <details className={styles.model} onToggle={({ currentTarget }) => {
          if (currentTarget.open && currentTarget.clientHeight) currentTarget.scrollIntoView({ block: "nearest" });
        }}>
          <summary>
            <strong>{model.label}</strong>
            <span className={styles.provider} title={status?.provider}>{status?.provider ?? "—"}</span>
            <span className={styles.run}>
              <time dateTime={model.suggestedRun} title={formatUtc(model.suggestedRun)}>{compactUtc(model.suggestedRun)}</time>
              <span>{forecastLabel(model.defaultForecastHour)}</span>
            </span>
            <span className={styles.state} data-state={state}><i aria-hidden="true" />{label}</span>
            <CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
          </summary>
          <div className={styles.detail}>
            {status === undefined ? null : <strong>{status.provider}</strong>}
            {query?.isError ? <SoundingErrorNotice error={query.error} operation="get_model_status"
              onRetry={() => { void query.refetch(); }} busy={query.isFetching} testId={`model-status-error-${model.key}`} />
              : <p>{status?.message ?? "Waiting for a provider check."}</p>}
            {status === undefined ? null : <div className={styles.checked}>
              <span>{query?.isError ? "Previous result" : "Last checked"} <time dateTime={status.checkedAt} title={formatUtc(status.checkedAt)}>{status.checkedAt.slice(11, 19)} UTC</time></span>
              {query?.isError ? null : <button className={styles.refresh} type="button" aria-label={`Recheck ${model.label}`}
                disabled={!enabled || query?.isFetching} onClick={() => { void query?.refetch(); }}>
                <ArrowClockwiseIcon className="icon-sm" aria-hidden="true" />{query?.isFetching ? "Checking…" : "Check Again"}
              </button>}
            </div>}
          </div>
        </details>
      </li>)}
    </ul>
    {visible.length === 0 ? <div className={styles.empty} data-feedback={checking ? "loading" : undefined}>
      <p>{checking ? "Checks are still running. Results will appear here." : "No models match this filter."}</p>
      <Action onClick={() => { setFilter("all"); }}>Show All Models</Action>
    </div> : null}
    <div className={styles.foot}>
      <span role="status" data-feedback={checking ? "loading" : undefined}>
        {!enabled ? "Waiting for the backend" : catalog.isFetching ? "Refreshing model list…" : `${String(checked)} of ${String(models.length)} checked`}
      </span>
      {catalog.isRefetchError
        ? <span role="alert" data-feedback="warning">Model list refresh failed. Showing the previous list.</span>
        : <span>“Configured” means the provider checks availability when you open a sounding.</span>}
    </div>
  </section>;
}
