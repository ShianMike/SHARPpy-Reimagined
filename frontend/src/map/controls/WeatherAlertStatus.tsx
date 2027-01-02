import { OverlayErrorNotice } from "./OverlayErrorNotice";
import { formatUtc } from "../../features/sounding/soundingTime";
import { useWeatherTime } from "../../features/tracking/useWeatherTime";
import { useWeatherAlerts } from "../weatherAlertsQuery";
import styles from "./LayerPanel.module.css";

export function WeatherAlertStatus({ kind }: { kind: "warning" | "watch" }) {
  const alerts = useWeatherAlerts(useWeatherTime(), true);
  const count = alerts.data?.alerts.filter((alert) => alert.kind === kind).length ?? 0;
  const label = count === 1 ? kind : kind === "watch" ? "watches" : "warnings";
  return <div className={styles.extra}>
    {alerts.isError ? <OverlayErrorNotice error={alerts.error} operation="get_weather_alerts" onRetry={() => { void alerts.refetch(); }} busy={alerts.isFetching} testId="weather-alerts-error" /> : null}
    {alerts.data === undefined && !alerts.isError ? <p className={styles.hint} data-feedback="loading">Checking NWS {label}…</p> : null}
    {alerts.data === undefined ? null : <p className={styles.hint} data-testid={`${kind}-shown`}>
      {alerts.isPrevious ? `${String(count)} ${label} shown` : `${String(count)} active ${label}`} · NWS · checked {formatUtc(alerts.data.fetchedAt)}. Click an area to read the full NWS bulletin.
    </p>}
    <p className={styles.hint}>NWS updates about every 5 minutes. Past alerts are available for snapshots cached during this session.</p>
  </div>;
}
