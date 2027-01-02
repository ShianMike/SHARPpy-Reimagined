import type { ReactNode } from "react";
import { CaretDownIcon } from "@phosphor-icons/react";
import { useAppStore } from "../../stores/appStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { useMapStore } from "../../stores/mapStore";
import { useUiStore } from "../../stores/uiStore";
import { useStationAvailability } from "../../map/mapQueries";
import { formatUtc } from "../sounding/soundingTime";
import { SoundingErrorNotice } from "../sounding/SoundingErrorNotice";
import {
  availabilityExplanation,
  availabilityText,
  formatCoordinates,
  sourceText,
} from "../../stations/stationFormat";
import type { CatalogOrigin, Station } from "../../types/contracts";
import styles from "./Inspector.module.css";

/** "Bundled UWyo list, 933 stations" or "Seed list, 10 stations". */
export function catalogueText(origin: CatalogOrigin, count: number): string {
  const label = origin === "bundled" ? "Bundled UWyo list" : "Seed list";
  return `${label}, ${String(count)} ${count === 1 ? "station" : "stations"}`;
}

export interface StationDetailsProps {
  station: Station;
  origin: CatalogOrigin;
  stationCount: number;
}

export function StationDetails({ station, origin, stationCount }: StationDetailsProps): ReactNode {
  const sourceOpen = useUiStore((state) => state.inspectorSourceOpen);
  const report = useStationAvailability(useMapStore((state) => state.availabilityTime));
  return (
    <>
      <p className={styles.summary}>
        <span>Station <strong className="tabular">{station.id}</strong></span>
        <span className="tabular">{formatCoordinates(station)}</span>
      </p>
      {report.isError && report.data === undefined ? null : <div role="status" aria-label="Launch availability" className={styles.availability}
        data-feedback={report.isError ? "warning" : report.isFetching ? "loading" : undefined}>
        {report.data === undefined
          ? <span>{report.isFetching ? "Checking…" : "Choose a launch time"}</span>
          : <>
            <span>UWyo · <time className="tabular" dateTime={report.data.observationTime}>{formatUtc(report.data.observationTime)}</time></span>
            <strong data-availability={station.availability}>{availabilityText(station.availability)}</strong>
            {report.isError ? <span className={styles.warning}>Showing the last confirmed launch check.</span>
              : report.isFetching ? <span>Refreshing…</span> : null}
          </>}
      </div>}
      {report.isError ? <SoundingErrorNotice error={report.error} operation="get_station_availability"
        onRetry={() => { void report.refetch(); }} busy={report.isFetching} testId="inspector-station-error" /> : null}
      <details className={styles.disclosure} open={sourceOpen}
        onToggle={(event) => { useUiStore.getState().setInspectorSourceOpen(event.currentTarget.open); }}>
        <summary>Station &amp; Source <CaretDownIcon className="chevron icon icon-sm" aria-hidden="true" /></summary>
        {report.data === undefined ? null : <p>{availabilityExplanation(station.availability)}</p>}
        <dl className={styles.metadata}>
          <dt>Source</dt>
          <dd>{sourceText(station.source)}</dd>
          <dt>Catalogue</dt>
          <dd className={origin === "seedFallback" ? styles.warning : undefined}>
            {catalogueText(origin, stationCount)}
          </dd>
        </dl>
      </details>
    </>
  );
}

/** The Sounding workspace, on its Observed form, with this station filled in. */
export function openInSounding(stationId: string): void {
  const sounding = useSoundingStore.getState();
  const time = useMapStore.getState().availabilityTime;
  sounding.setSource("observed");
  sounding.setObserved({ stationId, ...(time === null ? {} : { date: time.slice(0, 10), hour: new Date(time).getUTCHours() }) });
  useAppStore.getState().setActiveWorkspace("sounding");
}
