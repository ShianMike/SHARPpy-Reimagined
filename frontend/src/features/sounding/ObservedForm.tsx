// Observed sounding: a station, a UTC date and launch hour, and a provider.
// The station defaults to the map selection. Which reports exist is the
// backend's answer: the form never guesses availability.
import { PencilSimpleLineIcon } from "@phosphor-icons/react";
import { useId, type ReactNode, type SyntheticEvent } from "react";
import { Action } from "../../ui/Controls";
import { useSoundingStore } from "../../stores/soundingStore";
import { stationIndex } from "../../stations/stationIndex";
import { useStationCatalog } from "../../stations/stationQueries";
import { OBSERVED_PROVIDERS, type ObservedProvider } from "../../types/soundings";
import { SoundingErrorNotice } from "./SoundingErrorNotice";
import { useOpenSounding } from "./soundingQueries";
import { formatUtc, RELEASE_HOURS, releaseTime } from "./soundingTime";
import { SourceDate, SourceSelect, StationDetails } from "./SourceFields";
import panel from "./SourcePanel.module.css";
import { LoadingStatus } from "../../ui/LoadingStatus";
import styles from "./Sounding.module.css";

const PROVIDER_LABELS: Readonly<Record<ObservedProvider, string>> = {
  auto: "Automatic (UWyo, then IEM)",
  uwyo: "University of Wyoming",
  iem: "Iowa Environmental Mesonet",
  igra: "NOAA IGRA archive",
};

export function ObservedForm(): ReactNode {
  const inputs = useSoundingStore((state) => state.observed);
  const setObserved = useSoundingStore((state) => state.setObserved);
  const catalog = useStationCatalog();
  const open = useOpenSounding();
  const pendingRequest = open.isPending && open.variables.kind === "observed" ? open.variables : null;
  const stationDescription = useId();
  /** An edit clears a failure notice: it described the request before the edit. */
  const edit = (patch: Parameters<typeof setObserved>[0]): void => {
    if (open.isError) {
      open.reset();
    }
    setObserved(patch);
  };

  const stationId = inputs.stationId.trim();
  const known = catalog.data === undefined ? undefined : stationIndex(catalog.data.stations).get(stationId);
  const time = releaseTime(inputs.date, inputs.hour);
  const valid = stationId.length >= 1 && stationId.length <= 16 && time !== null;
  const submit = (event?: SyntheticEvent): void => {
    event?.preventDefault();
    if (valid && !open.isPending) {
      open.mutate({ kind: "observed", stationId, time, provider: inputs.provider });
    }
  };

  return (
    <form className={styles.form} onSubmit={submit} aria-label="Observed sounding">
      <label className={panel.station}>
        <span className={panel.stationInfo} id={stationDescription} data-testid="observed-station-name">
          {known !== undefined ? <StationDetails station={known} /> : <>
            <strong>Station</strong>
            <span>{stationId === "" ? "Enter an ID or select a station on the map."
              : catalog.isPending ? "Looking up station…" : "No local match. You can still try the provider."}</span>
          </>}
        </span>
        <span className={panel.stationEdit}>
          <input aria-label="Station" aria-describedby={stationDescription} value={inputs.stationId} maxLength={16}
            placeholder="ID" spellCheck={false}
            onChange={(event) => { edit({ stationId: event.target.value }); }} />
          <PencilSimpleLineIcon className="icon-sm" aria-hidden="true" />
        </span>
      </label>
      <div className={styles.settings}>
        <SourceDate value={inputs.date} onChange={(date) => { edit({ date }); }} />
        <SourceSelect label="Launch" inlineLabel="Launch" value={inputs.hour} popup="clock" options={RELEASE_HOURS.map((hour) => ({ value: hour, label: `${String(hour).padStart(2, "0")}Z`, group: "UTC" }))} onChange={(hour) => { edit({ hour }); }} />
        <SourceSelect label="Provider" inlineLabel="Provider" value={inputs.provider} options={OBSERVED_PROVIDERS.map((provider) => ({ value: provider, label: PROVIDER_LABELS[provider] }))} onChange={(provider) => { edit({ provider }); }} />
      </div>
      <div className={styles.actions}>
        <Action
          tone="accent"
          disabled={!valid || open.isPending}
          onClick={() => {
            submit();
          }}
          data-testid="open-observed"
        >
          Open sounding
        </Action>
        {pendingRequest === null ? null : <LoadingStatus>{`Fetching ${pendingRequest.stationId} ${formatUtc(pendingRequest.time)}`}</LoadingStatus>}
      </div>
      {open.isError ? (
        <SoundingErrorNotice
          error={open.error}
          operation="open_sounding"
          onRetry={() => {
            submit();
          }}
          busy={open.isPending}
          testId="observed-error"
        />
      ) : null}
    </form>
  );
}
