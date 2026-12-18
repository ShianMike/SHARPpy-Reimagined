import { CopyIcon, DownloadSimpleIcon, FilmStripIcon, DotsSixIcon, ImageIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Popover } from "../../components/Popover";
import { Notice } from "../../components/Notice";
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
  const parts = scope === "layout" ? panelStates.map(({ panel: index, chosen, visible }) => {
    const resolved = productOf(exportCatalog, chosen, index) ?? undefined;
    return { panel: index, visible, product: resolved, ...(resolved === undefined ? {} : { productKey: variantKeyOf(resolved, chosen) }) };
  }) : [{ panel, visible: panelStates[0]?.visible ?? false, product, productKey: variantKeyOf(product, panelChosenProduct) }];
  const available = parts.every((part) => part.product !== undefined && part.visible);
  const hours = context.hours.filter((hour) => parts.every((part) =>
    part.product !== undefined && hour >= part.product.minimumForecastHour && (part.product.forecastHours?.includes(hour) ?? true),
  ));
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
  const resetResult = (): void => { setResult(null); setProgress(null); setError(""); setCopy(null); };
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
    setBusy(true); setError(""); setResult(null); setProgress(null); setCopy(null); setActiveFormat(format);
    const options: ForecastExportOptions = { context, product, productKey: variantKeyOf(product, panelChosenProduct), panel, model: context.model.label, run: context.run,
      hours: selectedHours, width, height, delay, units, format,
      panels: parts.flatMap((part) => part.product === undefined ? [] : [{ panel: part.panel, product: part.product, ...(part.productKey === undefined ? {} : { productKey: part.productKey }) }]) };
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
        if (!job.signal.aborted) setResult({ files: [{ blob, filename: forecastExportFilename(options), label: format.toUpperCase() }], format });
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
  const copyGif = async (): Promise<void> => {
    if (result?.format !== "gif" || resultBlob === undefined || currentCopy?.state === "pending") return;
    const blob = resultBlob;
    setCopy({ blob, state: "pending" });
    try {
      await copyForecastGif(blob);
      setCopy((current) => current?.blob === blob ? { blob, state: "copied" } : current);
    } catch (failure) { setCopy((current) => current?.blob === blob ? { blob, state: "failed", message: failure instanceof Error && failure.message.startsWith("GIFs over")
      ? failure.message : "This device or browser could not copy the GIF. Save the GIF instead." } : current); }
  };
  const copyPng = async (): Promise<void> => {
    if (result?.format !== "png" || resultBlob === undefined || currentCopy?.state === "pending") return;
    const blob = resultBlob;
    setCopy({ blob, state: "pending" });
    try {
      await copyPngToClipboard(blob);
      setCopy((current) => current?.blob === blob ? { blob, state: "copied" } : current);
    } catch {
      setCopy((current) => current?.blob === blob ? { blob, state: "failed", message: "This device or browser could not copy the PNG. Save the PNG instead." } : current);
    }
  };
  const copyFormat = result?.format === "png" ? "PNG" : "GIF";
  const resultSize = result?.files.reduce((total, file) => total + file.blob.size, 0) ?? 0;
  const animated = busy ? activeFormat !== "png" : mode === "animation";
  const status = busy && progress !== null ? `${STAGES[progress.phase]} · ${String(progress.done)} / ${String(progress.total)} · ${forecastLabel(progress.hour)}`
    : busy ? "Preparing export…" : currentCopy?.state === "pending" ? `Copying ${copyFormat}…` : currentCopy?.state === "copied" ? `${copyFormat} copied`
    : result !== null ? `${result.files.length > 1 ? `${String(result.files.length)} ${result.format.toUpperCase()}s` : result.format.toUpperCase()} ready · ${(resultSize / 1024 ** 2).toFixed(2)} MiB`
    : progress !== null && error === "" ? "Export cancelled. You can try again."
    : mode === "animation" && selectedHours.length < 2 ? "Select at least two hours to animate."
    : mode === "image" && selectedHours.length < 1 ? "Select at least one forecast hour." : "Ready to export";
  return <Popover id="forecast-gif-export" open anchor={anchor} onClose={dismiss} role="dialog" label="Export forecast" initialFocus="container" movable backdrop className={styles.dialog}>
    <header className={styles.header} data-popover-drag>
      <IconAction icon={DotsSixIcon} size="sm" label="Move export screen" data-popover-move />
      <div><h2>Export forecast</h2><p>{context.model.label} · Run {compactUtc(context.run)} UTC</p></div>
      <IconAction icon={XIcon} size="sm" label="Close export screen" onClick={close} />
    </header>
    <div className={styles.body}>
      <div className={styles.settings}>
        <div className={styles.modes} role="group" aria-label="Export type">
          <Action aria-pressed={mode === "image"} disabled={busy} onClick={() => { switchMode("image"); }}>Image</Action>
          <Action aria-pressed={mode === "animation"} disabled={busy} onClick={() => { switchMode("animation"); }}>Animation</Action>
        </div>
        <section className={styles.identity} aria-label="Export parameter"><span>{scope === "layout" ? "Complete map layout" : `Selected parameter · Panel ${String(panel + 1)}`}</span><strong>{parts.map((part) => part.product?.label ?? "Unavailable parameter").join(" · ")}</strong><p>{scope === "layout" ? "Each panel keeps its parameter, color scale and valid time." : product.caveat || "Exports the current map extent with its color scale and valid times."}</p></section>
        {includesDrawing ? <section className={styles.outlookDetails} aria-label="Outlook details">
          <h3>Outlook details</h3>
          <ForecastDrawingDetailsFields value={details} disabled={busy} onChange={(value) => { resetResult(); setDetails(value); }} />
        </section> : null}
        {panelLayout > 1 ? <SourceSelect label="Export area" value={scope} disabled={busy} options={[{ value: "panel", label: `Panel ${String(panel + 1)} only` }, { value: "layout", label: `Whole layout · ${String(panelLayout)} panels` }]} onChange={(value) => { resetResult(); setSettings({ scope: value }); }} /> : null}
        {available ? null : <Notice tone="danger" title="A map panel is unavailable" message="Show a forecast parameter in every selected panel before exporting." />}
        <ForecastHourSelection hours={hours} currentHour={context.hour} selected={selected} disabled={busy}
          onChange={value => { resetResult(); setSelected(value); }} />
        <div className={styles.choices}>
          <SourceSelect label="Export resolution" value={width} options={FORECAST_EXPORT_SIZES} disabled={busy} onChange={(value) => { resetResult(); setSettings({ width: value }); }} />
          {mode === "animation" ? <SourceSelect label="Time per forecast hour" value={delay} disabled={busy} options={FORECAST_EXPORT_DELAYS} onChange={(value) => { resetResult(); setSettings({ delay: value }); }} /> : null}
        </div>
      </div>
      <section className={styles.previewSection} aria-label="Forecast export preview">
        <div className={styles.preview} data-empty={progress === null && result === null}>
          {url !== null ? <img src={url} alt={`${context.model.label} ${product.label} exported forecast ${result?.format === "png" ? "image" : "animation"}`} /> : null}
          <canvas ref={preview} hidden={url !== null || progress === null || progress.phase === "loading"} aria-label="Export frame preview" />
          {url === null && (progress === null || progress.phase === "loading") ? <div className={styles.placeholder}><FilmStripIcon aria-hidden="true" /><strong>{busy ? selectedHours.length > 1 ? "Loading every selected hour" : "Loading forecast hour" : "Your forecast export"}</strong><p>{busy ? "Capture begins after the complete selection is ready." : mode === "image" ? "Select forecast hours to save as PNGs." : "Choose hours to animate."}</p></div> : null}
        </div>
        <div className={styles.previewCaption}><span>{width} × {height}</span><span>{mode === "image" ? `${String(selectedHours.length)} image${selectedHours.length === 1 ? "" : "s"}` : `${String(selectedHours.length)} hours · ${(selectedHours.length * delay / 1000).toFixed(2)} s`}</span></div>
        {result !== null && result.files.length > 1 ? <ul className={styles.files} ref={fileList} aria-label="Exported images">{result.files.map((file, index) => <li key={file.filename}><a href={urls[index] ?? "#"} download={file.filename}><DownloadSimpleIcon className="icon-sm" aria-hidden="true" />Save {file.label}</a></li>)}</ul> : null}
        <ol className={styles.stages} aria-label="Export stages">{(animated ? ["loading", "capturing", "encoding"] as const : ["loading", "capturing"] as const).map((stage, index) => <li key={stage} data-active={busy && progress?.phase === stage}><span>{index + 1}</span>{stage === "loading" ? "Load hours" : stage === "capturing" ? "Capture maps" : `Encode ${activeFormat.toUpperCase()}`}</li>)}</ol>
        <p className={styles.help}>{mode === "image" ? "Every selected hour saves as its own PNG." : `WebP loops the selected hours with lossless, full-color frames. GIF also loops.${windows ? " Copy GIF supports up to 16 MiB." : ""}`}</p>
        {error === "" ? null : <Notice tone="danger" role="alert" title="Forecast export failed" message={error} />}
        {currentCopy?.state === "failed" ? <Notice tone="danger" role="alert" title={`${copyFormat} copy unavailable`} message={currentCopy.message ?? `Save the ${copyFormat} instead.`} /> : null}
      </section>
    </div>
    <footer className={styles.footer}>
      <div className={styles.status} role="status" aria-live="polite" aria-busy={busy || currentCopy?.state === "pending"}><span>{status}</span>{busy && progress !== null ? <progress aria-label={STAGES[progress.phase]} value={progress.done} max={progress.total} /> : null}</div>
      {busy ? <Action onClick={() => { controller.current?.abort(); }}>Cancel export</Action> : <>
        <Action onClick={close}>Close</Action>
        {url !== null && result !== null && result.files.length === 1 ? <a className={styles.save} href={url} download={result.files[0]?.filename}><DownloadSimpleIcon className="icon-sm" aria-hidden="true" />Save {result.format.toUpperCase()}</a> : null}
        {result !== null && result.files.length > 1 ? <Action onClick={() => { fileList.current?.querySelectorAll<HTMLAnchorElement>("a").forEach(anchor => { anchor.click(); }); }}><DownloadSimpleIcon className="icon-sm" aria-hidden="true" />Save all</Action> : null}
        {result?.format === "gif" && canCopyGif ? <Action disabled={currentCopy?.state === "pending"} onClick={() => { void copyGif(); }}><CopyIcon className="icon-sm" aria-hidden="true" />Copy GIF</Action> : null}
        {result?.format === "png" && result.files.length === 1 && canCopyPng ? <Action disabled={currentCopy?.state === "pending"} onClick={() => { void copyPng(); }}><CopyIcon className="icon-sm" aria-hidden="true" />Copy PNG</Action> : null}
        {mode === "image" ? <Action disabled={selectedHours.length < 1 || !available} onClick={() => { start("png"); }}><ImageIcon className="icon-sm" aria-hidden="true" />Create PNG</Action> : null}
        {mode === "animation" ? <>
          <Action disabled={selectedHours.length < 2 || !available} onClick={() => { start("gif"); }}><FilmStripIcon className="icon-sm" aria-hidden="true" />Create GIF</Action>
          <Action tone="accent" disabled={selectedHours.length < 2 || !available} onClick={() => { start("webp"); }}><FilmStripIcon className="icon-sm" aria-hidden="true" />Create WebP</Action>
        </> : null}
      </>}
    </footer>
  </Popover>;
}
