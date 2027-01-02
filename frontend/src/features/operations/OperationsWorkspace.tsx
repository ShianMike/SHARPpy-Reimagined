import { ArrowDownIcon, ArrowRightIcon, CaretDownIcon, FileArrowUpIcon, ClockCounterClockwiseIcon, StackIcon, MapTrifoldIcon, CellTowerIcon, ScanIcon, StarIcon } from "@phosphor-icons/react";
import { useRef, type ReactNode } from "react";
import { version } from "../../../package.json";
import { coreMapParameters } from "../../map/mapParameters";
import { useMapCatalog } from "../../map/mapQueries";
import { productOf } from "../../map/panelField";
import { useStationCatalog } from "../../stations/stationQueries";
import { useAppStore, type WorkspaceId } from "../../stores/appStore";
import { panelProduct, useMapStore } from "../../stores/mapStore";
import { LIVE_HISTORY_MINUTES } from "../../stores/liveTrackingStore";
import { useActiveSounding, useSoundingStore, type SoundingSource } from "../../stores/soundingStore";
import { BrandLink } from "../../ui/BrandMark";
import { useForecast } from "../forecast/useForecast";
import { compactUtc, forecastLabel, formatUtc } from "../sounding/soundingTime";
import { HealthIndicator } from "../toolbar/HealthIndicator";
import { OverviewDiagnostics } from "./OverviewDiagnostics";
import styles from "./OperationsWorkspace.module.css";
import { SoundingErrorNotice } from "../sounding/SoundingErrorNotice";
import { OutlookBriefing } from "./OutlookBriefing";

const SOURCES = [
  { source: "observed", label: "Observed", hint: "Weather balloon profiles", icon: CellTowerIcon },
  { source: "model", label: "Forecast", hint: "Model profiles at a point", icon: StackIcon },
  { source: "era5", label: "ERA5 Archive", hint: "Past atmospheric conditions", icon: ClockCounterClockwiseIcon },
  { source: "file", label: "Open a File", hint: "A profile from your computer", icon: FileArrowUpIcon },
] as const satisfies readonly { source: SoundingSource; label: string; hint: string; icon: typeof CellTowerIcon }[];

export function OperationsWorkspace(): ReactNode {
  const forecast = useForecast();
  const context = forecast.status === "ready" ? forecast.context : null;
  const catalog = useMapCatalog();
  const stations = useStationCatalog();
  const panel = useMapStore((state) => state.activePanel);
  const chosen = useMapStore((state) => panelProduct(state, panel));
  const product = productOf(catalog.data, chosen, panel);
  const live = useMapStore((state) => state.livePanels[panel]);
  const active = useActiveSounding();
  const openSoundings = useSoundingStore((state) => state.open.length);
  const firstShortcut = useRef<HTMLButtonElement>(null);
  const navigate = (id: WorkspaceId): void => { useAppStore.getState().setActiveWorkspace(id); };
  return <div className={styles.page}>
    <header className={styles.heading}>
      <div className={styles.identity}>
        <BrandLink markClassName={styles.brandMark}>
          <div className={styles.title}>
            <h1 aria-label="SHARPpy Reimagined">SHARPpy<span> Reimagined</span></h1>
            <span className={styles.version} title="Current app version">v{version}</span>
          </div>
        </BrandLink>
      </div>
      <button type="button" className={styles.shortcuts} onClick={() => {
        const target = firstShortcut.current;
        target?.focus({ preventScroll: true });
        target?.scrollIntoView({ block: "start" });
      }}>
        Shortcuts <ArrowDownIcon className="icon-sm" aria-hidden="true" />
      </button>
      <HealthIndicator />
    </header>
    <div className={styles.desk}>
      <OutlookBriefing />
      <div className={styles.workflows}>
        <section className={styles.workflow} aria-label="Model Viewer">
          <h2>
            <button ref={firstShortcut} type="button" className={styles.launch} aria-label="Open Model Viewer" onClick={() => { navigate("map"); }}>
              <MapTrifoldIcon className="icon" aria-hidden="true" />Model Viewer
              <ArrowRightIcon className="icon" aria-hidden="true" />
            </button>
          </h2>
          {context === null ? <div className={styles.forecastCopy}>{forecast.status === "error"
            ? <SoundingErrorNotice error={forecast.error} operation="get_model_catalog" onRetry={forecast.retry} busy={forecast.retrying} testId="overview-model-error" />
            : <p data-feedback={forecast.status === "loading" ? "loading" : "warning"}>{forecast.status === "loading" ? "Loading models and parameters…" : "No forecast models are available."}</p>}</div> : (
            <div className={styles.forecastCopy}>
              <div className={styles.line}>
                <h3>{context.model.label} <span>{forecastLabel(context.hour)}</span></h3>
                <small>Panel {String(panel + 1)}</small>
              </div>
              <p>{context.fieldsAvailable ? product?.label ?? "Model guidance" : context.model.soundingsAvailable ? "Point soundings available for this model" : "Maps only"}</p>
              <dl className={styles.facts}>
                <div><dt>Run</dt><dd><time dateTime={context.run} title={formatUtc(context.run)}>{compactUtc(context.run)}</time></dd></div>
                <div><dt>Valid</dt><dd><time dateTime={context.validTime} title={formatUtc(context.validTime)}>{compactUtc(context.validTime)}</time></dd></div>
              </dl>
            </div>
          )}
        </section>
        <section className={styles.workflow} aria-label="Live Tracking">
          <h2>
            <button type="button" className={styles.launch} aria-label="Open Live Tracking" onClick={() => { navigate("live"); }}>
              <ScanIcon className="icon" aria-hidden="true" />Live Tracking
              <ArrowRightIcon className="icon" aria-hidden="true" />
            </button>
          </h2>
          <div className={styles.live}>
            <div className={styles.line}>
              <strong>{!live?.layers.radar.visible ? "Radar Off" : live.radarScope === "site" ? live.radarSite ?? "Site Radar" : "Radar Mosaic"}</strong>
              <small>{LIVE_HISTORY_MINUTES} min replay</small>
            </div>
            <p>Satellite, surface observations, warnings and storm reports</p>
            <details>
              <summary>Site Radar Products <CaretDownIcon className="chevron icon-sm" aria-hidden="true" /></summary>
              <p>Available products vary by site and include Correlation Coefficient and Enhanced Echo Tops.</p>
            </details>
          </div>
        </section>
        <section className={styles.workflow} aria-labelledby="sounding-start-title">
          <div className={styles.soundingHeading}>
            <CellTowerIcon className="icon" aria-hidden="true" />
            <h2 id="sounding-start-title">Soundings</h2>
            {openSoundings > 0 ? <small>{String(openSoundings)} open</small> : null}
          </div>
          {active === null ? null : (
            <button type="button" className={styles.resume} aria-label="Resume sounding" aria-description={active.title}
              onClick={() => { navigate("sounding"); }}>
              <span>Resume</span><strong title={active.title}>{active.title}</strong>
              <ArrowRightIcon className="icon-sm" aria-hidden="true" />
            </button>
          )}
          <div className={styles.sources}>
            {SOURCES.map(({ source, label, hint, icon: Icon }) => (
              <button type="button" key={source} className={styles.source} title={hint}
                onClick={() => { useSoundingStore.getState().setSource(source); navigate("sounding"); }}>
                <Icon className="icon" aria-hidden="true" />{label}
              </button>
            ))}
          </div>
        </section>
      </div>
    </div>
    <OverviewDiagnostics models={context?.models} />
    <footer className={styles.footer}>
      <div className={styles.repoPrompt}>
        <p>Support SHARPpy Reimagined with a star on GitHub.</p>
        <a className={styles.repoLink} href="https://github.com/ShianMike/SHARPpy-Reimagined" target="_blank" rel="noopener noreferrer">
          <StarIcon className="icon-sm" aria-hidden="true" /> Star the Repo
        </a>
      </div>
      <div className={styles.catalogue}><span>{forecast.status === "loading" ? "Models loading…" : context === null ? "Model catalogue unavailable" : `${String(context.models.length)} forecast models`}</span><span>{catalog.isError ? "Parameter catalogue unavailable" : catalog.data === undefined ? "Parameters loading…" : `${String(coreMapParameters(catalog.data.fieldModel, catalog.data.products).length)} map parameters`}</span><span>{stations.isError ? "Station catalogue unavailable" : stations.data === undefined ? "Stations loading…" : `${String(stations.data.stations.length)} stations`}</span><span>Times in UTC</span></div>
    </footer>
  </div>;
}
