import { ArrowClockwiseIcon, BellIcon, BroadcastIcon, GlobeIcon, MapTrifoldIcon, PathIcon, ThermometerIcon, WindIcon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { useGraphicsStore } from "../../stores/graphicsStore";
import type { PanelLayout } from "../../stores/mapStore";
import { Action } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import type { PanelIssue } from "../panelScene";
import styles from "./MapPanel.module.css";

const names = { radar: "radar", satellite: "satellite", alerts: "NWS alerts", surface: "surface observations", wind: "wind and contours", isobars: "isobars" };
const icons = { radar: BroadcastIcon, satellite: GlobeIcon, alerts: BellIcon, surface: ThermometerIcon, wind: WindIcon, isobars: PathIcon };

export function PanelFeedback({ panel, layout, stopped, issues }: {
  panel: number; layout: PanelLayout; stopped: boolean; issues: readonly PanelIssue[];
}): ReactNode {
  if (!stopped && issues.length === 0) return null;
  const name = `Panel ${String(panel + 1)}`;
  return <Surface className={styles.notice} data-feedback={stopped ? "danger" : "warning"} data-stopped={stopped} data-split={layout > 1} role="alert" aria-label={`${name} map status`}>
    {stopped ? <div className={styles.problem}>
      <MapTrifoldIcon className="icon" aria-hidden="true" />
      <strong>{name} drawing stopped</strong>
      <Action onClick={() => { useGraphicsStore.getState().retryMap(); }}>
        <ArrowClockwiseIcon className="icon-sm" aria-hidden="true" />Reload maps
      </Action>
    </div> : <>
      {layout > 1 ? <div className={styles.panelName}>{name}</div> : null}
      {issues.map(({ layer, title, detail, retry, busy }) => {
        const Icon = icons[layer];
        return <div key={layer} className={styles.problem}>
          <Icon className="icon" aria-hidden="true" />
          <div><strong>{title}</strong>{detail ? <p>{detail}</p> : null}</div>
          <Action aria-label={`Retry ${layer === "radar" ? title : names[layer]}`} aria-busy={busy} disabled={busy} onClick={retry}>
            <ArrowClockwiseIcon className="icon-sm" aria-hidden="true" />{busy ? "Retrying" : "Retry"}
          </Action>
        </div>;
      })}
    </>}
  </Surface>;
}
