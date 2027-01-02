import { hashKey, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { mapKeys } from "../../lib/backend/queryOptions";
import { mapCaptureSources } from "../../map/runtime/mapCapture";
import { useUiStore } from "../../stores/uiStore";
import type { FieldFrame } from "../../types/map";
import { addHours, compactUtc, forecastLabel } from "../sounding/soundingTime";
import type { ForecastContext } from "../forecast/useForecast";
import type { ForecastExportOptions } from "./exportForecast";
import { composeForecast } from "./forecastComposition";
import styles from "./ForecastExportDialog.module.css";

type Panels = NonNullable<ForecastExportOptions["panels"]>;

/** Show which hours will be included even when no safe map snapshot is available. */
function SelectedTimes({ context, selected }: { context: ForecastContext; selected: readonly number[] }): ReactNode {
  const first = selected[0], last = selected.at(-1);
  if (first === undefined || last === undefined) return <strong>No hours selected</strong>;
  const start = addHours(context.run, first), end = addHours(context.run, last);
  const from = context.hours[0] ?? first, to = context.hours.at(-1) ?? last;
  const ticks = (hours: readonly number[]) => hours.map(hour => `M${String(hour - from + 0.5)} 1V9`).join("");
  return <>
    <strong>
      <time dateTime={start}>{compactUtc(start)}</time>
      {last !== first ? <> – <time dateTime={end}>{compactUtc(end)}</time></> : null}
    </strong>
    <svg className={styles.sequence} aria-hidden="true" viewBox={`0 0 ${String(to - from + 1)} 10`} preserveAspectRatio="none">
      <path d={ticks(context.hours)} vectorEffect="non-scaling-stroke" />
      <path d={ticks(selected)} vectorEffect="non-scaling-stroke" />
    </svg>
  </>;
}

/** Snapshot the displayed hour only. Never move the timeline or prefetch the selected sequence. */
export function ForecastMapPreview({ context, panels, selected, paused, drawing }: {
  context: ForecastContext; panels: Panels; selected: readonly number[]; paused: boolean; drawing: boolean;
}): ReactNode {
  const canvas = useRef<HTMLCanvasElement>(null);
  const units = useUiStore((state) => state.units);
  const client = useQueryClient();
  const { model, run, hour } = context;
  const view = useMemo(() => {
    const parts = panels.map(({ panel, product, productKey }) => {
      const key = productKey ?? product.key;
      return { panel, product, key: mapKeys.field(key, run, hour, model.key),
        request: { model: model.key, runTime: run, product: key, forecastHour: hour } };
    });
    const hashes = new Set(parts.map(({ key }) => hashKey(key)));
    return {
      parts, units, run, model, hour,
      subscribe: (notify: () => void) => client.getQueryCache().subscribe(({ query }) => {
        if (hashes.has(query.queryHash)) notify();
      }),
      loaded: () => parts.length > 0 && parts.every(({ key, request }) => {
        const frame = client.getQueryData<FieldFrame>(key);
        return frame?.product === request.product && frame.runTime === run && frame.forecastHour === hour;
      }),
    };
  }, [client, panels, model, run, hour, units]);
  const [snapshot, setSnapshot] = useState<{ view: typeof view; ready: boolean } | null>(null);
  const loaded = useSyncExternalStore(view.subscribe, view.loaded);

  useEffect(() => {
    const target = canvas.current;
    if (target === null || !loaded || paused || drawing || snapshot?.view === view) return;
    const { parts, model, run, hour, units } = view;
    const controller = new AbortController();
    const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(2500)]);
    const capture = async () => {
      target.width = 1280;
      target.height = 720;
      const ctx = target.getContext("2d");
      if (!ctx) return false;
      const width = parts.length === 1 ? target.width : target.width / 2;
      const height = parts.length === 4 ? target.height / 2 : target.height;
      for (const [i, part] of parts.entries()) {
        const source = mapCaptureSources.get(part.panel);
        const frame = client.getQueryData<FieldFrame>(part.key);
        if (!source || !frame) return false;
        const map = await source.captureFrame(part.request, signal);
        const cell = document.createElement("canvas");
        try {
          if (signal.aborted || mapCaptureSources.get(part.panel) !== source) return false;
          composeForecast(cell, { map, frame: { forecastHour: hour, validTime: frame.validTime, attribution: frame.attribution,
            ...(source.attribution && { basemapAttribution: source.attribution() }) } },
          { model: model.label, run, product: part.product, width, height, units });
          ctx.drawImage(cell, (i % 2) * width, Math.floor(i / 2) * height);
        } finally {
          map.width = 0; map.height = 0;
          cell.width = 0; cell.height = 0;
        }
      }
      return true;
    };
    // The requested export still works when a transient frame cannot be previewed.
    const finish = (ready: boolean) => { if (!controller.signal.aborted) setSnapshot({ view, ready }); };
    void capture().then(finish, () => { finish(false); });
    return () => { controller.abort(); };
  }, [client, drawing, loaded, paused, snapshot, view]);

  const shown = !drawing && snapshot?.view === view && snapshot.ready;
  const preparing = !drawing && snapshot?.view !== view && loaded && !paused;
  return <>
    <canvas ref={canvas} hidden={!shown} aria-label={`Current map at ${forecastLabel(hour)}`} />
    {!shown ? <div className={styles.framing}>
      <SelectedTimes context={context} selected={selected} />
      <span data-feedback={preparing ? "loading" : undefined}>{drawing ? "Drawing and disclaimer appear on export"
        : preparing ? "Preparing map preview…" : "Preview available during export"}</span>
    </div> : null}
  </>;
}
