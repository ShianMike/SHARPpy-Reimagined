import { CrosshairIcon, MapPinIcon } from "@phosphor-icons/react";
import { useEffect, useId, useState, type ReactNode, type SyntheticEvent } from "react";
import { Notice } from "../../components/Notice";
import { Action } from "../../ui/Controls";
import { useSoundingStore } from "../../stores/soundingStore";
import { useSelectedStation } from "../../stations/stationIndex";
import { parseCoordinate } from "./ModelForm";
import { SoundingErrorNotice } from "./SoundingErrorNotice";
import { useOpenSounding } from "./soundingQueries";
import { formatUtc, releaseTime, utcDate } from "./soundingTime";
import { SourceDate, SourceSelect, StationDetails } from "./SourceFields";
import panel from "./SourcePanel.module.css";
import styles from "./Sounding.module.css";

const HOURS = Array.from({ length: 24 }, (_, hour) => hour);

export function Era5Form(): ReactNode {
  const inputs = useSoundingStore((state) => state.era5);
  const setEra5 = useSoundingStore((state) => state.setEra5);
  const selected = useSelectedStation();
  const open = useOpenSounding();
  const pendingRequest = open.isPending && open.variables.kind === "era5" ? open.variables : null;
  const [now, setNow] = useState(() => new Date());
  const [touched, setTouched] = useState({ lat: false, lon: false });
  useEffect(() => {
    const timer = window.setInterval(() => { setNow(new Date()); }, 60_000);
    return () => { window.clearInterval(timer); };
  }, []);
  const ids = { lat: useId(), lon: useId() };
  const edit = (patch: Parameters<typeof setEra5>[0]): void => {
    if (open.isError) open.reset();
    setNow(new Date());
    setEra5(patch);
  };
  const station = selected.state === "found" ? selected.station : null;
  const atStation = inputs.atStation && station !== null;
  const latitude = atStation ? station.latitude : parseCoordinate(inputs.latitude, 90);
  const longitude = atStation ? station.longitude : parseCoordinate(inputs.longitude, 180);
  const latInvalid = !atStation && latitude === null && (touched.lat || inputs.latitude.trim() !== "");
  const lonInvalid = !atStation && longitude === null && (touched.lon || inputs.longitude.trim() !== "");
  const maxDate = utcDate(now);
  const availableHours = inputs.date === maxDate ? HOURS.filter((hour) => hour <= now.getUTCHours()) : HOURS;
  const hour = availableHours.includes(inputs.hour) ? inputs.hour : (availableHours.at(-1) ?? 0);
  const time = releaseTime(inputs.date, hour);
  const valid = time !== null && time >= "1940-01-01T00:00:00Z" && Date.parse(time) <= now.getTime() && latitude !== null && longitude !== null;
  const submit = (event?: SyntheticEvent): void => {
    event?.preventDefault();
    if (valid && !open.isPending) {
      open.mutate({ kind: "era5", time, latitude, longitude, location: atStation ? station.id : null });
    }
  };

  return (
    <form className={styles.form} onSubmit={submit} aria-label="ERA5 sounding">
      <fieldset className={panel.locationMode} aria-label="ERA5 location">
        <label>
          <input type="radio" name="location" value="station" checked={atStation} disabled={station === null}
            onChange={() => { edit({ atStation: true }); }} />
          <MapPinIcon className="icon-sm" aria-hidden="true" />Station
        </label>
        <label>
          <input type="radio" name="location" value="coordinates" checked={!atStation}
            onChange={() => { edit({ atStation: false }); }} />
          <CrosshairIcon className="icon-sm" aria-hidden="true" />Coordinates
        </label>
      </fieldset>
      {atStation ? (
        <div className={panel.station}>
          <span className={panel.stationInfo}><StationDetails station={station} /></span>
          <span className={panel.stationCode}>{station.id}</span>
        </div>
      ) : (
        <div className={styles.pair}>
          <label className={styles.field} htmlFor={ids.lat}>
            Latitude
            <input id={ids.lat} className={styles.input} inputMode="decimal" aria-label="Latitude, degrees north"
              aria-invalid={latInvalid} aria-describedby={latInvalid ? `${ids.lat}-error` : undefined}
              placeholder="−90 to 90" value={inputs.latitude} onChange={(event) => { edit({ latitude: event.target.value }); }}
              onBlur={() => { setTouched((state) => ({ ...state, lat: true })); }} />
          </label>
          <label className={styles.field} htmlFor={ids.lon}>
            Longitude
            <input id={ids.lon} className={styles.input} inputMode="decimal" aria-label="Longitude, degrees east"
              aria-invalid={lonInvalid} aria-describedby={lonInvalid ? `${ids.lon}-error` : undefined}
              placeholder="−180 to 180" value={inputs.longitude} onChange={(event) => { edit({ longitude: event.target.value }); }}
              onBlur={() => { setTouched((state) => ({ ...state, lon: true })); }} />
          </label>
        </div>
      )}
      {!latInvalid && !lonInvalid ? null : <Notice tone="danger" title="Check coordinates" detail="Enter decimal degrees." role="alert">
        <dl className={styles.coordinateRanges}>
          {!latInvalid ? null : <div id={`${ids.lat}-error`}><dt>Latitude</dt><dd>−90° to 90°</dd></div>}
          {!lonInvalid ? null : <div id={`${ids.lon}-error`}><dt>Longitude</dt><dd>−180° to 180°</dd></div>}
        </dl>
      </Notice>}
      {atStation ? null : <p className={styles.hint}>Use negative values for south and west.</p>}
      <div className={styles.settings}>
        <SourceDate value={inputs.date} min="1940-01-01" max={maxDate} onChange={(date) => { edit({ date }); }} />
        <SourceSelect label="Analysis hour (UTC)" inlineLabel="Analysis hour (UTC)" value={hour} popup="grid"
          options={availableHours.map((item) => ({ value: item, label: `${String(item).padStart(2, "0")}Z` }))}
          onChange={(nextHour) => { edit({ hour: nextHour }); }} />
      </div>
      <p className={styles.hint}>Hourly global data since 1940 on a 0.25° grid. Recent data usually lags by five days.</p>
      <p className={styles.hint}>Uses your backend’s Copernicus CDS profile. <a href="https://cds.climate.copernicus.eu/how-to-api" target="_blank" rel="noreferrer">CDS setup</a></p>
      <div className={styles.actions}>
        <Action tone="accent" disabled={!valid || open.isPending} onClick={() => { submit(); }} data-testid="open-era5">Open sounding</Action>
        {pendingRequest === null ? null : <span className={styles.busy} role="status">{`Retrieving ERA5 ${formatUtc(pendingRequest.time)}`}</span>}
      </div>
      {open.isPending ? <p className={styles.hint}>Copernicus queues requests. A download can take several minutes.</p> : null}
      {open.isError ? <SoundingErrorNotice error={open.error} operation="open_sounding" onRetry={() => { submit(); }} busy={open.isPending} testId="era5-error" /> : null}
    </form>
  );
}
