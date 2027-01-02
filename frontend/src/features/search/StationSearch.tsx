// Search and results share one movable popup and one keyboard focus boundary.
import { ArrowUpRightIcon, DotsSixIcon, MapPinIcon, CrosshairIcon, MagnifyingGlassIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { useRadarSites } from "../../map/mapQueries";
import { panelRadar, radarSiteCode, radarSiteCountry } from "../../map/panelRadar";
import { useAppStore } from "../../stores/appStore";
import { panelWeather, useMapStore } from "../../stores/mapStore";
import { displayName, formatCoordinates } from "../../stations/stationFormat";
import { useStationCatalog } from "../../stations/stationQueries";
import { fold, MAX_QUERY_LENGTH, pythonStrip, SEARCH_LIMIT, searchStations } from "../../stations/stationSearch";
import type { Station } from "../../types/contracts";
import type { RadarSite } from "../../types/map";
import { IconAction } from "../../ui/Controls";
import { SoundingErrorNotice } from "../sounding/SoundingErrorNotice";
import picker from "../toolbar/ForecastControls.module.css";
import { LoadingStatus } from "../../ui/LoadingStatus";
import styles from "./StationSearch.module.css";

export const STATION_SEARCH_INPUT_ID = "station-search";
export const STATION_SEARCH_TRIGGER_ID = "station-search-trigger";
const NO_STATIONS: readonly Station[] = [], NO_RADARS: readonly RadarSite[] = [];

export function StationSearch(): ReactNode {
  const live = useAppStore((state) => state.activeWorkspace === "live");
  const listId = useId();
  const catalog = useStationCatalog();
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [section, setSection] = useState<"stations" | "radar">("stations");
  const [active, setActive] = useState(-1);
  if (!live && section === "radar") { setSection("stations"); setQuery(""); setActive(-1); }
  const input = useRef<HTMLInputElement>(null);
  const radar = useRadarSites(open && live && section === "radar");
  const stations = catalog.data?.stations ?? NO_STATIONS, sites = radar.data?.sites ?? NO_RADARS;
  const source = section === "radar" ? radar : catalog;
  const disabled = source.data === undefined;
  const trimmed = pythonStrip(query.slice(0, MAX_QUERY_LENGTH));
  const foldedSites = useMemo(
    () => sites.map((site) => ({ site, text: fold(`${site.id} ${site.name ?? ""} ${site.country ?? ""} ${radarSiteCountry(site) ?? ""}`) })),
    [sites],
  );
  const results: readonly (Station | RadarSite)[] = useMemo(() => {
    if (section === "stations") return trimmed === "" ? stations.slice(0, SEARCH_LIMIT) : searchStations(stations, query);
    if (trimmed === "") return sites.slice(0, SEARCH_LIMIT);
    const needle = fold(trimmed);
    const matches: RadarSite[] = [];
    for (const entry of foldedSites) {
      if (entry.text.includes(needle)) {
        matches.push(entry.site);
        if (matches.length >= SEARCH_LIMIT) break;
      }
    }
    return matches;
  }, [section, stations, sites, foldedSites, query, trimmed]);
  const showList = !disabled;
  const label = section === "stations" ? "Search stations" : "Search radar sites";
  const placeholder = disabled ? source.status === "pending" ? section === "stations" ? "Loading stations" : "Loading radar sites"
    : section === "stations" ? "Stations unavailable" : "Radar sites unavailable" : section === "stations" ? "Station name or ID…" : "Radar code or place name…";
  const currentActive = active >= 0 && active < results.length ? active : -1;
  const optionId = (index: number): string => `${listId}-option-${String(index)}`;
  const activeId = showList && currentActive !== -1 ? optionId(currentActive) : undefined;
  useEffect(() => { if (activeId !== undefined) document.getElementById(activeId)?.scrollIntoView({ block: "nearest" }); }, [activeId]);
  useEffect(() => { if (open && !disabled) input.current?.focus(); }, [open, section, disabled]);

  const close = (): void => { setOpen(false); };
  const done = (): void => { close(); anchor?.focus(); };
  const choose = (location: Station | RadarSite): void => {
    if ("source" in location) {
      useAppStore.getState().selectStation(location.id);
      useMapStore.getState().requestFocus(location.id);
    } else if (useAppStore.getState().activeWorkspace === "live") {
      const map = useMapStore.getState();
      if (map.livePanels[map.activePanel]?.radarScope !== "site") map.setRadarScope("site");
      map.setRadarSite(location.id);
      const weather = panelWeather(useMapStore.getState());
      const selection = panelRadar(weather, null, sites);
      if (selection.product !== weather.radarProduct) map.setRadarProduct(selection.product);
      if (selection.tilt !== weather.radarTilt) map.setRadarTilt(selection.tilt);
      map.setLayerVisible("radar", true);
      map.requestFocus(location.id, { latitude: location.latitude, longitude: location.longitude });
    }
    done();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (results.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActive(() => currentActive === -1 ? 0 : Math.min(results.length - 1, Math.max(0, currentActive + step)));
    } else if (event.key === "Enter") {
      const location = results[currentActive] ?? results[0];
      if (showList && location !== undefined) { event.preventDefault(); choose(location); }
    }
  };

  return <>
    <IconAction ref={setAnchor} id={STATION_SEARCH_TRIGGER_ID} icon={MagnifyingGlassIcon} label="Search stations" hintSide="bottom-end"
      aria-description="Find sounding stations and radar sites." aria-haspopup="dialog" aria-expanded={open} aria-controls={open ? "map-search-popup" : undefined}
      aria-keyshortcuts="Control+K Meta+K /" onClick={() => { if (open) close(); else { setQuery(""); setSection("stations"); setActive(-1); setOpen(true); } }} />
    <Popover open={open} anchor={anchor} onClose={close} role="dialog" label="Station search" movable
      initialFocus={disabled ? "container" : "first"} width="content" id="map-search-popup" className={styles.popover}>
      <header className={picker.dialogHeader} data-popover-drag>
        <IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move aria-description="Drag to move. Arrow keys move the popup; Home centers it on the screen." />
        <h2>Search</h2><IconAction icon={XIcon} size="sm" label="Close search" onClick={done} />
      </header>
      <div className={styles.sections} role="group" aria-label="Search categories">
        <button type="button" aria-pressed={section === "stations"} onClick={() => { setSection("stations"); setQuery(""); setActive(-1); }}><MapPinIcon className="icon-sm" aria-hidden="true" />Stations</button>
        <button type="button" aria-pressed={section === "radar"} disabled={!live} title={live ? undefined : "Radar sites are available in Live Tracking."}
          onClick={() => { setSection("radar"); setQuery(""); setActive(-1); }}><CrosshairIcon className="icon-sm" aria-hidden="true" />Radar Sites</button>
      </div>
      <div className={styles.field} data-disabled={disabled}>
        <MagnifyingGlassIcon className={cx("icon icon-sm", styles.icon)} aria-hidden="true" />
        <input ref={input} data-autofocus id={STATION_SEARCH_INPUT_ID} className={styles.input} type="text" role="combobox"
          aria-label={label} aria-expanded={showList} aria-controls={showList ? listId : undefined}
          aria-autocomplete="list" aria-activedescendant={activeId}
          autoComplete="off" spellCheck={false} maxLength={MAX_QUERY_LENGTH} placeholder={placeholder} disabled={disabled} value={query}
          onChange={(event) => { setQuery(event.target.value); setActive(-1); }} onKeyDown={onKeyDown} />
        {query === "" ? null : <IconAction icon={XIcon} size="sm" label="Clear search" onClick={() => { setQuery(""); setActive(-1); input.current?.focus(); }} />}
      </div>
      <div className={styles.listHeading}><span>{section === "stations" ? "Sounding Stations" : "Radar Sites"}</span><span>{results.length} shown</span></div>
      {showList ? <div role="listbox" aria-label={section === "stations" ? "Station results" : "Radar site results"} id={listId} className={styles.results} data-testid="station-results">
        {results.length === 0 ? <div className={styles.empty} role="option" aria-selected="false" aria-disabled="true">
          {trimmed === "" ? `No ${section === "stations" ? "stations" : "radar sites"} available` : `No ${section === "stations" ? "stations" : "radar sites"} match "${trimmed}"`}
        </div> : results.map((location, index) => {
          const isStation = "source" in location;
          const name = isStation ? displayName(location.name) : radarSiteCode(location.id);
          const coordinates = formatCoordinates(location);
          const detail = isStation ? coordinates : [location.name === name ? undefined : location.name,
            location.id === name ? undefined : location.id, radarSiteCountry(location), coordinates].filter(Boolean).join(" · ");
          const text = isStation ? `${location.id} ${name}` : name;
          return <div key={location.id} id={optionId(index)} role="option" aria-selected={index === currentActive}
            className={styles.option} title={text} aria-label={text} aria-description={isStation ? undefined : detail}
            onMouseDown={(event) => { event.preventDefault(); }} onClick={() => { choose(location); }}>
            {isStation ? <span className={cx(styles.id, "tabular")}>{location.id}</span> : null}
            <span className={styles.name}>{name}<small>{detail}</small></span><ArrowUpRightIcon className="icon-sm" aria-hidden="true" />
          </div>;
        })}
      </div> : source.isError ? <SoundingErrorNotice error={source.error} operation={section === "stations" ? "get_station_catalog" : "get_radar_sites"}
        onRetry={() => { void source.refetch(); }} busy={source.isFetching} testId="search-error" />
        : <div className={styles.empty}><LoadingStatus>{placeholder}</LoadingStatus></div>}
      <footer className={styles.footer}><span>{section === "stations" ? `${String(stations.length)} stations · select to inspect` : `${String(sites.length)} radar sites · select to view`}</span><span>↑ ↓ Browse · Enter Select</span></footer>
    </Popover>
  </>;
}
