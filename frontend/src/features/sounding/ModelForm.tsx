// Forecast-model sounding: a model, a recent or archived run, a forecast hour,
// and a point given by latitude and signed longitude.
import { useId, useState, type ReactNode, type SyntheticEvent } from "react";
import { ensembleProfileNote, hasSoundingHour, memberOptions, withoutEnsembleMember } from "../../lib/ensembleSoundings";
import { Action } from "../../ui/Controls";
import { Notice } from "../../components/Notice";
import { useSoundingStore } from "../../stores/soundingStore";
import type { ForecastModel } from "../../types/soundings";
import { SoundingErrorNotice } from "./SoundingErrorNotice";
import { modelDisplay } from "./modelDisplay";
import { isNamArchive, modelCategory, NAM_ARCHIVE_NOTICE, useModelCatalog, useOpenSounding } from "./soundingQueries";
import { addHours, cycleForecastHours, forecastLabel, resolveModelRun } from "./soundingTime";
import { CoordinateField, SourceSelect } from "./SourceFields";
import { ModelRunFields } from "./ModelRunFields";
import { DownloadStatus } from "./DownloadStatus";
import { LoadingStatus } from "../../ui/LoadingStatus";
import styles from "./Sounding.module.css";

export function parseCoordinate(text: string, limit: number): number | null {
  const value = Number(text.trim());
  return !/^[+-]?(?:\d+\.?\d*|\.\d+)$/.test(text.trim()) || !Number.isFinite(value) || Math.abs(value) > limit ? null : value;
}

function ModelFields({ models }: { models: readonly ForecastModel[] }): ReactNode {
  const inputs = useSoundingStore((state) => state.model);
  const setModel = useSoundingStore((state) => state.setModel);
  const open = useOpenSounding();
  const request = open.isPending && open.variables.kind === "model" ? open.variables : null;
  const ids = { lat: useId(), lon: useId() };
  const [touched, setTouched] = useState({ lat: false, lon: false });
  /** An edit clears a failure notice: it described the request before the edit. */
  const edit = (patch: Parameters<typeof setModel>[0]): void => {
    if (open.isError || open.cancelled) {
      open.reset();
    }
    setModel(patch);
  };

  const baseKey = inputs.modelKey === null ? null : withoutEnsembleMember(inputs.modelKey);
  const model = models.find((item) => item.key === baseKey) ?? models[0];
  if (model === undefined) {
    return <p className={styles.empty}>The backend lists no forecast models.</p>;
  }
  const members = memberOptions(model);
  const sourceKey = inputs.modelKey === "gefs" ? "gefs-member-00" : inputs.modelKey;
  const selected = members.find((option) => option.value === sourceKey);
  const pending = request === null ? undefined : models.find((item) => item.key === withoutEnsembleMember(request.model));
  const pendingMember = pending === undefined ? undefined : memberOptions(pending).find((item) => item.value === request?.model);
  const run = resolveModelRun(model, baseKey === null || baseKey === model.key ? inputs.runTime : null);
  const cycle = new Date(run).getUTCHours();
  const hours = cycleForecastHours(model, cycle).filter((item) => item <= (model.maxForecastHours[cycle] ?? Infinity));
  const hour =
    inputs.forecastHour !== null && hours.includes(inputs.forecastHour)
      ? inputs.forecastHour
      : hours.includes(model.defaultForecastHour) ? model.defaultForecastHour : hours[0] ?? 0;
  const profileNote = ensembleProfileNote(model.key, cycle, hour);
  const latitude = parseCoordinate(inputs.latitude, 90);
  const longitude = parseCoordinate(inputs.longitude, 180);
  const latInvalid = latitude === null && (touched.lat || inputs.latitude.trim() !== "");
  const lonInvalid = longitude === null && (touched.lon || inputs.longitude.trim() !== "");
  const bounds = model.bounds;
  const latitudeSouth = latitude === null ? inputs.latitude.trimStart().startsWith("-") : latitude < 0;
  const longitudeWest = longitude === null ? inputs.longitude.trimStart().startsWith("-") : longitude < 0;
  const outside = latitude !== null && longitude !== null && (latitude < bounds.south || latitude > bounds.north ||
    (bounds.west <= bounds.east ? longitude < bounds.west || longitude > bounds.east : longitude < bounds.west && longitude > bounds.east));
  const valid = latitude !== null && longitude !== null && !outside && hours.includes(hour)
    && hasSoundingHour(model.key, hour) && (members.length === 0 || selected !== undefined);
  const submit = (event?: SyntheticEvent): void => {
    event?.preventDefault();
    if (valid && !open.isPending) {
      open.mutate({
        kind: "model",
        model: selected?.value ?? model.key,
        runTime: run,
        forecastHour: hour,
        latitude,
        longitude,
        location: null,
      });
    }
  };

  return (
    <form className={styles.form} onSubmit={submit} aria-label="Model sounding">
      <div className={styles.settings}>
        <SourceSelect label="Model" inlineLabel="Model" value={model.key} popup="models" searchLabel="Search models"
          options={models.map((item) => {
            const display = modelDisplay(item);
            const archived = isNamArchive(item.key);
            return {
              value: item.key, label: item.label, shortLabel: display.name,
              group: modelCategory(item), region: item.domain, grid: display.grid, archived,
              detail: `${archived ? "Archive · " : ""}${display.detail}`,
            };
          })} onChange={(modelKey) => { edit({ modelKey, runTime: null, forecastHour: null }); }} />
        {isNamArchive(model.key) ? <p className={styles.hint}>{NAM_ARCHIVE_NOTICE}</p> : null}
        {members.length > 0 ? <SourceSelect label="Ensemble member" inlineLabel="Member" popup="members"
          value={selected?.value ?? ""} placeholder="Choose member" options={members}
          onChange={(modelKey) => { edit({ modelKey }); }} /> : null}
        {profileNote !== null ? <p className={styles.hint}>{profileNote}</p> : null}
        <ModelRunFields model={model} run={run} onChange={(runTime) => { edit({ modelKey: selected?.value ?? model.key, runTime }); }} />
        <SourceSelect label="Forecast" inlineLabel="Forecast" value={hour} popup="forecast" options={hours.map((item) => ({ value: item, label: forecastLabel(item), group: `Valid ${addHours(run, item).slice(0, 10)} · UTC`, detail: `${addHours(run, item).slice(11, 13)}Z` }))} onChange={(forecastHour) => { edit({ forecastHour }); }} />
        {!hasSoundingHour(model.key, hour) ? <p className={styles.hint} role="status">Pressure levels start at F001. Choose a later hour.</p> : null}
      </div>
      <div className={styles.pair}>
        <CoordinateField id={ids.lat} name="Latitude" required invalid={latInvalid}
          label={<span className={styles.coordinateLabel}>Latitude<small>{latitudeSouth ? "°S" : "°N"}</small></span>}
          placeholder="35.2" value={inputs.latitude} onChange={(value) => { edit({ latitude: value }); }}
          onBlur={() => { setTouched((state) => ({ ...state, lat: true })); }} />
        <CoordinateField id={ids.lon} name="Longitude" required invalid={lonInvalid}
          label={<span className={styles.coordinateLabel}>Longitude<small>{longitudeWest ? "°W" : "°E"}</small></span>}
          placeholder="-97.4" value={inputs.longitude} onChange={(value) => { edit({ longitude: value }); }}
          onBlur={() => { setTouched((state) => ({ ...state, lon: true })); }} />
      </div>
      {!latInvalid && !lonInvalid ? null : <Notice tone="danger" title="Check coordinates" detail="Enter decimal degrees." role="alert">
        <dl className={styles.coordinateRanges}>
          {!latInvalid ? null : <div id={`${ids.lat}-error`}><dt>Latitude</dt><dd>−90° to 90°</dd></div>}
          {!lonInvalid ? null : <div id={`${ids.lon}-error`}><dt>Longitude</dt><dd>−180° to 180°</dd></div>}
        </dl>
      </Notice>}
      <p className={styles.hint}>Negative = south / west</p>
      {outside ? <Notice tone="warning" title="Outside model coverage" message={`${model.label} covers ${model.domain}. Choose a point inside its map outline.`} role="alert" /> : null}
      <div className={styles.actions}>
        <Action
          tone="accent"
          disabled={!valid || open.isPending}
          onClick={() => {
            submit();
          }}
          data-testid="open-model"
        >
          Open sounding
        </Action>
        {open.isPending ? <Action onClick={open.cancel}>Cancel request</Action> : null}
        {request !== null ? <DownloadStatus
          label={[pending?.label ?? model.label, pendingMember?.label, forecastLabel(request.forecastHour)].filter(Boolean).join(" ")}
          progress={open.progress}
        /> : null}
      </div>
      {open.cancelled ? <p className={styles.hint} role="status">Request cancelled. Your inputs and open soundings have been kept.</p> : null}
      {open.isError ? (
        <SoundingErrorNotice
          error={open.error}
          operation="open_sounding"
          onRetry={() => {
            submit();
          }}
          busy={open.isPending}
          testId="model-error"
        />
      ) : null}
    </form>
  );
}

export function ModelForm(): ReactNode {
  const catalog = useModelCatalog();
  if (catalog.isError) {
    return (
      <SoundingErrorNotice
        error={catalog.error}
        operation="get_model_catalog"
        onRetry={() => {
          void catalog.refetch();
        }}
        busy={catalog.isFetching}
        testId="models-error"
      />
    );
  }
  if (catalog.data === undefined) {
    return <LoadingStatus>Loading the forecast models</LoadingStatus>;
  }
  return <ModelFields models={catalog.data.models.filter((model) => model.soundingsAvailable)} />;
}
