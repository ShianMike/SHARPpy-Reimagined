import type { CSSProperties, ReactNode } from "react";
import { RadarScale } from "../../features/tracking/RadarScale";
import { SoundingErrorNotice } from "../../features/sounding/SoundingErrorNotice";
import { OverlayErrorNotice } from "./OverlayErrorNotice";
import { useWeatherTime } from "../../features/tracking/useWeatherTime";
import { formatUtc } from "../../features/sounding/soundingTime";
import { panelLayers, panelWeather, panelReports, useMapStore } from "../../stores/mapStore";
import type { StationAvailability } from "../../types/contracts";
import { bandDescription, satelliteSelection } from "../../types/satellite";
import { OUTLOOK_KEYS, type OutlookKey } from "../../types/map";
import { LAYER_REGISTRY } from "../layers/descriptors";
import type { OrderableLayerId } from "../layers/registry";
import { SYMBOL_PATHS } from "../layers/StormReportLayer";
import { useSatelliteFrame, useSpcOutlooks, useStormReports, useWpcOutlook } from "../mapQueries";
import { usePanelField } from "../panelField";
import { useWeatherAlerts } from "../weatherAlertsQuery";
import { FieldLegend } from "./FieldLegend";
import { Legend } from "./Legend";
import { SurfacePlotControls } from "./SurfacePlotControls";
import { SpotterNetworkStatus } from "./SpotterNetworkStatus";
import styles from "./Legend.module.css";

const REPORT_TYPES = [
  { category: "h", symbol: "diamond", label: "Hail" },
  { category: "g", symbol: "circle", label: "Wind gust" },
  { category: "d", symbol: "square", label: "Wind damage" },
  { category: "t", symbol: "triangle", label: "Tornado" },
] as const;

function ColourKeys({ entries }: { entries: readonly { label: string; fill: string | null; stroke: string; hatch?: boolean }[] }) {
  const unique = [...new Map(entries.map((entry) => [JSON.stringify(entry), entry])).values()];
  return <ul className={styles.keys}>
    {unique.map((entry) => <li key={JSON.stringify(entry)}>
      <span className={styles.colourSwatch} data-hatched={entry.hatch} aria-hidden="true"
        style={{ "--key-fill": entry.fill ?? "transparent", "--key-stroke": entry.stroke } as CSSProperties} />
      <span>{entry.label}{entry.hatch ? " · hatched" : ""}</span>
    </li>)}
  </ul>;
}

function ModelKey({ panel }: { panel: number }) {
  const field = usePanelField(panel);
  return field.product === null ? <p>Select a model parameter to see its color key.</p> : <>
    <strong>{field.product.label}</strong><FieldLegend palette={field.product.palette} />
    {field.product.contour === null ? null : <p>Contours · {field.product.contour.label}</p>}
    {field.frame.isError ? <SoundingErrorNotice error={field.frame.error} operation="get_weather_field" onRetry={() => { void field.frame.refetch(); }} busy={field.frame.isFetching} testId="legend-field-error" /> : null}
  </>;
}

function AlertKey({ kind }: { kind: "warning" | "watch" }) {
  const time = useWeatherTime();
  const query = useWeatherAlerts(time, true);
  const alerts = query.data?.alerts.filter((alert) => alert.kind === kind) ?? [];
  const plural = kind === "watch" ? "watches" : "warnings";
  if (time === null) return <p>Choose a time to view NWS alerts.</p>;
  const label = alerts.length === 1 ? kind : plural;
  return <>
    {query.isError ? <OverlayErrorNotice error={query.error} operation="get_weather_alerts" onRetry={() => { void query.refetch(); }} busy={query.isFetching} testId="legend-alert-error" /> : null}
    {query.data === undefined && !query.isError ? <p data-feedback="loading">Loading NWS alerts…</p> : null}
    {query.data === undefined ? null : <>
      <ColourKeys entries={alerts.map((alert) => ({ label: alert.event, fill: null, stroke: alert.colour }))} />
      <p>{query.isPrevious ? `${String(alerts.length)} ${label} shown · checked ${formatUtc(query.data.fetchedAt)}`
        : alerts.length === 0 ? `No active ${plural} at this time.` : `${String(alerts.length)} active ${label}`}</p>
    </>}
  </>;
}

function OutlookKey({ product }: { product: OutlookKey }) {
  const time = useWeatherTime();
  const query = useSpcOutlooks(OUTLOOK_KEYS.map((key) => key === product), time)[OUTLOOK_KEYS.indexOf(product)];
  const outlook = query?.data?.outlook;
  return time === null ? <p>Choose a forecast time to view SPC outlooks.</p> : query?.isError === true ? <SoundingErrorNotice error={query.error} operation="get_spc_outlook" onRetry={() => { void query.refetch(); }} busy={query.isFetching} testId="legend-outlook-error" />
    : query?.data === undefined ? <p data-feedback="loading">Loading SPC outlook…</p> : outlook?.covers !== true ? <p>No SPC outlook covers this time.</p> : <>
      <ColourKeys entries={outlook.areas.map(({ label, fill, stroke, hatch }) => ({ label, fill, stroke, hatch }))} />
      <p>{outlook.subtitle}</p>
    </>;
}

function WpcOutlookKey({ kind }: { kind: "ero" | "winter" }) {
  const time = useWeatherTime();
  const dayMode = useMapStore((state) => (kind === "winter" ? state.wpcWinterDay : state.wpcOutlookDay));
  const product = useMapStore((state) => (kind === "winter" ? state.wpcWinterProduct : "ero"));
  const query = useWpcOutlook(true, time, dayMode, product);
  const outlook = query.data?.outlook;
  const label = kind === "winter" ? "WPC winter weather outlooks" : "WPC outlooks";
  const emptyText = kind === "winter" ? "No winter weather impact areas outlined." : "No areas outlined (< 5% risk).";
  return dayMode === "auto" && time === null ? <p>Choose a forecast time to view {label}.</p>
    : query.isError ? <SoundingErrorNotice error={query.error} operation="get_wpc_outlook" onRetry={() => { void query.refetch(); }} busy={query.isFetching} testId={kind === "winter" ? "legend-wpc-winter-error" : "legend-wpc-error"} />
    : query.data === undefined ? <p data-feedback="loading">Loading WPC outlook…</p>
    : outlook == null || (dayMode === "auto" && !outlook.covers) ? <p>No WPC outlook covers this time.</p> : <>
      {outlook.areas.length === 0 ? <p>{emptyText}</p> : <ColourKeys entries={outlook.areas.map(({ label: areaLabel, fill, stroke, hatch }) => ({ label: areaLabel, fill, stroke, hatch }))} />}
      <p>{outlook.subtitle}</p>
    </>;
}

function ReportKey({ panel }: { panel: number }) {
  const time = useWeatherTime();
  const windowS = useMapStore((state) => panelReports(state, panel).reportWindowS);
  const filter = useMapStore((state) => panelReports(state, panel).reportFilter);
  const query = useStormReports(time, windowS, filter, true);
  const symbols = [...new Map(query.data?.reports.map((report) => [JSON.stringify([report.category, report.symbol, report.fill, report.stroke]), report])).values()];
  return time === null ? <p>Choose a forecast time to view reports.</p> : query.isError ? <SoundingErrorNotice error={query.error} operation="get_storm_reports" onRetry={() => { void query.refetch(); }} busy={query.isFetching} testId="legend-reports-error" />
    : query.data === undefined ? <p data-feedback="loading">Loading report symbols…</p> : <>
      <ul className={styles.keys}>{symbols.map((report) => {
        const type = REPORT_TYPES.find((item) => report.category === "significant" ? item.symbol === report.symbol : item.category === report.category);
        const label = type === undefined ? report.label : report.significant ? `Significant ${type.label.toLowerCase()}` : type.label;
        return <li key={JSON.stringify([report.category, report.symbol, report.fill, report.stroke])}>
          <svg className={styles.symbol} viewBox="0 0 24 24" aria-hidden="true"><path d={SYMBOL_PATHS[report.symbol] ?? SYMBOL_PATHS.circle} fill={report.fill ?? "none"} stroke={report.stroke} /></svg>
          {label}
        </li>;
      })}</ul>
      <p>{query.data.shownCount === 0 ? "No matching reports." : `${String(query.data.shownCount)} reports · ${query.data.windowLabel}`}</p>
    </>;
}

function SatelliteKey({ panel }: { panel: number }) {
  const time = useWeatherTime();
  const channel = useMapStore((state) => panelWeather(state, panel).satelliteChannel);
  const query = useSatelliteFrame(channel, time, true);
  return time === null ? <p>Choose a time to view GOES imagery.</p> : query.isError ? <SoundingErrorNotice error={query.error} operation="get_satellite_frame" onRetry={() => { void query.refetch(); }} busy={query.isFetching} testId="legend-satellite-error" />
    : query.data === undefined ? <p data-feedback="loading">Loading GOES imagery…</p> : <>
      <strong>{query.data.label}</strong>
      <p>{bandDescription(satelliteSelection(channel).band)} Uncovered areas are transparent.</p>
      <p>Scan {formatUtc(query.data.validTime)}</p>
    </>;
}

function WeatherKey({ id, panel }: { id: OrderableLayerId; panel: number }): ReactNode {
  switch (id) {
    case "model-field": return <ModelKey panel={panel} />;
    case "isobars": return <p>Mean sea-level pressure · lines every 4 hPa. Pressure labels are in hPa when available.</p>;
    case "radar": return <RadarScale panel={panel} horizontal />;
    case "satellite": return <SatelliteKey panel={panel} />;
    case "warnings": return <AlertKey kind="warning" />;
    case "watches": return <AlertKey kind="watch" />;
    case "storm-reports": return <ReportKey panel={panel} />;
    case "surface-plots": return <SurfacePlotControls />;
    case "spotter-network": return <SpotterNetworkStatus />;
    case "wpc-ero": return <WpcOutlookKey kind="ero" />;
    case "wpc-winter": return <WpcOutlookKey kind="winter" />;
    default: return <OutlookKey product={id.slice("spc-".length) as OutlookKey} />;
  }
}

export function WeatherLegend({ active, panel, availabilities }: { active: readonly OrderableLayerId[]; panel: number; availabilities: ReadonlySet<StationAvailability> }) {
  const layers = useMapStore((state) => panelLayers(state, panel));
  return <section aria-label="Map legend" className={styles.weather}>
    <h3>Enabled Layers <span>{active.length}{active.length > 1 ? " · top first" : ""}</span></h3>
    {active.length === 0 ? <p>No weather layers enabled. Add one in Weather to see its key.</p> : <ol className={styles.stack}>
      {active.map((id, index) => <li key={id} className={styles.layer} data-testid={`legend-${id}`}>
        <h4><span>{index + 1}</span>{LAYER_REGISTRY.find((layer) => layer.id === id)?.label}
          <small title="Color keys show source colors before map opacity is applied.">{Math.round(layers[id].opacity * 100)}% opacity</small></h4>
        <div className={styles.keyBody}>{layers[id].opacity === 0 ? <p>Fully transparent on the map.</p> : null}<WeatherKey id={id} panel={panel} /></div>
      </li>)}
    </ol>}
    {!layers.stations.visible ? null : <div className={styles.stationKey}><h3>Stations</h3><Legend availabilities={availabilities} /></div>}
  </section>;
}
