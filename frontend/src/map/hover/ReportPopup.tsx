import { Fragment } from "react";
import { convertUnit, displayReading, displayUnit } from "../../lib/displayUnits";
import { formatCoordinates } from "../../stations/stationFormat";
import { useAppStore } from "../../stores/appStore";
import { useMapStore } from "../../stores/mapStore";
import { useUiStore } from "../../stores/uiStore";
import { Action } from "../../ui/Controls";
import { MapDetailPopup } from "../controls/MapDetailPopup";
import styles from "../controls/MapDetailPopup.module.css";
import { SPOTTER_MARKER_LABELS, spotterMarkerKind } from "../layers/SpotterLayer";
import { useHoverStore } from "./hoverStore";

const COMPASS_POINTS = ["N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW"] as const;

/** The provider's complete marker details, with readings in the selected units. */
export function ReportPopup() {
  const units = useUiStore((state) => state.units);
  const pinned = useHoverStore((state) => state.pinned);
  const modelViewer = useMapStore((state) => state.view === "map");
  if (pinned === null || pinned.kind === "alert") return null;
  if (pinned.kind === "spotter") {
    const spotter = pinned.position;
    const kind = SPOTTER_MARKER_LABELS[spotterMarkerKind(spotter)];
    const title = spotter.displayName ?? kind;
    const motion = spotter.motion;
    const heading = motion?.kind === "heading" ? COMPASS_POINTS[Math.round(motion.degrees / 22.5) % COMPASS_POINTS.length] : undefined;
    return <MapDetailPopup dismissOnOutside title={title} label={`Spotter details for ${title}`} closeLabel="Close spotter details"
      subtitle={spotter.displayName === undefined ? "Spotter Network" : `${kind} · Spotter Network`}>
      <dl className={styles.facts}>
        <dt>Last update</dt><dd><time dateTime={spotter.updatedAt}>{spotter.updatedAt.replace("T", " ").replace(/Z$/u, " UTC")}</time></dd>
        <dt>Position</dt><dd>{formatCoordinates(spotter)}</dd>
        {motion === undefined ? null : <><dt>{motion.kind === "stationary" ? "Movement" : "Heading"}</dt>
          <dd>{motion.kind === "stationary" ? "Stationary" : `${heading ?? ""} ${String(motion.degrees)}°`}</dd></>}
      </dl>
    </MapDetailPopup>;
  }

  const report = pinned.kind === "storm" ? pinned.report : pinned.plot;
  const observation = pinned.kind === "surface" && pinned.plot.availability === "available" ? pinned.plot : undefined;
  const lines = report.description.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  const eventIndex = lines.findIndex((line) => line.startsWith("Event time:"));
  const stationBreak = eventIndex < 0 ? report.label.indexOf(" — ") : -1;
  const title = eventIndex < 0 ? (stationBreak < 0 ? report.label : report.label.slice(0, stationBreak)) : displayReading(report.label, units);
  const location = eventIndex > 0 ? lines.slice(0, eventIndex).join(" ")
    : stationBreak < 0 ? "" : report.label.slice(stationBreak + 3);
  const facts: { name: string; value: string }[] = [];
  const readings: { name: string; value: string }[] = [];
  const attribution: string[] = [];
  const paragraphs: string[] = [];
  if (observation !== undefined) {
    const unit = displayUnit("°C", units);
    for (const [name, value] of [["Temperature", observation.temperatureC], ["Dewpoint", observation.dewpointC]] as const) {
      readings.push({ name, value: value === null ? "missing" : `${String(Number(convertUnit(value, "°C", unit).toFixed(1)))} ${unit}` });
    }
  }
  for (const line of lines.slice(Math.max(0, eventIndex))) {
    const observed = eventIndex < 0 ? /^Observed (.+?)(?: \(([^()]*)\))?$/.exec(line) : null;
    if (observed?.[1] !== undefined) {
      facts.push({ name: "Observed", value: observed[1] });
      if (observed[2] !== undefined) facts.push({ name: "Time offset", value: observed[2] });
      continue;
    }
    if (eventIndex < 0 && line.startsWith("Temperature ")) {
      // Only the first two separators divide readings; later ones belong to the wind's status text.
      const [upper, lower, ...rest] = line.split(/;\s*/);
      for (const reading of observation === undefined ? [upper, lower, rest.join("; ")] : [rest.join("; ")]) {
        if (reading === undefined || reading === "") continue;
        const split = reading.indexOf(" ");
        if (split < 1) paragraphs.push(reading);
        else readings.push({ name: reading.charAt(0).toUpperCase() + reading.slice(1, split), value: displayReading(reading.slice(split + 1), units) });
      }
      continue;
    }
    const field = /^(Event time|Magnitude|Source|Issuing office|Provider):\s*(.+)$/.exec(line);
    const name = field?.[1], value = field?.[2];
    if (name === undefined || value === undefined) paragraphs.push(line);
    else if (name === "Issuing office" || name === "Provider" || (eventIndex < 0 && name === "Source")) attribution.push(line);
    else if (name !== "Magnitude" || !report.label.includes(value)) facts.push({ name, value: name === "Magnitude" ? displayReading(value, units) : value });
  }

  const select = modelViewer ? <Action onClick={() => {
    useHoverStore.getState().pin(null);
    useAppStore.getState().selectPoint({ longitude: report.longitude, latitude: report.latitude });
  }}>Select forecast point</Action> : undefined;
  return <MapDetailPopup title={title} subtitle={location} closeLabel="Close report" footer={select}>
    {[facts, readings].map((section, index) => section.length === 0 ? null : <dl key={index} className={styles.facts}>
      {section.map(({ name, value }, fieldIndex) => <Fragment key={fieldIndex}><dt>{name}</dt><dd>{value}</dd></Fragment>)}
    </dl>)}
    {paragraphs.length === 0 ? null : <div className={styles.narrative}>
      {paragraphs.map((paragraph, index) => <p key={index}>{paragraph}</p>)}
    </div>}
    <p className={styles.coordinates}>{formatCoordinates(report)}</p>
    {observation?.rawMetar === undefined ? null : <section className={styles.original}>
      <h3>Original report</h3>
      <p>{observation.rawMetar}</p>
    </section>}
    {attribution.length === 0 ? null : <footer className={styles.source}>
      {attribution.map((line, index) => <p key={index}>{line}</p>)}
    </footer>}
  </MapDetailPopup>;
}
