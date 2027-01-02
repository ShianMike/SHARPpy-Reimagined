"""Sounding operations: open, parameters, image, and the forecast-model list.

Every value comes from sharpmod: observed soundings from
``providers.observations``, model soundings from ``tools.model_extract``,
parameters from ``analysis.profile_metrics`` and ``sharptab.hazard``, and the
image from ``rendering.cli.render`` in the Qt render worker. These modules only
validate requests, move data between those functions, and shape the results.
They import sharpmod inside each handler, so importing them stays cheap and
never loads Qt.
"""

from __future__ import annotations

import logging
from datetime import datetime, timedelta
from typing import Any

from sharpmod.bridge import params as p
from sharpmod.bridge.sounding_analysis import analysis
from sharpmod.bridge.sounding_open import (
    open_era5, open_file, open_model, open_observed,
)
from sharpmod.bridge.sounding_view import render_view
from sharpmod.bridge.sounding_progress import get_progress
from sharpmod.bridge.sounding_wrf import inspect_wrf, open_wrf

#: Base64 makes the PNG a third larger; this keeps the whole reply frame, its
#: other fields included, under the protocol's 8 MiB cap.
MAX_IMAGE_BYTES = 6 * 1024 * 1024 - 4096
RENDER_PARCELS = ("SFC", "ML", "FCST", "MU", "EFF")
IMAGE_MODES = ("hd", "uhd")
COLOR_STYLES = ("standard", "inverted", "protanopia")
RECENT_RUN_COUNT = 16
MAP_ONLY_MODELS = ("aigfs", "refs", "hrdps")


def _png_size(data: bytes) -> tuple[int, int]:
    from sharpmod_rs import sounding_png_size

    return sounding_png_size(data)


def render(params: dict[str, Any]) -> dict[str, Any]:
    """The SPC-style sounding image, drawn by ``sharpmod.rendering.cli.render``."""
    from sharpmod_rs import render_sounding_png

    return render_sounding_png(params, MAX_IMAGE_BYTES)


def _recent_runs(cycles: tuple[int, ...], now: datetime, count: int) -> list[datetime]:
    hours = sorted({int(h) % 24 for h in cycles}) or [0]
    moment = now.replace(minute=0, second=0, microsecond=0)
    runs: list[datetime] = []
    while len(runs) < count:
        if moment.hour in hours:
            runs.append(moment)
        moment -= timedelta(hours=1)
    return runs


def model_status(params: dict[str, Any]) -> dict[str, Any]:
    """Check provider inventories without decoding map or sounding data."""
    p.keys(params, ("model", "run_time", "forecast_hour"))
    from sharpmod.tools import model_extract as mx
    from sharpmod.providers.hrrr_products import ENSEMBLE_MODELS, ICON_MODEL, NSSL_MPAS_MODELS

    key = p.text(params, "model", 1, 40)
    if key in ENSEMBLE_MODELS:
        from sharpmod_rs import ensemble_model_status
        try:
            return ensemble_model_status(key, p.time(params, "run_time"),
                                         p.integer(params, "forecast_hour", 0, 384), p.now())
        except ValueError as exc:
            raise p.invalid(str(exc)) from None
    if key in NSSL_MPAS_MODELS:
        from sharpmod_rs import nssl_mpas_model_status

        return nssl_mpas_model_status(key, p.time(params, "run_time"),
                                      p.integer(params, "forecast_hour", 0, 1000), p.now())
    config = next((cfg for cfg in mx.available_models() if cfg.key == key), None)
    if key in MAP_ONLY_MODELS:
        config = mx.get_config(key)
    if config is None:
        raise p.invalid("model is not in the forecast catalogue")
    run = p.time(params, "run_time")
    hour = p.integer(params, "forecast_hour", 0, 1000)
    if run.minute or run.second or run.microsecond or run.hour not in config.cycles:
        raise p.invalid("run_time must be a model cycle")
    if hour not in mx.forecast_hours(config, cycle_hour=run.hour):
        raise p.invalid("forecast_hour is not published by this cycle")
    provider = mx.provider_capability(config, cycle_hour=run.hour).provider
    if key in (*MAP_ONLY_MODELS, ICON_MODEL):
        from sharpmod.providers import hrrr_field as hf
        provider = ("Deutscher Wetterdienst (DWD)" if key == ICON_MODEL else
                    "ECCC MSC Datamart" if key == "hrdps" else "NOAA/NCEP NOMADS")
        try:
            if key == "hrdps":
                from sharpmod.providers.hrrr_products import available_products
                from sharpmod_rs import available_hrdps_map_products

                rows = available_hrdps_map_products(available_products(key), run, hour, 2.0)
            elif key == ICON_MODEL:
                from sharpmod_rs import probe_icon_map

                probe_icon_map(run, hour, 2.0)
                rows = True
            else:
                rows = hf.fetch_inventory(hf.grib_url(run, hour, "sfc", key), timeout=2.0)
            state = "available" if rows else "unavailable"
            message = "Forecast map field found." if key == ICON_MODEL else (
                "Map inventory found. Maps only." if rows else "No map inventory found for this run and hour.")
        except hf.HrrrFieldUnavailable:
            state, message = "unavailable", "Map fields are not published for this run and hour."
        except hf.HrrrFieldError:
            state, message = "unknown", "Map availability could not be confirmed."
    elif key in mx.OPENMETEO_POINT_KEYS:
        state = "configured"
        message = "Provider configured. Live data is confirmed when you fetch a sounding."
    else:
        try:
            result = mx.probe(key, run_time=run, fxx=hour, open_subset=False,
                              request_timeout=2.0, deadline_seconds=8.0)
        except Exception:
            logging.getLogger(__name__).exception("models.status failed for %s", key)
            result = {"error": "probe failed"}
        if result.get("archive_bytes"):
            state, message = "available", result["note"]
        elif result.get("available"):
            state = "partial" if result.get("surface_contract_complete") is False else "available"
            message = ("Inventory found; required surface fields are incomplete." if state == "partial"
                       else "Provider inventory found for this cycle and forecast hour.")
        elif result.get("error"):
            state, message = mx.nwp_probe_failure(config.nwp_model, run)
            logging.getLogger(__name__).warning("models.status %s: %s", key, result["error"])
        else:
            state = "unavailable"
            message = "No provider inventory found for this cycle and forecast hour."
    return {"model": key, "provider": provider, "run_time": p.iso(run),
            "forecast_hour": hour, "state": state, "message": message,
            "checked_at": p.iso(p.now())}


def models_catalog(params: dict[str, Any]) -> dict[str, Any]:
    """Forecast models and their sounding capability, with recent runs."""
    p.keys(params, ())
    from sharpmod.tools import model_extract as mx
    from sharpmod.backends.selector import _rust_is_installed

    now = p.now()
    from sharpmod.analysis.ensemble_members import member_labels

    models: list[dict[str, Any]] = []
    for config in (*mx.available_models(), *(mx.get_config(key) for key in MAP_ONLY_MODELS)):
        latest, cutoff = mx.nwp_run_window(config.nwp_model, now, len(config.cycles))
        runs = _recent_runs(config.cycles, latest, RECENT_RUN_COUNT)
        suggested = next((run for run in runs if run <= cutoff), runs[-1])
        west, east, south, north = (float(v) for v in config.domain_bounds)
        models.append(
            {
                "key": config.key,
                "label": config.label,
                "soundings_available": not bool(config.unavailable_reason),
                "domain": config.domain,
                "bounds": {"west": west, "east": east, "south": south, "north": north},
                "outline": [
                    [float(lon), float(lat)] for lon, lat in config.domain_outline
                ],
                "cycles": sorted({int(h) for h in config.cycles}),
                "forecast_hours": [int(h) for h in config.fxx_values]
                or [int(config.default_fxx)],
                "max_forecast_hours": [
                    max(mx.forecast_hours(config, cycle_hour=hour))
                    if hour in config.cycles else 0 for hour in range(24)
                ],
                "default_forecast_hour": int(config.default_fxx),
                "grid_spacing_km": float(config.grid_spacing_km) or None,
                "notes": "Maps only. Point soundings are unavailable." if config.key == "aigfs" else str(config.notes or ""),
                "members": list(member_labels(config.key) or ()),
                "recent_runs": [p.iso(run) for run in runs],
                "suggested_run": p.iso(suggested),
            }
        )
    hrrr = next((model for model in models if model["key"] == "hrrr"), None)
    if hrrr is not None and _rust_is_installed():
        from sharpmod_rs import ensemble_forecast_models, nssl_mpas_forecast_models

        models.extend(nssl_mpas_forecast_models(now, hrrr["bounds"], hrrr["outline"], RECENT_RUN_COUNT))
        models.extend(ensemble_forecast_models(now, RECENT_RUN_COUNT))
    return {"models": models, "generated_at": p.iso(now)}


HANDLERS = {
    "soundings.progress": get_progress,
    "models.catalog": models_catalog,
    "models.status": model_status,
    "soundings.open_observed": open_observed,
    "soundings.open_model": open_model,
    "soundings.open_era5": open_era5,
    "soundings.open_file": open_file,
    "soundings.inspect_wrf": inspect_wrf,
    "soundings.open_wrf": open_wrf,
    "soundings.analysis": analysis,
    "soundings.render": render,
    "soundings.view": render_view,
}
