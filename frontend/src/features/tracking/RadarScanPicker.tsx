import { CaretDownIcon, ClockIcon, DotsSixIcon, RadioIcon, XIcon } from "@phosphor-icons/react";
import { useState, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { usePanelRadar, useRadarFrame, useRadarSiteFrame } from "../../map/mapQueries";
import { LIVE_MINUTE, liveTimestamp, useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { panelLayers, panelWeather, useMapStore } from "../../stores/mapStore";
import { IconAction } from "../../ui/Controls";
import controls from "../toolbar/ForecastControls.module.css";
import styles from "./RadarScanPicker.module.css";
import hints from "../../ui/HoverHint.module.css";

export function RadarScanPicker({ onSelect }: { onSelect: (time: number) => void }): ReactNode {
  const [open, setOpen] = useState(false);
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const now = useLiveTrackingStore((state) => state.now);
  const selectedTime = useLiveTrackingStore((state) => state.selectedTime);
  const scope = useMapStore((state) => panelWeather(state).radarScope);
  const visible = useMapStore((state) => panelLayers(state, state.activePanel).radar.visible);
  const { site, product, tilt } = usePanelRadar();
  const mosaic = useRadarFrame(product, false, selectedTime === null ? null : liveTimestamp(selectedTime));
  const antenna = useRadarSiteFrame(product, site, false, selectedTime === null ? null : liveTimestamp(selectedTime), tilt);
  const radar = scope === "site" ? antenna : mosaic;
  const scanTime = Date.parse(radar.data?.validTime ?? "");
  const hasScan = Number.isFinite(scanTime);
  const scan = hasScan ? liveTimestamp(scanTime) : null;
  const scanLabel = scan?.replace("T", " ").replace("Z", " UTC");
  const age = hasScan ? Math.max(0, Math.floor((now - scanTime) / LIVE_MINUTE)) : 0;
  const close = (): void => { setOpen(false); anchor?.focus(); };
  const status = !visible ? "Radar layer hidden" : radar.isError ? hasScan ? "Update failed. Showing the last loaded scan." : "Radar scan unavailable"
    : !hasScan ? radar.isFetching ? "Loading radar scan…" : radar.data === undefined ? "No radar scan loaded" : "Provider did not supply a scan time"
    : selectedTime !== null ? `Viewing ${liveTimestamp(selectedTime).replace("T", " ").replace("Z", " UTC")}`
    : radar.isFetching ? "Updating automatically…" : "Updates automatically";
  return <>
    <button type="button" className={cx(controls.trigger, hints.target)} aria-label="Radar scan time" aria-haspopup="dialog" aria-expanded={open}
      aria-description={visible && scanLabel !== undefined ? scanLabel : status}
      onClick={(event) => { setAnchor(event.currentTarget); setOpen(!open); }}>
      <ClockIcon className="icon-sm" aria-hidden="true" /><span className={controls.triggerCopy}><span className={controls.name}>Scan</span>
        <strong>{scan === null || !visible ? selectedTime === null ? "Live" : "History" : `${scan.slice(11, 16)} UTC`}</strong>
        {scan !== null && visible ? <strong className={controls.compactValue}>{scan.slice(11, 16)}Z</strong> : null}
      </span><CaretDownIcon className="chevron icon-sm" aria-hidden="true" />
      <span className={hints.hint} data-side="bottom" aria-hidden="true">See the actual radar scan time.</span>
    </button>
    <Popover open={open} anchor={anchor} movable keepPosition role="dialog" label="Radar Time" initialFocus="first" width="content"
      className={cx(controls.picker, controls.forecastPicker, styles.picker)} onClose={() => { setOpen(false); }}>
      <header className={controls.dialogHeader} data-popover-drag>
        <IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move aria-description="Drag to move. Arrow keys move the popup; Home centers it on the screen." />
        <h2>Radar Time</h2><IconAction icon={XIcon} size="sm" label="Close radar time" onClick={close} />
      </header>
      <div className={cx(controls.dialogBody, styles.body)}>
        <div className={styles.summary}>
          <span>{selectedTime === null ? "Latest Scan" : "Displayed Scan"}</span>
          {visible && scan !== null ? <span data-delayed={age > 10 && selectedTime === null}>{selectedTime === null
            ? `${String(age)} min old${age > 10 ? " · Delayed scan" : ""}`
            : "History"}</span> : null}
        </div>
        {visible && scan !== null ? <time dateTime={scan}>{scanLabel}</time>
          : <strong>Scan time unavailable</strong>}
        <p role="status" data-feedback={!visible ? undefined : radar.isError ? "warning" : radar.isFetching ? "loading" : undefined}>{status}</p>
      </div>
      {selectedTime === null ? null : <footer className={cx(controls.pickerFooter, styles.footer)}>
        <button type="button" aria-label="Return to Live" onClick={() => { onSelect(now); close(); }}>
          <RadioIcon className="icon-sm" aria-hidden="true" />Return to Live
        </button>
      </footer>}
    </Popover>
  </>;
}
