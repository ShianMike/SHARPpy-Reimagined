// Location, readings, and the sounding action lead; provenance stays in a
// disclosure. A removed station still offers a clear-selection recovery.

import { MagnifyingGlassPlusIcon, CheckIcon, CopyIcon, MapPinIcon, SelectionSlashIcon, CellTowerIcon } from "@phosphor-icons/react";
import { useState, type ReactNode } from "react";
import { Action, IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { cx } from "../../lib/cx";
import { useAppStore, type MapPoint } from "../../stores/appStore";
import { panelProduct, useMapStore } from "../../stores/mapStore";
import { formatCoordinates, stationLocation } from "../../stations/stationFormat";
import { useSelectedStation } from "../../stations/stationIndex";
import { useStationCatalog } from "../../stations/stationQueries";
import { useActivePanelForecastContext } from "../forecast/useForecast";
import { comparisonRow, useRunComparisonMode } from "../forecast/runComparison";
import { compactUtc, forecastLabel } from "../sounding/soundingTime";
import { openModelSounding, PointDetails } from "./PointDetails";
import { openInSounding, StationDetails } from "./StationDetails";
import { SurfacePlotControls } from "../../map/controls/SurfacePlotControls";
import { InspectorHeader } from "./InspectorHeader";
import styles from "./Inspector.module.css";

export interface InspectorProps {
  className?: string | undefined;
  onClose?: (() => void) | undefined;
}

function clearSelection(): void {
  useAppStore.getState().clearSelection();
}

function PointInspector({ point, className, onClose }: InspectorProps & { point: MapPoint }): ReactNode {
  const context = useActivePanelForecastContext();
  const comparison = useRunComparisonMode();
  const product = useMapStore((state) => {
    if (comparison === null) return panelProduct(state, state.activePanel);
    return comparisonRow(comparison, state.panelLayout, state.activePanel) === 1 ? comparison.secondary : comparison.primary;
  });
  const live = useMapStore((state) => state.view === "live");
  const coordinates = `${point.latitude.toFixed(4)}, ${point.longitude.toFixed(4)}`;
  const [copy, setCopy] = useState<{ coordinates: string; state: "copying" | "copied" | "error" } | null>(null);
  const copyState = copy?.coordinates === coordinates ? copy.state : null;
  return (
    <Surface
      as="aside"
      aria-label="Inspector"
      elevation="floating"
      className={cx(styles.inspector, className)}
      data-testid="inspector"
      data-kind="point"
    >
      <InspectorHeader icon={MapPinIcon} title={live ? "Live Location" : "Forecast Point"} onClose={onClose}>
        <IconAction icon={copyState === "copied" ? CheckIcon : CopyIcon} size="sm" label={copyState === "copied" ? "Coordinates copied" : "Copy coordinates"} loading={copyState === "copying"} disabled={copyState === "copying"}
          onClick={() => {
            const target = coordinates;
            if (!("clipboard" in navigator)) { setCopy({ coordinates: target, state: "error" }); return; }
            setCopy({ coordinates: target, state: "copying" });
            void navigator.clipboard.writeText(target).then(
              () => { setCopy((current) => current?.coordinates === target ? { coordinates: target, state: "copied" } : current); },
              () => { setCopy((current) => current?.coordinates === target ? { coordinates: target, state: "error" } : current); },
            );
          }} />
        <IconAction icon={SelectionSlashIcon} size="sm" label="Clear selection" onClick={clearSelection} />
      </InspectorHeader>
      <p className={cx(styles.coordinates, "tabular")}>{formatCoordinates(point)}</p>
      {copyState === "copied" || copyState === "error" ? <p className={styles.copyNotice} role={copyState === "error" ? "alert" : "status"} data-feedback={copyState === "error" ? "warning" : undefined}>
        {copyState === "copied" ? "Coordinates copied." : "Couldn’t copy. Select the coordinates to copy manually."}
      </p> : null}
      {live || context === null ? null : <div className={styles.context} data-testid="point-forecast">
        <strong>{context.model.label} <span className="tabular">{comparison !== null ? `${compactUtc(context.run)} · ` : ""}{forecastLabel(context.hour)}</span></strong>
        <time className="tabular" dateTime={context.validTime}>Valid {compactUtc(context.validTime)}</time>
      </div>}
      <div className={styles.body}>
        {live ? <SurfacePlotControls /> : <PointDetails point={point} />}
      </div>
      {live || context?.model.soundingsAvailable === false ? null : <div className={styles.footer}>
        <Action
          tone="accent"
          disabled={context === null}
          onClick={() => {
            if (context !== null) openModelSounding(context, point, product);
          }}
          data-testid="open-model-here"
          aria-label={context === null ? "Open model sounding here" : `Open ${context.model.label} sounding here`}
        >
          Open sounding
        </Action>
      </div>}
    </Surface>
  );
}

export function Inspector({ className, onClose }: InspectorProps): ReactNode {
  const selection = useSelectedStation();
  const point = useAppStore((state) => state.selectedPoint);
  const catalog = useStationCatalog();
  if (point !== null) {
    return <PointInspector point={point} className={className} onClose={onClose} />;
  }
  if (selection.state === "none") return null;
  if (selection.state === "waiting" || catalog.data === undefined) {
    return onClose === undefined ? null : <InspectorHeader icon={CellTowerIcon} title={`Station ${selection.id}`} onClose={onClose} />;
  }
  const found = selection.state === "found";
  return (
    <Surface
      as="aside"
      aria-label="Inspector"
      elevation="floating"
      className={cx(styles.inspector, className)}
      data-testid="inspector"
      data-kind="station"
    >
      <InspectorHeader icon={CellTowerIcon} title={found ? stationLocation(selection.station.name) : `Station ${selection.id}`} onClose={onClose}>
        <IconAction icon={SelectionSlashIcon} size="sm" label="Clear selection" onClick={clearSelection} />
      </InspectorHeader>
      <div className={styles.body}>
        {found ? (
          <StationDetails
            station={selection.station}
            origin={catalog.data.origin}
            stationCount={catalog.data.stations.length}
          />
        ) : (
          <>
            <p className={styles.missing}>{`Station ${selection.id} is not in the current catalogue`}</p>
            <Action onClick={clearSelection}>Clear selection</Action>
          </>
        )}
      </div>
      {found ? (
        <div className={styles.footer}>
          <Action className={styles.zoom} aria-label="Zoom to station" onClick={() => { useMapStore.getState().requestFocus(selection.station.id); }}>
            <MagnifyingGlassPlusIcon className="icon" aria-hidden="true" /> Zoom
          </Action>
          <Action tone="accent" onClick={() => { openInSounding(selection.station.id); }}>
            Open sounding
          </Action>
        </div>
      ) : null}
    </Surface>
  );
}
