import { CornersOutIcon } from "@phosphor-icons/react";
import { useState, type ReactNode } from "react";
import { SoundingErrorNotice } from "../../features/sounding/SoundingErrorNotice";
import { SourceSelect } from "../../features/sounding/SourceFields";
import { formatUtc } from "../../features/sounding/soundingTime";
import { useWeatherTime } from "../../features/tracking/useWeatherTime";
import { panelWeather, useMapStore } from "../../stores/mapStore";
import { availableBands, bands, regionKeys, regions, satelliteChannel, satelliteSelection, type SatelliteBand, type SatelliteRegion } from "../../types/satellite";
import { Action } from "../../ui/Controls";
import { useSatelliteFrame } from "../mapQueries";
import type { RegionBounds } from "../runtime/camera";
import styles from "./LayerPanel.module.css";

const coverage = regionKeys.map((key) => {
  const region = regions[key];
  const group = region.satellite === "G18" ? "GOES-West · G18" : "GOES-East · G19";
  return { value: key, label: region.name, group, detail: `${group} · ${region.sector === "CMIPC" ? "5" : "10"} min` };
});

export function SatelliteControls({ onRegionChange }: { onRegionChange?: ((bounds: RegionBounds) => void) | undefined }): ReactNode {
  const validTime = useWeatherTime();
  const channel = useMapStore((state) => panelWeather(state).satelliteChannel);
  const { area, band } = satelliteSelection(channel);
  const region = regions[area];
  const [west, east, south, north] = region.bounds as [number, number, number, number];
  const [switched, setSwitched] = useState<SatelliteRegion | null>(null);
  const frame = useSatelliteFrame(channel, validTime, true);
  const setChannel = useMapStore.getState().setSatelliteChannel;
  const changeArea = (next: SatelliteRegion) => {
    setSwitched(availableBands(next).includes(band) ? null : next);
    setChannel(satelliteChannel(next, band));
  };
  const channelOptions = availableBands(area).map((id) => {
    const { number, name, microns, km } = bands[id];
    const group = number <= 6 ? "Daylight" : "Day and night";
    return { value: id, label: name, group, detail: `Band ${String(number).padStart(2, "0")} · ${microns} µm · ${String(km)} km` };
  });
  const data = frame.data;
  return <div className={styles.extra}>
    <div className={styles.scanHeader}>
      <strong>{region.satellite === "G18" ? "GOES-West" : "GOES-East"} · {region.satellite}</strong>
      {onRegionChange === undefined ? null : <Action onClick={() => { onRegionChange([[west, south], [east, north]]); }}>
        <CornersOutIcon aria-hidden="true" className="icon-sm" />Fit coverage
      </Action>}
    </div>
    <SourceSelect label="Coverage" inlineLabel="Area" value={area} options={coverage} onChange={changeArea} />
    <SourceSelect label="Channel" inlineLabel="Band" value={band} options={channelOptions} onChange={(next: SatelliteBand) => {
      setSwitched(null);
      setChannel(satelliteChannel(area, next));
    }} />
    <p className={styles.hint}>
      Band {String(bands[band].number).padStart(2, "0")} · {bands[band].microns} µm · {String(bands[band].km)} km · {region.sector === "CMIPC" ? "5" : "10"} min
      {bands[band].number <= 6 ? " · Daylight only" : ""}
    </p>
    {switched === area && band === "infrared" ? <p role="status" className={styles.hint}>Switched to Clean IR. This view supports 2 km bands.</p> : null}
    {validTime === null ? <p className={styles.hint}>Choose a time to view GOES imagery.</p>
      : frame.isError ? <SoundingErrorNotice error={frame.error} operation="get_satellite_frame" onRetry={() => { void frame.refetch(); }}
        busy={frame.isFetching} testId="satellite-error" />
      : data === undefined ? <p className={styles.hint} data-feedback="loading">Checking the latest GOES scan…</p> : null}
    {data === undefined ? null : <p className={frame.isError ? styles.warning : styles.hint} data-testid="satellite-shown">
      {frame.isError ? "Last scan" : "Scan"} {formatUtc(data.validTime)} · {String(Math.round(data.coverageFraction * 100))}% coverage
      <br />{data.attribution}
    </p>}
  </div>;
}
