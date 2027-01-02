import { ArrowRightIcon } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { MapDetailPopup } from "./MapDetailPopup";
import { NwsBulletin } from "./NwsBulletin";
import { formatUtc } from "../../features/sounding/soundingTime";
import { useBackendClient } from "../../lib/backend/BackendProvider";
import { BASE_QUERY_OPTIONS, mapKeys } from "../../lib/backend/queryOptions";
import { panelLayers, useMapStore } from "../../stores/mapStore";
import type { WeatherAlert } from "../../types/weatherAlerts";
import { Action } from "../../ui/Controls";
import { useHoverStore } from "../hover/hoverStore";
import { containsPoint } from "../layers/outlookGeometry";
import styles from "./MapDetailPopup.module.css";

export function WeatherAlertPopup({ panel, alerts }: { panel: number; alerts: readonly WeatherAlert[] | null }) {
  const pick = useHoverStore((state) => state.pinned?.kind === "alert" && state.pinned.panel === panel ? state.pinned : null);
  const warnings = useMapStore((state) => panelLayers(state, panel).warnings.visible);
  const watches = useMapStore((state) => panelLayers(state, panel).watches.visible);
  const matches = useMemo(() => {
    if (pick === null || alerts === null) return [];
    const { id, point } = pick;
    const visible = alerts.filter((alert) => alert.kind === "warning" ? warnings : watches);
    // Keep edge clicks even if the cursor is just outside the polygon's stroke.
    const hit = visible.find((alert) => alert.id === id);
    if (hit === undefined) return [];
    if (point === null) return [hit];
    return [hit, ...visible.filter((alert) => alert !== hit && alert.polygons.some((polygon) => containsPoint(polygon, point)))];
  }, [alerts, pick, warnings, watches]);
  useEffect(() => {
    if (pick !== null && matches.length === 0) useHoverStore.getState().pin(null);
  }, [pick, matches]);
  const first = matches[0];
  return first === undefined ? null : <AlertDialog key={first.id} first={first} matches={matches} />;
}

function AlertDialog({ first, matches }: { first: WeatherAlert; matches: readonly WeatherAlert[] }) {
  const [selected, setSelected] = useState(first.id);
  const index = Math.max(0, matches.findIndex((item) => item.id === selected));
  const alert = matches[index] ?? first;
  const next = matches[index + 1] ?? first;
  const client = useBackendClient();
  const { data, isFetching, refetch } = useQuery({
    ...BASE_QUERY_OPTIONS,
    queryKey: mapKeys.alertDetail(alert.id),
    queryFn: () => client.getWeatherAlertDetail(alert.id),
    // CAP updates have a new ID. Reopening this issuance can reuse the exact text.
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });

  const timing = <div className={styles.times}>
    <span>Issued <time dateTime={alert.issued}>{formatUtc(alert.issued)}</time></span>
    <span>Expires <time dateTime={alert.expires}>{formatUtc(alert.expires)}</time></span>
  </div>;
  const navigation = matches.length > 1 ? <>
    <span>{index + 1} of {matches.length}</span>
    <Action aria-label={`Next alert, ${next.event}`} onClick={() => { setSelected(next.id); }}>
      {next.event} <ArrowRightIcon className="icon-sm" aria-hidden="true" />
    </Action>
  </> : undefined;
  return <MapDetailPopup title={alert.event} colour={alert.colour} closeLabel="Close alert"
    subtitle={data?.senderName ?? `NWS ${alert.office}`} timing={timing} bodyKey={alert.id} footer={navigation}>
    {data !== undefined ? <>
      {data.areaDesc === null ? null : <p className={styles.area}>{data.areaDesc}</p>}
      <NwsBulletin text={data.description} />
      {data.instruction === null ? null : <section className={styles.instructions}>
        <h3>NWS Instructions</h3>
        <NwsBulletin text={data.instruction} />
      </section>}
    </> : isFetching ? <p role="status" data-feedback="loading">Loading NWS bulletin…</p> : <>
      <p role="alert" data-feedback="danger">Couldn’t load the full NWS bulletin.</p>
      <Action onClick={() => { void refetch(); }}>Retry</Action>
    </>}
  </MapDetailPopup>;
}
