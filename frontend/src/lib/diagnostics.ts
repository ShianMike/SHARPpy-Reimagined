import type { AnyBackendError } from "../types/contracts";
import type { CommandName, EventName } from "./backend/transport";

export interface DiagnosticInput {
  operation?: unknown;
  provider?: unknown;
  code?: unknown;
  reason?: unknown;
}

type DiagnosticCode = AnyBackendError["code"] | "APPLICATION_ERROR" | "WINDOW_FAILED" | "MAP_RENDER_FAILED" | "UPDATE_FAILED" | "UNKNOWN_ERROR";
export interface DiagnosticMetadata {
  operation: string;
  provider: string;
  code: DiagnosticCode;
  reason?: "historyUnavailable" | "scanMissing";
}

const OPERATION_FLAGS: Record<CommandName | EventName | "start_backend", true> = {
  retain_soundings: true, encode_webp_frame: true,
  get_storage_usage: true, clear_cache: true, cancel_request: true, get_backend_health: true,
  get_station_catalog: true, restart_backend: true, get_model_catalog: true, get_model_status: true,
  open_sounding: true, get_sounding_progress: true, inspect_wrf: true, get_sounding_analysis: true,
  get_sounding_snapshot: true, restore_sounding_snapshot: true, get_threshold_metrics: true,
  evaluate_threshold: true, export_threshold_csv: true, render_sounding: true, render_sounding_view: true,
  get_map_catalog: true, get_weather_field: true, get_cached_forecast_hours: true, get_spc_outlook: true,
  get_wpc_outlook: true, get_weather_alerts: true, get_weather_alert_detail: true, get_radar_frame: true, build_forecast_drawing: true,
  get_radar_site_frame: true, get_radar_sites: true, get_radar_tilts: true, get_satellite_frame: true,
  get_storm_reports: true, get_report_options: true, get_field_contours: true, get_surface_plots: true,
  get_latest_surface_plots: true, get_spotter_positions: true, get_place_labels: true,
  get_station_availability: true, start_backend: true, "bridge-status-changed": true,
};
const OPERATIONS = new Set<string>(Object.keys(OPERATION_FLAGS));
const PROVIDERS: Readonly<Record<string, string>> = {
  "python-bridge": "Python backend",
  rust: "Rust backend",
  uwyo: "University of Wyoming Upper Air Archive",
  iem: "Iowa Environmental Mesonet RAOB Archive",
  igra2: "NOAA Integrated Global Radiosonde Archive v2",
  cds: "Copernicus Climate Data Store",
  "oxidize-nwp": "oxidize-nwp",
  "Open-Meteo": "Open-Meteo",
  "NOAA NOMADS": "NOAA NOMADS",
  "ECCC MSC GeoMet": "ECCC MSC GeoMet",
  NOAA: "NOAA",
  MRMS: "NOAA/NWS MRMS",
  NEXRAD: "NOAA/NWS NEXRAD",
  GOES: "NOAA/NESDIS GOES",
  SPC: "NOAA/NWS Storm Prediction Center",
  WPC: "NOAA/NWS Weather Prediction Center",
  local: "Local file",
  Frontend: "Frontend",
  Updater: "Updater",
};
// Exact aliases only: never derive provider names from endpoints, messages or resources.
const PROVIDER_ALIASES: Readonly<Record<string, string>> = {
  Python: "python-bridge", python: "python-bridge",
  "University of Wyoming Upper Air Archive": "uwyo",
  "Iowa Environmental Mesonet RAOB Archive": "iem",
  "NOAA Integrated Global Radiosonde Archive v2": "igra2",
  igra: "igra2",
  "Copernicus Climate Data Store": "cds",
  "open-meteo": "Open-Meteo",
  nomads: "NOAA NOMADS", NOMADS: "NOAA NOMADS", "noaa-nomads": "NOAA NOMADS",
  "eccc-geomet": "ECCC MSC GeoMet",
  "NOAA/NWS MRMS via NCEP GeoServer": "MRMS",
  "NOAA/NWS NEXRAD via NCEP GeoServer": "NEXRAD",
  "NOAA/NWS NEXRAD Level III": "NEXRAD",
  "NOAA/NEXRAD Level II · NSF Unidata": "NEXRAD",
  "NOAA/NESDIS GOES · NOAA Open Data Dissemination": "GOES",
  "NOAA/NWS Storm Prediction Center": "SPC",
  "NOAA/NWS Weather Prediction Center": "WPC",
};
const REQUEST_RECOVERY = "Check your connection, then retry. If the provider is unavailable, try again later.";
const RESTART_RECOVERY = "Restart the backend from the connection status control, then retry.";
const GUIDANCE: Readonly<Record<DiagnosticCode, readonly [string, string]>> = {
  PYTHON_NOT_FOUND: ["Configuration", "Check the Python backend setup or repair the application installation."],
  BRIDGE_SPAWN_FAILED: ["Backend startup", RESTART_RECOVERY],
  BRIDGE_TIMEOUT: ["Timeout", "Retry the operation. If it keeps timing out, restart the backend."],
  BRIDGE_CRASHED: ["Backend connection", RESTART_RECOVERY],
  BRIDGE_UNAVAILABLE: ["Backend connection", RESTART_RECOVERY],
  BRIDGE_PROTOCOL: ["Backend protocol", "Restart the backend. If the problem continues, check that the app and backend versions match."],
  METHOD_NOT_FOUND: ["Compatibility", "Check that the app and backend versions match."],
  INVALID_ARGUMENT: ["Invalid input", "Review the selected inputs before trying again."],
  CATALOG_UNAVAILABLE: ["Data availability", REQUEST_RECOVERY],
  STATION_LIST_UNAVAILABLE: ["Data availability", REQUEST_RECOVERY],
  BACKEND_UNAVAILABLE: ["Backend configuration", "Check the scientific backend configuration, then restart the backend and retry."],
  BACKEND_CONFIG_INVALID: ["Backend configuration", "Correct the backend configuration before trying again."],
  INTERNAL: ["Internal error", "Retry the operation. If it keeps failing, restart the app and share this summary."],
  SOUNDING_UNAVAILABLE: ["Data availability", "Try another time, station, or provider."],
  SOUNDING_FETCH_FAILED: ["Provider request", REQUEST_RECOVERY],
  SOUNDING_INVALID: ["Invalid data", "Try another sounding source or time."],
  SOUNDING_NOT_FOUND: ["Session data", "Reopen the sounding before trying again."],
  RENDER_FAILED: ["Rendering", "Retry rendering. If it keeps failing, reopen the sounding."],
  FIELD_UNAVAILABLE: ["Data availability", "Try another model, run, forecast hour, or product."],
  FIELD_FETCH_FAILED: ["Provider request", REQUEST_RECOVERY],
  OVERLAY_FETCH_FAILED: ["Provider request", REQUEST_RECOVERY],
  CONTRACT_VIOLATION: ["Compatibility", "Check that the app and backend versions match. Restart the app after updating."],
  TRANSPORT_FAILED: ["Backend connection", RESTART_RECOVERY],
  APPLICATION_ERROR: ["Application", "Retry the operation. If it keeps failing, restart the app and share this summary."],
  WINDOW_FAILED: ["Window control", "Try changing fullscreen again. If it keeps failing, restart the app."],
  MAP_RENDER_FAILED: ["Map rendering", "Try the map again or choose a lower graphics profile in Settings."],
  UPDATE_FAILED: ["Application update", "Check your connection and try the update again. If it keeps failing, check for a newer release."],
  UNKNOWN_ERROR: ["Unknown", "Retry the operation. If it keeps failing, restart the app and share this summary."],
};
const FALLBACKS: Readonly<Record<string, DiagnosticMetadata>> = {
  Application: { operation: "Application", provider: "Frontend", code: "APPLICATION_ERROR" },
  Window: { operation: "Window control", provider: "Frontend", code: "WINDOW_FAILED" },
  "Map renderer": { operation: "Map rendering", provider: "Frontend", code: "MAP_RENDER_FAILED" },
  updater: { operation: "Application update", provider: "Updater", code: "UPDATE_FAILED" },
  "github-star": { operation: "GitHub star", provider: "Frontend", code: "APPLICATION_ERROR" },
};
const UNKNOWN: DiagnosticMetadata = { operation: "Unknown operation", provider: "Not recorded", code: "UNKNOWN_ERROR" };
const FRONTEND_OPERATIONS = new Set(Object.values(FALLBACKS).map(({ operation }) => operation));

/** Context strings cross a trust boundary too; identifier-shaped secrets are still secrets. */
export function diagnosticMetadata(source: string, input: DiagnosticInput = {}): DiagnosticMetadata {
  const fallback = (Object.hasOwn(FALLBACKS, source) ? FALLBACKS[source] : /^Map panel [1-9]\d*$/u.test(source) ? FALLBACKS["Map renderer"] : undefined) ?? UNKNOWN;
  const operation = typeof input.operation === "string" && (OPERATIONS.has(input.operation) || FRONTEND_OPERATIONS.has(input.operation))
    ? input.operation : OPERATIONS.has(source) ? source : fallback.operation;
  const provider = typeof input.provider === "string" ? Object.hasOwn(PROVIDERS, input.provider) ? input.provider
    : Object.hasOwn(PROVIDER_ALIASES, input.provider) ? PROVIDER_ALIASES[input.provider] : undefined : undefined;
  const code = typeof input.code === "string" && Object.hasOwn(GUIDANCE, input.code) ? input.code as DiagnosticCode : fallback.code;
  const reason = code !== "OVERLAY_FETCH_FAILED" ? undefined
    : operation === "get_weather_alerts" && input.reason === "historyUnavailable" ? input.reason
    : (operation === "get_radar_site_frame" || operation === "get_radar_frame") && input.reason === "scanMissing" ? input.reason : undefined;
  return {
    operation,
    provider: provider ?? fallback.provider,
    code,
    ...(reason === undefined ? {} : { reason }),
  };
}

/** Copy only allowlisted metadata and fixed guidance, never raw messages or resource context. */
export function formatDiagnosticSummary(time: string, input?: DiagnosticInput): string {
  const { operation, provider, code, reason } = diagnosticMetadata("", input);
  const [category, recovery] = reason === "historyUnavailable"
    ? ["Data availability", "Return to Live for current NWS warnings and watches. Past alerts require a snapshot cached during this session."]
    : reason === "scanMissing"
      ? ["Data availability", "Choose another radar scan, elevation, or site, or return to Live. Retry later for a newly published scan."]
      : GUIDANCE[code];
  const providerName = (Object.hasOwn(PROVIDERS, provider) ? PROVIDERS[provider] : undefined) ?? provider;
  const date = new Date(time);
  return [
    "SHARPpy Reimagined diagnostic summary",
    `Failed operation: ${operation}`,
    `Provider: ${providerName === provider ? provider : `${providerName} (${provider})`}`,
    `Time (UTC): ${Number.isNaN(date.getTime()) ? "Not recorded" : date.toISOString()}`,
    `Error category: ${category}`,
    `Error code: ${code}`,
    ...(reason === undefined ? [] : [`Availability: ${reason === "historyUnavailable" ? "No cached alert snapshot" : "No matching radar scan"}`]),
    `Suggested recovery: ${recovery}`,
  ].join("\n");
}
