import { ArrowClockwiseIcon, CopyIcon, DownloadSimpleIcon, FilmStripIcon, DotsSixIcon, ImageIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Popover } from "../../components/Popover";
import { ForecastMapPreview } from "./ForecastMapPreview";
import { cx } from "../../lib/cx";
import { useBackendClient } from "../../lib/backend/BackendProvider";
import { copyPngToClipboard, useCanCopyPng } from "../../lib/imageClipboard";
import { useAppStore } from "../../stores/appStore";
import { useForecastDrawingStore } from "../../stores/forecastDrawingStore";
import { useMapStore, panelLayers, panelProduct } from "../../stores/mapStore";
import { useMapCatalog, useSupportedMapCatalog } from "../../map/catalogQuery";
import { productOf, variantKeyOf } from "../../map/panelField";
import { useForecastStore } from "../../stores/forecastStore";
import { useUiStore } from "../../stores/uiStore";
import { FORECAST_EXPORT_DELAYS, FORECAST_EXPORT_SIZES } from "../../stores/forecastExportSettings";
import { Action, IconAction } from "../../ui/Controls";
import { SourceSelect } from "../sounding/SourceFields";
import { compactUtc, forecastLabel } from "../sounding/soundingTime";
import type { ForecastContext } from "../forecast/useForecast";
import type { FieldProduct } from "../../types/map";
import { exportForecast, forecastExportFilename, type ExportProgress, type ForecastExportOptions } from "./exportForecast";
import { exportImages, type ExportedImage } from "./exportImages";
import { copyForecastGif, useCanCopyGif } from "./forecastClipboard";
import { useObjectUrls } from "../sounding/soundingQueries";
import { ForecastHourSelection } from "./ForecastHourSelection";
import { ForecastDrawingDetailsFields } from "./ForecastDrawingDetailsFields";
import styles from "./ForecastExportDialog.module.css";

const FORMAT_LABELS = { png: "PNG", gif: "GIF", webp: "WebP" };
const STAGES = { loading: "Loading forecast", capturing: "Capturing maps", encoding: "Encoding animation" };

export function ForecastExportDialog({ anchor, context, product, panel, onClose }: {
  anchor: HTMLButtonElement; context: ForecastContext; product: FieldProduct; panel: number; onClose: () => void;
}): ReactNode {
  const mapView = useMapStore((state) => state.view);
  const panelLayout = useMapStore((state) => state.panelLayout);
  const settings = useUiStore(state => state.forecastExport);
  const setSettings = useUiStore(state => state.setForecastExport);
  const scope = panelLayout > 1 ? settings.scope : "panel";
  const panelStatesKey = useMapStore((state) => {
    const indices = scope === "layout" ? Array.from({ length: state.panelLayout }, (_, i) => i) : [panel];
    return indices.map((i) => `${String(i)}\u0001${panelProduct(state, i) ?? ""}\u0001${panelLayers(state, i)["model-field"].visible ? "1" : "0"}`).join("\u0000");
  });
  const panelStates = useMemo(() => panelStatesKey === "" ? [] : panelStatesKey.split("\u0000").map((entry) => {
    const [index = "0", chosen = "", visible = "0"] = entry.split("\u0001");
    return { panel: Number(index), chosen: chosen === "" ? null : chosen, visible: visible === "1" };
  }), [panelStatesKey]);
  const panelChosenProduct = panelStates.find((item) => item.panel === panel)?.chosen ?? null;
  const catalog = useMapCatalog().data;
  const windows = useAppStore((state) => state.platform === "windows");
  const canCopyGif = useCanCopyGif();
  const canCopyPng = useCanCopyPng();
  const { mode, width, delay } = settings;
  const supported = useSupportedMapCatalog(context.model.key, scope === "layout").data;
  const endHour = context.hours.at(-1) ?? context.hour;
  const exportCatalog = useMemo(() => {
    if (catalog === undefined) return supported;
    if (supported === undefined) return catalog;
    const missing = supported.products.filter((item) =>
      item.minimumForecastHour <= endHour && !catalog.products.some((existing) => existing.key === item.key),
    );
    return missing.length === 0 ? catalog : { ...catalog, products: [...catalog.products, ...missing] };
  }, [catalog, supported, endHour]);
  const parts = useMemo(() => scope === "layout" ? panelStates.map(({ panel: index, chosen, visible }) => {
    const resolved = productOf(exportCatalog, chosen, index) ?? undefined;
    return { panel: index, visible, product: resolved, ...(resolved === undefined ? {} : { productKey: variantKeyOf(resolved, chosen) }) };
  }) : [{ panel, visible: panelStates[0]?.visible ?? false, product, productKey: variantKeyOf(product, panelChosenProduct) }],
  [scope, panelStates, exportCatalog, panel, panelChosenProduct, product]);
  const panels = useMemo(() => parts.flatMap((part) => part.product === undefined ? [] : [{
    panel: part.panel, product: part.product, ...(part.productKey === undefined ? {} : { productKey: part.productKey }),
  }]), [parts]);
  const available = parts.every((part) => part.product !== undefined && part.visible);
  const hours = useMemo(() => context.hours.filter((hour) => parts.every((part) =>
    part.product !== undefined && hour >= part.product.minimumForecastHour && (part.product.forecastHours?.includes(hour) ?? true),
  )), [context.hours, parts]);
  const defaultHours = (availableHours: readonly number[], current: number): number[] => {
    const found = availableHours.findIndex((hour) => hour >= current);
    const start = found === -1 ? Math.max(0, availableHours.length - 1) : found;
    return availableHours.slice(start, start + 12);
  };
  const [selected, setSelected] = useState(() => defaultHours(hours, context.hour));
  const [seededEmpty, setSeededEmpty] = useState(() => hours.length === 0);
  if (seededEmpty && hours.length > 0) {
    setSeededEmpty(false);
    setSelected(defaultHours(hours, context.hour));
  }
  const [progress, setProgress] = useState<ExportProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  const [error, setError] = useState("");
  const [result, setResult] = useState<{ files: ExportedImage[]; format: "gif" | "png" | "webp" } | null>(null);
  const [activeFormat, setActiveFormat] = useState<"gif" | "png" | "webp">("gif");
  const [copy, setCopy] = useState<{ blob: Blob; state: "pending" | "copied" | "failed"; message?: string } | null>(null);
  const urls = useObjectUrls(useMemo(() => result?.files.map(file => file.blob) ?? [], [result]));
  const url = urls[0] ?? null;
  const controller = useRef<AbortController | null>(null);
  const preview = useRef<HTMLCanvasElement>(null);
  const fileList = useRef<HTMLUListElement>(null);
  const client = useBackendClient();
  const queryClient = useQueryClient();
  const units = useUiStore((state) => state.units);
  const hasOutlook = useForecastDrawingStore((state) => state.enabled && (state.results[state.product]?.areas.length ?? 0) > 0);
  const includesDrawing = mapView === "map" && hasOutlook;
  const [details, setDetails] = useState(() => useUiStore.getState().forecastDrawingDetails);
  const selectedHours = hours.filter((hour) => selected.includes(hour));
  const height = width * 9 / 16;
  const resetResult = (): void => { setCancelled(false); setResult(null); setProgress(null); setError(""); setCopy(null); };
  const switchMode = (next: "image" | "animation"): void => {
    if (mode === next) return;
    resetResult();
    setSettings({ mode: next });
  };
  useEffect(() => {
    useForecastStore.getState().setPlaying(false);
    return () => { controller.current?.abort(); };
  }, []);
  const dismiss = (): void => { controller.current?.abort(); onClose(); };
  const close = (): void => { dismiss(); anchor.focus(); };
  const start = (format: "gif" | "png" | "webp"): void => {
    if (busy || preview.current === null) return;
    const job = new AbortController();
    controller.current = job;
    if (includesDrawing) useUiStore.getState().setForecastDrawingDetails(details);
    resetResult(); setBusy(true); setActiveFormat(format);
    const options: ForecastExportOptions = { context, product, productKey: variantKeyOf(product, panelChosenProduct), panel, model: context.model.label, run: context.run,
      hours: selectedHours, width, height, delay, units, format, panels };
    // Fixture builds may observe the existing callbacks without adding work to production exports.
    const benchmark = import.meta.env.MODE === "fixture" && format === "gif" ? window.__SHARPPY_GIF_BENCHMARK__ : undefined;
    benchmark?.start(options);
    const produced = format === "png"
      ? exportImages(options, client, queryClient, job.signal, preview.current, (value) => {
        if (!job.signal.aborted) setProgress(value);
      }).then(files => {
        if (!job.signal.aborted) setResult({ files, format: "png" });
      })
      : exportForecast(options, client, queryClient, job.signal, preview.current, (value) => {
        benchmark?.progress(value);
        if (!job.signal.aborted) setProgress(value);
      }).then(blob => {
        benchmark?.finish(blob);
        if (!job.signal.aborted) setResult({ files: [{ blob, filename: forecastExportFilename(options), label: FORMAT_LABELS[format] }], format });
      });
    void produced.then(undefined, (failure: unknown) => {
      benchmark?.fail(failure);
      if (!job.signal.aborted) setError(failure instanceof Error ? failure.message : "Export failed. Check the selected hours and try again.");
    }).finally(() => {
      if (controller.current === job) { controller.current = null; setBusy(false); }
    });
  };
  const resultBlob = result?.files[0]?.blob;
  const currentCopy = copy?.blob === resultBlob ? copy : null;
  const copyFormat = result?.format === "png" ? "PNG" : "GIF";
  const canCopy = result?.format === "gif" ? canCopyGif : result?.format === "png" && result.files.length === 1 && canCopyPng;
  const copyImage = async (): Promise<void> => {
    if (!canCopy || resultBlob === undefined || currentCopy?.state === "pending") return;
    const blob = resultBlob;
    setCopy({ blob, state: "pending" });
    try {
      await (copyFormat === "GIF" ? copyForecastGif(blob) : copyPngToClipboard(blob));
      setCopy((current) => current?.blob === blob ? { blob, state: "copied" } : current);
    } catch (failure) {
      const message = copyFormat === "GIF" && failure instanceof Error && failure.message.startsWith("GIFs over")
        ? failure.message : "This device or browser could not copy the " + copyFormat + ". Save the " + copyFormat + " instead.";
      setCopy((current) => current?.blob === blob ? { blob, state: "failed", message } : current);
    }
  };
  const resultSize = result?.files.reduce((total, file) => total + file.blob.size, 0) ?? 0;
  const count = selectedHours.length;
  const summary = mode === "animation"
    ? `${String(count)} frames · ${String(Number((count * delay / 1000).toFixed(2)))} s loop`
    : `${String(count)} PNG ${count === 1 ? "image" : "images"}`;
  // Capture also reports the hour it is about to draw. Label only completed frames.
  const completed = progress === null ? 0 : activeFormat === "png" ? Math.floor(progress.done / (panels.length + 1))
    : progress.phase === "loading" ? 0 : progress.done;
  const displayedHour = busy && completed > 0 ? selectedHours[completed - 1] : undefined;
  const outputVisible = displayedHour !== undefined || (busy && progress?.phase === "encoding");
  const caption = url !== null ? result?.files[0]?.label : displayedHour !== undefined ? forecastLabel(displayedHour)
    : outputVisible ? "Encoding" : `Map view · ${forecastLabel(context.hour)}`;
  const issue = !available ? { title: "Panel unavailable", message: "Show a forecast parameter in each selected panel to export." }
    : error !== "" ? { title: `${FORMAT_LABELS[activeFormat]} export failed`, message: error }
    : currentCopy?.state === "failed" ? { title: `${copyFormat} copy unavailable`, message: currentCopy.message } : null;
  const status = busy && progress !== null ? `${STAGES[progress.phase]} · ${forecastLabel(progress.hour)} · ${String(progress.done)} / ${String(progress.total)}`
    : busy ? "Preparing export…" : currentCopy?.state === "pending" ? `Copying ${copyFormat}…` : currentCopy?.state === "copied" ? `${copyFormat} copied`
    : result !== null ? `${result.files.length > 1 ? `${String(result.files.length)} PNGs` : FORMAT_LABELS[result.format]} ready · ${(resultSize / 1024 ** 2).toFixed(2)} MiB`
    : cancelled ? "Export cancelled"
    : mode === "animation" && count < 2 ? "Select at least two hours to animate."
    : mode === "image" && count < 1 ? "Select at least one forecast hour." : summary;
  return <Popover id="forecast-gif-export" open anchor={anchor} onClose={dismiss} role="dialog" label="Export Forecast"
    initialFocus="container" movable keepPosition backdrop className={cx(styles.dialog, styles.forecast)}>
    <header className={styles.header} data-popover-drag>
      <IconAction icon={DotsSixIcon} size="sm" label="Move export screen" data-popover-move />
      <h2>Export Forecast</h2>
      <div className={styles.modes} role="group" aria-label="Export type">
        <button type="button" aria-pressed={mode === "image"} disabled={busy} onClick={() => { switchMode("image"); }}>
          <ImageIcon className="icon" aria-hidden="true" />Image
        </button>
        <button type="button" aria-pressed={mode === "animation"} disabled={busy} onClick={() => { switchMode("animation"); }}>
          <FilmStripIcon className="icon" aria-hidden="true" />Animation
        </button>
      </div>
      <IconAction icon={XIcon} size="sm" label="Close export screen" onClick={close} />
    </header>
    <div className={styles.content}>
      <div className={styles.body}>
        <section className={styles.proof} aria-label="Forecast export preview">
          <div className={styles.identity} role="group" aria-label="Export parameter">
            <div><span>{context.model.label}</span> <time dateTime={context.run}>{compactUtc(context.run)} run</time></div>
            <strong>{parts.map((part) => part.product?.label ?? "Unavailable parameter").join(" · ")}</strong>
          </div>
          <div className={styles.preview}>
            {url !== null ? <img src={url} alt={`${context.model.label} ${product.label} exported forecast ${result?.format === "png" ? "image" : "animation"}`} /> : null}
            <canvas ref={preview} hidden={!outputVisible} aria-label="Export frame preview" />
            {url === null && !outputVisible ? <ForecastMapPreview context={context} panels={panels} selected={selectedHours} paused={busy || !available} drawing={includesDrawing} /> : null}
          </div>
          <div className={styles.caption}>
            <span>{scope === "layout" ? `All ${String(panelLayout)} panels` : `Panel ${String(panel + 1)}`}</span>
            <span>{caption}</span>
            {result && !busy ? <button type="button" disabled={!available} onClick={() => { start(result.format); }}>
              <ArrowClockwiseIcon className="icon-sm" aria-hidden="true" />Create again
            </button> : null}
          </div>
          {result !== null && result.files.length > 1 ? <ul className={styles.files} ref={fileList} aria-label="Exported images">
            {result.files.map((file, index) => <li key={file.filename}><a href={urls[index]} download={file.filename}>
              <DownloadSimpleIcon className="icon-sm" aria-hidden="true" />Save {file.label}
            </a></li>)}
          </ul> : null}
          {scope === "panel" && product.caveat ? <p className={styles.help}>{product.caveat}</p> : null}
          {includesDrawing ? <section className={styles.outlookDetails} aria-label="Outlook Details">
            <h3>Outlook Details</h3>
            <ForecastDrawingDetailsFields value={details} disabled={busy} onChange={(value) => { resetResult(); setDetails(value); }} />
          </section> : null}
        </section>
        <div className={styles.settings}>
          <ForecastHourSelection run={context.run} hours={hours} currentHour={context.hour} selected={selected} disabled={busy}
            onChange={value => { resetResult(); setSelected(value); }} />
          <div className={styles.choices}>
            {panelLayout > 1 ? <SourceSelect label="Export area" inlineLabel="Area" value={scope} disabled={busy} options={[{ value: "panel", label: `Panel ${String(panel + 1)} only` }, { value: "layout", label: `Whole layout · ${String(panelLayout)} panels` }]} onChange={(value) => { resetResult(); setSettings({ scope: value }); }} /> : null}
            <SourceSelect label="Export resolution" inlineLabel="Resolution" value={width} options={FORECAST_EXPORT_SIZES} disabled={busy} onChange={(value) => { resetResult(); setSettings({ width: value }); }} />
            {mode === "animation" ? <SourceSelect label="Time per forecast hour" inlineLabel="Frame time" value={delay} disabled={busy} options={FORECAST_EXPORT_DELAYS} onChange={(value) => { resetResult(); setSettings({ delay: value }); }} /> : null}
          </div>
        </div>
      </div>
      <footer className={styles.footer}>
        <div className={styles.summary}>
          {issue ? <div className={styles.error} role="alert" data-feedback="danger">
            <strong>{issue.title}</strong>
            <span>{issue.message}</span>
          </div> : <>
            <div className={styles.status} role="status" aria-live="polite" aria-busy={busy || currentCopy?.state === "pending"}
              data-feedback={busy || currentCopy?.state === "pending" ? "loading" : undefined}>
              <span>{status}</span>
              {busy && progress !== null ? <progress aria-label={STAGES[progress.phase]} value={progress.done} max={progress.total} /> : null}
            </div>
            {busy || cancelled || result !== null || count < (mode === "animation" ? 2 : 1) ? null : <p className={styles.help}>{mode === "image"
              ? "One PNG per selected hour" : `WebP preserves the full color scale.${windows ? " Copy GIF up to 16 MiB." : ""}`}</p>}
          </>}
        </div>
        <div className={styles.actions} role="group" aria-label="Export actions">
          {busy ? <Action onClick={() => { controller.current?.abort(); setCancelled(true); }}>Cancel export</Action> : <>
            {canCopy ? <Action disabled={currentCopy?.state === "pending"} onClick={() => { void copyImage(); }}><CopyIcon className="icon-sm" aria-hidden="true" />Copy {copyFormat}</Action> : null}
            {mode === "image" && result === null ? <Action tone="accent" disabled={count < 1 || !available} onClick={() => { start("png"); }}><ImageIcon className="icon-sm" aria-hidden="true" />Create PNG</Action> : null}
            {mode === "animation" ? <>
              {result?.format === "gif" ? null : <Action disabled={count < 2 || !available} onClick={() => { start("gif"); }}>Create GIF</Action>}
              {result?.format === "webp" ? null : <Action tone={result ? "quiet" : "accent"} disabled={count < 2 || !available} onClick={() => { start("webp"); }}>Create WebP</Action>}
            </> : null}
            {url !== null && result !== null && result.files.length === 1 ? <a className={styles.save} href={url} download={result.files[0]?.filename}><DownloadSimpleIcon className="icon-sm" aria-hidden="true" />Save {FORMAT_LABELS[result.format]}</a> : null}
            {result !== null && result.files.length > 1 ? <Action tone="accent" onClick={() => { fileList.current?.querySelectorAll<HTMLAnchorElement>("a").forEach(anchor => { anchor.click(); }); }}><DownloadSimpleIcon className="icon-sm" aria-hidden="true" />Save all</Action> : null}
          </>}
        </div>
      </footer>
    </div>
  </Popover>;
}
