// Validate replies, normalize failures and log once for all transports (F2, C6).
import type { BackendHealth, BridgeStatus, StationCatalog } from "../../types/contracts";
import { ContractError } from "../contracts/guards";
import { parseBackendHealth, parseBridgeStatus } from "../contracts/health";
import { parseModelStatus } from "../contracts/modelStatus";
import { parseModelCatalog, parsePng, parseSoundingAnalysis, parseSoundingProgress, parseSoundingSummary, parseWrfFile } from "../contracts/soundings";
import { parseContourLines } from "../contracts/contours";
import { parseForecastDrawing } from "../contracts/forecastDrawing";
import { parseFieldFrame, parseRadarFrame, parseRadarSiteFrame, parseSatelliteFrame } from "../contracts/frames";
import { parseAvailabilityReport, parseMapCatalog, parsePlaceLabels, parseRadarSiteCatalog, parseRadarTilts, parseSpcOutlook, parseWpcOutlook } from "../contracts/map";
import { parseReportOptions, parseStormReports } from "../contracts/reports";
import { parseLatestSurfacePlots, parseSurfacePlots } from "../contracts/surface";
import { parseSpotterPositions } from "../contracts/spotters";
import { parseWeatherAlertDetail, parseWeatherAlerts } from "../contracts/weatherAlerts";
import type { WeatherAlertDetail, WeatherAlerts } from "../../types/weatherAlerts";
import { parseStationCatalog } from "../contracts/stations";
import { parseThresholdEvaluation, thresholdArgs } from "../contracts/thresholds";
import { parseThresholdCsv, parseThresholdMetrics } from "../contracts/thresholdCatalog";
import type {
  AvailabilityReport, ContourLines, FieldFrame, MapCatalog, OutlookDay, OutlookProductKey, PlaceLabels,
  RadarFrame, RadarSiteCatalog, RadarSiteFrame, RadarTilts, ReportOptions, SatelliteChannel, SatelliteFrame,
  SpcOutlook, StormReports, WpcOutlook, WpcProduct,
} from "../../types/map";
import type { ForecastDrawingResult, ForecastPolygon, ForecastProduct } from "../../types/forecastDrawing";
import type { SurfacePlots } from "../../types/surface";
import type { ThresholdCsv, ThresholdEvaluation, ThresholdEvaluationRequest, ThresholdMetrics } from "../../types/thresholds";
import type { ImageMode, ModelCatalog, ModelStatus, OpenSoundingRequest, RenderChoice, SoundingAnalysis, SoundingSummary, SoundingProgress, SoundingColorStyle, WrfFile } from "../../types/soundings";
import { MARKS, markOnce } from "../metrics";
import type { CacheClearResult, CacheTarget, StorageUsage } from "../../types/storage";
import { parseCachedHours, parseCacheClearResult, parseStorageUsage } from "../contracts/storage";
import { BackendFailure, contractViolation } from "./errors";
import { BRIDGE_STATUS_CHANGED } from "./events";
import { callWithSignal, type CommandName, type Transport } from "./transport";
import { recordCompletedRequest, recordLog } from "../../stores/logStore";
import { parseSoundingPlot } from "../contracts/soundingPlot";
import type { SoundingPlot } from "../../types/soundingPlot";
import { parseMaximumSoundingWind, parseSoundingView } from "../contracts/soundingView";
import { parseWebpFrame, type WebpFrame } from "../contracts/webp";
import type { SoundingView, ViewRequest } from "../../types/soundingView";
import { failureFromRejection, warnFailure } from "./requestFailures";
import { parseSoundingRetention, parseSoundingSnapshot, type SoundingSnapshot } from "../contracts/soundingRecovery";
export { failureFromRejection } from "./requestFailures";
export class BackendClient {
  private lastBridgeStatus = "";
  private readonly statusChecks = new Set<Promise<void>>();
  constructor(private readonly transport: Transport) {}
  async getBackendHealth(): Promise<BackendHealth> {
    const health = await this.request("get_backend_health", parseBackendHealth);
    this.recordBridgeStatus(health.bridge);
    return health;
  }
  private recordBridgeStatus(status: BridgeStatus): void {
    const key = JSON.stringify(status);
    if (key === this.lastBridgeStatus) return;
    this.lastBridgeStatus = key;
    const error = status.status === "unavailable" ? status.error : status.status === "restarting" ? status.lastError : null;
    recordLog(status.status === "unavailable" ? "error" : status.status === "restarting" ? "warning" : "info", "Backend", `Backend ${status.status}`, error === null ? "" : `${error.code} · ${error.message}`, error === null ? undefined : { operation: error.context?.operation ?? "start_backend", provider: error.context?.provider, code: error.code });
  }
  async getStationCatalog(): Promise<StationCatalog> {
    markOnce(MARKS.catalogRequested);
    const catalog = await this.request("get_station_catalog", parseStationCatalog);
    markOnce(MARKS.catalogReceived);
    return catalog;
  }
  restartBackend(): Promise<BridgeStatus> {
    return this.request("restart_backend", (value) => parseBridgeStatus(value, ""));
  }

  getStorageUsage(): Promise<StorageUsage> { return this.request("get_storage_usage", parseStorageUsage); }
  getCachedForecastHours(model: string, products: string[], runTime: string, hours: readonly number[]): Promise<number[]> {
    return this.request("get_cached_forecast_hours", parseCachedHours, { model, products, runTime, hours });
  }
  clearCache(cache: CacheTarget): Promise<CacheClearResult> { return this.request("clear_cache", parseCacheClearResult, { cache }); }

  getModelCatalog(): Promise<ModelCatalog> { return this.request("get_model_catalog", parseModelCatalog); }
  async getModelStatus(model: string, runTime: string, forecastHour: number): Promise<ModelStatus> {
    // sharpmod/bridge/server.py has eight workers; reserve half for foreground requests.
    while (this.statusChecks.size >= 4) await Promise.race(this.statusChecks);
    const result = this.request("get_model_status",
      (value) => parseModelStatus(value, model, runTime, forecastHour), { model, runTime, forecastHour });
    const settled = result.then(() => undefined, () => undefined);
    this.statusChecks.add(settled);
    void settled.then(() => { this.statusChecks.delete(settled); });
    return result;
  }
  openSounding(request: OpenSoundingRequest, progressId?: string, signal?: AbortSignal): Promise<SoundingSummary> {
    return this.request("open_sounding", parseSoundingSummary, { request, ...(progressId === undefined ? {} : { progressId }) }, signal);
  }
  getSoundingProgress(progressId: string): Promise<SoundingProgress> {
    return this.request("get_sounding_progress", parseSoundingProgress, { progressId });
  }
  inspectWrf(filePath: string): Promise<WrfFile> { return this.request("inspect_wrf", parseWrfFile, { filePath }); }
  getSoundingSnapshot(soundingId: string): Promise<SoundingSnapshot> {
    return this.request("get_sounding_snapshot", parseSoundingSnapshot, { soundingId });
  }
  retainSoundings(soundingIds: readonly string[]): Promise<boolean> {
    return this.request("retain_soundings", parseSoundingRetention, { soundingIds });
  }
  restoreSoundingSnapshot(payload: string): Promise<SoundingSummary> {
    return this.request("restore_sounding_snapshot", parseSoundingSummary, { payload });
  }
  getSoundingAnalysis(soundingId: string, signal?: AbortSignal): Promise<SoundingAnalysis> {
    return this.request("get_sounding_analysis", parseSoundingAnalysis, { soundingId }, signal);
  }

  getThresholdMetrics(): Promise<ThresholdMetrics> { return this.request("get_threshold_metrics", parseThresholdMetrics); }

  evaluateThreshold(request: ThresholdEvaluationRequest): Promise<ThresholdEvaluation> {
    return this.request("evaluate_threshold", parseThresholdEvaluation, thresholdArgs(request));
  }

  /** The same verdicts `export_threshold_csv` writes, as download text. */
  exportThresholdCsv(request: ThresholdEvaluationRequest): Promise<ThresholdCsv> {
    return this.request("export_threshold_csv", parseThresholdCsv, thresholdArgs(request));
  }

  renderSounding(soundingId: string, ascent: RenderChoice, imageMode: ImageMode = "hd", colorStyle: SoundingColorStyle = "standard"): Promise<Blob> {
    return this.request("render_sounding", parsePng, { soundingId, ascent, imageMode, colorStyle });
  }
  renderSoundingView(soundingId: string, ascent: RenderChoice, imageMode: ImageMode, view: ViewRequest, colorStyle: SoundingColorStyle = "standard", signal?: AbortSignal): Promise<SoundingView> {
    return this.request("render_sounding_view", parseSoundingView, { soundingId, ascent, imageMode, view, colorStyle }, signal);
  }
  getSoundingPlot(soundingId: string, { edits, timeIndex = 0 }: ViewRequest, signal?: AbortSignal): Promise<SoundingPlot> {
    return this.request("render_sounding_view", parseSoundingPlot,
      { soundingId, ascent: "MU", imageMode: "hd", colorStyle: "standard", view: { edits, timeIndex, profileData: true } }, signal);
  }
  measureSoundingViewWind(soundingId: string, ascent: RenderChoice, view: ViewRequest, colorStyle: SoundingColorStyle, signal: AbortSignal): Promise<number> {
    return this.request("render_sounding_view", parseMaximumSoundingWind,
      { soundingId, ascent, imageMode: "hd", view: { ...view, measureWind: true }, colorStyle }, signal);
  }

  encodeWebpFrame(png: string, signal?: AbortSignal): Promise<WebpFrame> {
    return this.request("encode_webp_frame", parseWebpFrame, { png }, signal);
  }

  getMapCatalog(model = "hrrr", runTime?: string, forecastHour?: number): Promise<MapCatalog> {
    return this.request("get_map_catalog", parseMapCatalog, { model, ...(runTime === undefined ? {} : { runTime, forecastHour }) });
  }

  getWeatherField(product: string, runTime: string, forecastHour: number, model = "hrrr", signal?: AbortSignal): Promise<FieldFrame> {
    return this.request("get_weather_field", parseFieldFrame, { product, runTime, forecastHour, model }, signal);
  }

  getSpcOutlook(product: OutlookProductKey, validTime: string, signal?: AbortSignal, day?: OutlookDay): Promise<SpcOutlook> {
    return this.request("get_spc_outlook", parseSpcOutlook, { product, validTime, ...(day === undefined ? {} : { day }) }, signal);
  }

  getWpcOutlook(validTime: string, signal?: AbortSignal, day?: OutlookDay, product: WpcProduct = "ero"): Promise<WpcOutlook> {
    return this.request("get_wpc_outlook", parseWpcOutlook, { validTime, ...(day === undefined ? {} : { day }), ...(product === "ero" ? {} : { product }) }, signal);
  }

  buildForecastDrawing(product: ForecastProduct, polygons: readonly ForecastPolygon[], signal?: AbortSignal): Promise<ForecastDrawingResult> {
    return this.request("build_forecast_drawing", (value) => parseForecastDrawing(value, product), { product, polygons }, signal);
  }

  getWeatherAlerts(validTime: string): Promise<WeatherAlerts> {
    return this.request("get_weather_alerts", (data) => parseWeatherAlerts(data, "", validTime), { validTime });
  }

  getWeatherAlertDetail(alertId: string): Promise<WeatherAlertDetail> {
    return this.request("get_weather_alert_detail", (data) => parseWeatherAlertDetail(data, alertId), { alertId });
  }

  /** The newest radar mosaic frame; `product` null takes the backend's default. */
  getRadarFrame(product: string | null, validTime: string | null = null): Promise<RadarFrame> {
    return this.request("get_radar_frame", parseRadarFrame, { ...(product === null ? {} : { product }), ...(validTime === null ? {} : { validTime }) });
  }

  /**
   * One NEXRAD antenna's own frame. `where` pins an antenna by site id or
   * serves the nearest one to a point; omitted, the request is invalid here —
   * callers always name a site or a point. `product` null takes the default.
   */
  getRadarSiteFrame(
    where: { site: string } | { latitude: number; longitude: number },
    product: string | null = null,
    validTime: string | null = null,
    tilt = "0",
  ): Promise<RadarSiteFrame> {
    const args: Record<string, unknown> = { tilt };
    if (validTime !== null) args.validTime = validTime;
    if (product !== null) {
      args.product = product;
    }
    if ("site" in where) {
      args.site = where.site;
    } else {
      args.latitude = where.latitude;
      args.longitude = where.longitude;
    }
    return this.request("get_radar_site_frame", parseRadarSiteFrame, args);
  }

  getRadarTilts(site: string, product: string, validTime: string | null = null): Promise<RadarTilts> {
    return this.request("get_radar_tilts", (value) => parseRadarTilts(value, "", site, product), { site, product, ...(validTime === null ? {} : { validTime }) });
  }
  getRadarSites(): Promise<RadarSiteCatalog> {
    return this.request("get_radar_sites", parseRadarSiteCatalog);
  }

  /** The GOES frame nearest `validTime`; `channel` defaults to infrared. */
  getSatelliteFrame(validTime: string, channel: SatelliteChannel = "infrared"): Promise<SatelliteFrame> {
    return this.request("get_satellite_frame", parseSatelliteFrame, { validTime, channel });
  }

  /**
   * The storm reports within a symmetric window of `validTime`. `windowS` is
   * the total span in seconds (21600) and `hazardFilter` is the provider's
   * filter key ("all").
   */
  getStormReports(validTime: string, windowS?: number, hazardFilter?: string, signal?: AbortSignal): Promise<StormReports> {
    const args: Record<string, unknown> = { validTime };
    if (windowS !== undefined) {
      args.windowS = windowS;
    }
    if (hazardFilter !== undefined) {
      args.hazardFilter = hazardFilter;
    }
    return this.request("get_storm_reports", parseStormReports, args, signal);
  }

  getReportOptions(): Promise<ReportOptions> {
    return this.request("get_report_options", parseReportOptions);
  }

  getFieldContours(product: string, runTime: string, forecastHour: number, model = "hrrr", signal?: AbortSignal): Promise<ContourLines> {
    return this.request("get_field_contours", parseContourLines, { product, runTime, forecastHour, model }, signal);
  }

  getSurfacePlots(latitude: number, longitude: number, validTime: string): Promise<SurfacePlots> {
    return this.request("get_surface_plots", parseSurfacePlots, { latitude, longitude, validTime });
  }
  getLatestSurfacePlots(): Promise<SurfacePlots> {
    return this.request("get_latest_surface_plots", parseLatestSurfacePlots);
  }
  getSpotterPositions() {
    return this.request("get_spotter_positions", parseSpotterPositions);
  }
  getPlaceLabels(): Promise<PlaceLabels> {
    return this.request("get_place_labels", parsePlaceLabels);
  }

  getStationAvailability(observationTime: string): Promise<AvailabilityReport> {
    return this.request("get_station_availability", parseAvailabilityReport, { observationTime });
  }

  async onBridgeStatus(handler: (status: BridgeStatus) => void): Promise<() => void> {
    const operation = BRIDGE_STATUS_CHANGED;
    try {
      return await this.transport.listen(BRIDGE_STATUS_CHANGED, (payload) => {
        let status: BridgeStatus;
        try {
          status = parseBridgeStatus(payload, "");
        } catch (error) {
          if (error instanceof ContractError) {
            warnFailure(new BackendFailure(contractViolation(operation, error)), operation);
            return;
          }
          throw error;
        }
        this.recordBridgeStatus(status);
        handler(status);
      });
    } catch (reason) {
      throw failureFromRejection(reason, operation);
    }
  }

  private async request<T>(
    command: CommandName,
    parse: (value: unknown) => T,
    args?: Readonly<Record<string, unknown>>,
    signal?: AbortSignal,
  ): Promise<T> {
    const started = performance.now();
    let raw: unknown;
    try {
      raw = await callWithSignal(this.transport, command, args, signal);
    } catch (reason) {
      if (signal?.aborted === true) throw reason;
      const failure = failureFromRejection(reason, command);
      warnFailure(failure, command, failure.error.code === "TRANSPORT_FAILED" ? reason : undefined);
      throw failure;
    }
    try {
      const result = parse(raw);
      if (command !== "get_backend_health" && command !== "get_sounding_progress") {
        recordCompletedRequest(command, Math.round(performance.now() - started), args);
      }
      return result;
    } catch (error) {
      if (error instanceof ContractError) {
        const failure = new BackendFailure(contractViolation(command, error));
        warnFailure(failure, command);
        throw failure;
      }
      throw error;
    }
  }
}
