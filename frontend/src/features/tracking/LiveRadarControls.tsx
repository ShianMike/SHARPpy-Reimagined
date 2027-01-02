import { BroadcastIcon, GlobeIcon, StackIcon, CrosshairIcon } from "@phosphor-icons/react";
import { useMemo, useState, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useMapCatalog, usePanelRadar, useRadarSiteFrame, useRadarSites } from "../../map/mapQueries";
import { nearestRadarSite } from "../../map/nearestSite";
import { radarNetwork, radarNetworkLabel, radarSiteCode, radarSiteOption } from "../../map/panelRadar";
import { DEFAULT_CAMERA_CENTER } from "../../map/runtime/camera";
import { panelWeather, useMapStore } from "../../stores/mapStore";
import { Surface } from "../../ui/Surface";
import { RadarTiltSelect } from "./RadarTiltSelect";
import { useWeatherTime } from "./useWeatherTime";
import { SourceSelect } from "../sounding/SourceFields";
import controls from "../toolbar/ForecastControls.module.css";
import styles from "./LiveRadarControls.module.css";

const compactProducts: Readonly<Record<string, string>> = {
  "composite-reflectivity": "Comp. refl.", "base-reflectivity": "Base refl.", reflectivity: "Base refl.",
  "correlation-coefficient": "CC", "echo-tops": "Echo tops", hydrometeor: "HCA",
  "storm-total": "Storm total", "one-hour": "1 h precip",
};

export function LiveRadarControls({ className, scansRef }: { className?: string | undefined; scansRef?: ((element: HTMLDivElement | null) => void) | undefined }): ReactNode {
  const panel = useMapStore((state) => state.activePanel);
  const { radarScope: scope, radarSite: site } = useMapStore((state) => panelWeather(state));
  const catalog = useMapCatalog();
  const sites = useRadarSites(true);
  const [networksByPanel, setNetworksByPanel] = useState<Readonly<Record<number, string>>>({});
  const network = networksByPanel[panel] ?? "all";
  const setNetwork = (country: string): void => {
    setNetworksByPanel((current) => current[panel] === country ? current : { ...current, [panel]: country });
  };
  const entries = useMemo(() => sites.data?.sites ?? [], [sites.data]);
  const selectedSite = entries.find((item) => item.id === site);
  const activeNetwork = selectedSite !== undefined && network !== "all" && radarNetwork(selectedSite) !== network ? "all" : network;
  const networks = useMemo(() => [...new Set(entries.map(radarNetwork))].map((country) => {
    const [label = country, providerName] = radarNetworkLabel(country).split(" · ");
    return { value: country, label, shortLabel: country.replace("MRRL:", ""),
      detail: country === "OPERA" ? "OPERA · compatible scans only" : providerName };
  }), [entries]);
  const siteOptions = useMemo(() => entries.filter((item) => activeNetwork === "all" || radarNetwork(item) === activeNetwork)
    .map(radarSiteOption).sort((a, b) => a.label.localeCompare(b.label) || a.value.localeCompare(b.value)), [activeNetwork, entries]);
  const { site: effectiveSite, siteCode, product, tilt, tiltable, supportedProducts, provider } = usePanelRadar();
  const products = ((scope === "site" ? catalog.data?.siteProducts : catalog.data?.radarProducts) ?? [])
    .filter((item) => scope !== "site" || supportedProducts === undefined || supportedProducts.includes(item.key));
  const selected = products.find((item) => item.key === product) ?? products[0];
  const scan = useRadarSiteFrame(product, effectiveSite, false, useWeatherTime(), tilt).data;
  const german = entries.find((item) => item.id === effectiveSite)?.country === "DE" || /^D[A-Z]{3}$/.test(effectiveSite ?? "");
  const [tiltLabel, compactTilt] = scope === "site" && german ? ["Variable", "Varies"]
    : scope === "mosaic" && selected?.key === "composite-reflectivity" ? ["All tilts", "All"]
    : selected?.key === "echo-tops" ? ["Full volume", "Full"]
    : selected?.key === "reflectivity" || selected?.key === "base-reflectivity" || selected?.key === "velocity" || selected?.key === "hydrometeor"
      ? ["Lowest available", "Low"] : ["Not applicable", "N/A"];
  return <Surface className={cx(controls.fields, controls.fiveFields, styles.fields, className)} data-motion="fade" role="group" aria-label="Live radar" aria-description={`Controls for Panel ${String(panel + 1)}. Available elevations depend on the radar and its scan pattern.`} data-testid="live-radar-fields">
    <SourceSelect label="Network" toolbarIcon={GlobeIcon} popup="list" value={activeNetwork}
      options={[{ value: "all", label: "All networks", shortLabel: "All" }, ...networks]}
      onChange={(country) => {
        setNetwork(country);
        if (country === "all") return;
        const state = useMapStore.getState();
        const center = state.cameraSnapshot?.center ?? DEFAULT_CAMERA_CENTER;
        const id = nearestRadarSite(entries.filter((item) => radarNetwork(item) === country), center[1], center[0]);
        const target = entries.find((item) => item.id === id);
        if (target !== undefined) {
          state.setRadarScope("site"); state.setRadarSite(target.id);
          state.requestFocus(target.id, { latitude: target.latitude, longitude: target.longitude });
        }
      }} />
    <SourceSelect label="Site" toolbarIcon={BroadcastIcon} popup="list" searchLabel="Find a radar by code or place name"
      value={scope === "mosaic" ? "mosaic" : site ?? "nearest"}
      options={[
        ...(activeNetwork === "all" || activeNetwork === "US" ? [{ value: "mosaic", label: "CONUS mosaic", shortLabel: "Mosaic" }] : []),
        ...(activeNetwork === "all" ? [{ value: "nearest", label: "Nearest site", shortLabel: "Auto", detail: scope === "site" && site === null ? siteCode ?? undefined : undefined }] : []),
        ...(scope === "site" && site !== null && selectedSite === undefined ? [{ value: site, label: radarSiteCode(site) }] : []),
        ...siteOptions,
      ]}
      onChange={(value) => {
        if (value === "nearest" || value === "mosaic") setNetwork("all");
        const state = useMapStore.getState();
        const next = value === "mosaic" ? "mosaic" : "site";
        if (panelWeather(state).radarScope !== next) state.setRadarScope(next);
        state.setRadarSite(value === "nearest" || value === "mosaic" ? null : value);
        const selectedSite = sites.data?.sites.find((item) => item.id === value);
        if (selectedSite !== undefined) state.requestFocus(selectedSite.id, { latitude: selectedSite.latitude, longitude: selectedSite.longitude });
      }} />
    <SourceSelect label={`Site Product${panel > 0 ? ` · ${String(panel + 1)}` : ""}`} inlineLabel={panel > 0 ? `Product · ${String(panel + 1)}` : "Product"} toolbarIcon={CrosshairIcon} popup="list" value={selected?.key ?? ""} disabled={products.length === 0}
      options={products.length === 0 ? [{ value: "", label: catalog.isError ? "Unavailable" : "Loading…" }] : products.map(({ key, label, units }) => {
        const mrrl = provider === "MRRL" && key === "reflectivity";
        const shortLabel = mrrl ? "Refl." : compactProducts[key];
        return { value: key, label: mrrl ? "Reflectivity" : label,
          ...(shortLabel && { shortLabel }), detail: units };
      })}
      onChange={useMapStore.getState().setRadarProduct} />
    <div ref={scansRef} className={controls.select} />
    {tiltable && selected !== undefined ? <RadarTiltSelect label="Site Tilt" toolbarIcon={StackIcon} site={effectiveSite} product={selected.key} tilt={tilt} angle={scan?.elevationAngle} />
      : <button type="button" className={controls.trigger} aria-label="Site Tilt" aria-description={german && scope === "site" ? "DWD precipitation scans vary their elevation with direction." : scope === "site" && tiltLabel === "Lowest available" ? "This radar provides its lowest available elevation." : "Choose Base Reflectivity, Velocity or Correlation Coefficient to select an elevation. Accumulations and Enhanced Echo Tops use the full volume."} disabled>
        <StackIcon className="icon-sm" aria-hidden="true" /><span className={controls.triggerCopy}><span className={controls.name}>Tilt</span>
          <strong>{tiltLabel}</strong><strong className={controls.compactValue} data-length={tiltLabel.length > 12 ? "medium" : undefined}>{compactTilt}</strong></span>
      </button>}
  </Surface>;
}
