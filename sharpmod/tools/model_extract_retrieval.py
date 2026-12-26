"""Provider-specific dataset retrieval and GRIB-message assembly for point-model
extraction.

It selects source URLs and required companion fields before ``model_extract_run``
decodes the requested point; provider capability checks and run orchestration remain
separate."""

from __future__ import annotations

from pathlib import Path
from sharpmod.providers import eccc_geomet
from sharpmod.providers import openmeteo
from sharpmod.providers import rrfs_nomads
from sharpmod.providers.hrrr_zarr import ZarrBackendUnavailable
from sharpmod.providers.hrrr_zarr import fetch_hrrr_zarr_point
from sharpmod.models.model_fields import CFS_SURFACE_SEARCH
from sharpmod.models.model_fields import IFS_SURFACE_SEARCH
from sharpmod.models.model_fields import build_noaa_search
from sharpmod.models.model_fields import supports_noaa_surface_merge
from sharpmod.models.model_fields import variable_column
from sharpmod.models.model_sources import SourceRoutingUnavailable
from sharpmod.models.model_sources import download_nomads_subset
from sharpmod.models.model_sources import nomads_supported
from sharpmod.models.model_transport import DownloadCancelled
from sharpmod.models.model_transport import OptimizedTransportUnavailable
from sharpmod.models.model_transport import _valid_grib
from sharpmod.models.model_transport import download_indexed_subset_fallback
from sharpmod.models.model_transport import range_worker_count
from sharpmod.tools.era5_extract import RetrievalError
from sharpmod.tools.era5_extract import _quiet_remove
from types import SimpleNamespace
import os
import shutil
import tempfile
from sharpmod.tools import model_extract as _api


def _combine_grib_payloads(paths, output_path):
    """Atomically concatenate complete GRIB-message streams."""
    paths = tuple(Path(path).resolve(strict=True) for path in paths)
    output = Path(output_path)
    output.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(
        prefix=output.name + ".",
        suffix=".tmp",
        dir=output.parent,
    )
    try:
        with os.fdopen(fd, "wb") as destination:
            for path in paths:
                with path.open("rb") as source:
                    shutil.copyfileobj(source, destination, 1024 * 1024)
        if not _valid_grib(Path(temporary)):
            raise RetrievalError("combined model GRIB failed completeness checks")
        os.replace(temporary, output)
    except BaseException:
        _quiet_remove(temporary)
        raise
    return output.resolve()


def _surface_companion(
    locate,
    config,
    run_dt,
    fxx,
    member,
    download_dir,
    cancelled,
    on_bytes=None,
):
    """Download the separate CFS or IFS ground product, including terrain."""
    is_ifs = config.key == "ecmwf-ifs-9km"
    companion = locate(
        config, run_dt, int(fxx), member, surface=True, cancelled=cancelled,
    )
    search = IFS_SURFACE_SEARCH if is_ifs else CFS_SURFACE_SEARCH
    inventory = companion.inventory(search)
    contract = _api.surface_contract_status(inventory)
    needs_height = int(fxx) != 0 \
        and tuple(contract["missing"]) == ("surface_height",)
    if not contract["complete"] and not needs_height:
        raise RetrievalError(
            "%s surface companion does not expose the verified ground fields"
            % config.label
        )
    try:
        path, transferred = _api.download_indexed_subset(
            companion, search, inventory=inventory, save_dir=download_dir,
            cancelled=cancelled, workers=range_worker_count(default=4),
            on_bytes=on_bytes,
        )
    except OptimizedTransportUnavailable:
        path, transferred = download_indexed_subset_fallback(
            companion, search, inventory=inventory, save_dir=download_dir,
            cancelled=cancelled, on_bytes=on_bytes,
        )
    local_path = _api._local_grib_path(path)
    if local_path is None:
        raise RetrievalError("%s surface companion download is incomplete" % config.label)
    fields = tuple(dict.fromkeys(
        str(value) for value in inventory.get(variable_column(inventory), ())
    ))
    transferred = int(transferred or 0)
    source_url = str(companion.grib)
    if needs_height:
        height_path, height_bytes, height_url, height_fields = \
            _api._surface_height_companion(
                locate, config, run_dt, member, download_dir, cancelled,
                on_bytes=on_bytes,
            )
        local_path = _api._combine_grib_payloads(
            (local_path, height_path), local_path.with_name(
                f"{config.key}-{run_dt:%Y%m%d%H}-f{int(fxx):03d}-surface.grib2"
            ),
        )
        transferred += height_bytes
        source_url += ";" + height_url
        fields = tuple(dict.fromkeys((*fields, *height_fields)))
    return local_path, transferred, source_url, fields


def _f000_publishes_surface_height(
    locate,
    config,
    run_dt,
    member=None,
    *,
    cancelled=None,
    budget=None,
):
    """Return whether this run's F000 file carries the invariant terrain height."""
    search, _fields = _api._invariant_height_plan(config)
    try:
        _api._probe_cancel_if_requested(cancelled)
        companion = locate(
            config, run_dt, 0, member, surface=True,
            cancelled=cancelled, budget=budget,
        )
        available = len(companion.inventory(search)["search_this"]) > 0
        _api._probe_cancel_if_requested(cancelled)
        return available
    except DownloadCancelled:
        raise
    except Exception:
        return False


def _surface_height_companion(
    locate,
    config,
    run_dt,
    member,
    download_dir,
    cancelled,
    on_bytes=None,
):
    """Download the run's step-0 terrain height for a later forecast hour.

    Terrain height never changes through a run, and ECMWF open data
    (``z:sfc``) and GEFS (``HGT:surface``) publish it only in the F000 file.
    Every later forecast hour needs that one message to complete the verified
    ground row.
    """
    search, fields = _api._invariant_height_plan(config)
    companion = locate(
        config, run_dt, 0, member, surface=True, cancelled=cancelled,
    )
    inventory = companion.inventory(search)
    if len(inventory["search_this"]) == 0:
        raise RetrievalError(
            "%s F000 file does not publish the invariant surface height "
            "needed for a verified ground row" % config.label
        )
    try:
        path, transferred = _api.download_indexed_subset(
            companion,
            search,
            inventory=inventory,
            save_dir=download_dir,
            cancelled=cancelled,
            workers=range_worker_count(default=4),
            on_bytes=on_bytes,
        )
    except OptimizedTransportUnavailable as exc:
        # The compatibility route retains cancellation during the transfer.
        _api._LOGGER.info(
            "model_transport.companion_fallback model=%s run=%s reason=%s",
            config.key, run_dt.isoformat(), exc,
        )
        path, transferred = download_indexed_subset_fallback(
            companion,
            search,
            inventory=inventory,
            save_dir=download_dir,
            cancelled=cancelled,
            on_bytes=on_bytes,
        )
    local_path = _api._local_grib_path(path)
    if local_path is None:
        raise RetrievalError(
            "%s surface-height companion download is incomplete" % config.label
        )
    return local_path, int(transferred or 0), str(companion.grib), fields


def _retrieve_rrfs_dataset(config, run_dt, fxx, *, download_dir,
                           progress_callback, cancelled, on_bytes=None):
    """Fetch and combine RRFS pressure and ground GRIB over NOMADS.

    The two products are always fetched together. The ground file is not an
    optional enrichment but the only published source of the verified surface
    row, so a failure there is fatal rather than something to route around --
    unlike the invariant-height companion, which has a working fallback.
    """
    from sharpmod_rs import nwp_subset_directory

    _api.require_runtime_dependencies()
    combined_path = nwp_subset_directory(download_dir) / (
        f"{config.key}-{run_dt:%Y%m%d%H}-f{int(fxx):03d}"
        "-verified-surface.grib2"
    )
    # A warm hit must not touch the network at all. The component subsets are
    # deleted after they are combined, so re-running the fetch to re-derive the
    # field list would re-transfer up to 350 MB; the sidecar records it instead.
    if combined_path.exists() and _valid_grib(combined_path):
        recorded = rrfs_nomads.read_provenance(combined_path)
        if recorded is not None:
            _api._emit_progress(progress_callback, "cached")
            return _api._LocalGribDataset(combined_path), SimpleNamespace(
                grib=recorded["source_url"].split(";")[0],
                _sharpmod_cache_hit=True,
                _sharpmod_source_url=recorded["source_url"],
                _sharpmod_fields=recorded["fields"],
                _sharpmod_search=build_noaa_search(
                    recorded["pressure_fields"]
                ),
                _sharpmod_transport=(
                    f"{rrfs_nomads.TRANSPORT}+surface-companion"
                ),
            )

    _api._emit_progress(progress_callback, "downloading")
    try:
        pressure, surface = rrfs_nomads.fetch_pair(
            config.key,
            config.kwargs.get("domain"),
            run_dt,
            int(fxx),
            download_dir=combined_path.parent,
            member=config.kwargs.get("member"),
            cancelled=cancelled,
            on_bytes=on_bytes,
        )
    except DownloadCancelled:
        raise
    except rrfs_nomads.RrfsUnavailable as exc:
        raise RetrievalError(
            "no %s data for run %s F%03d: %s"
            % (config.label, run_dt.isoformat(), int(fxx), exc)
        ) from exc
    except (ValueError, OSError, OptimizedTransportUnavailable) as exc:
        raise RetrievalError(
            "failed to retrieve %s data for %s F%03d: %s"
            % (config.label, run_dt.isoformat(), int(fxx), exc)
        ) from exc

    fields = tuple(dict.fromkeys((*pressure.fields, *surface.fields)))
    if not supports_noaa_surface_merge(fields):
        raise RetrievalError(
            "%s did not publish a complete verified-surface contract "
            "(fetched: %s)" % (config.label, ", ".join(fields))
        )
    # Pressure levels lead so the combined stream matches the message order
    # every other verified-surface product uses.
    combined_path = _api._combine_grib_payloads(
        (pressure.path, surface.path), combined_path
    )
    source_url = f"{pressure.source_url};{surface.source_url}"
    rrfs_nomads.write_provenance(
        combined_path,
        fields=fields,
        source_url=source_url,
        pressure_fields=pressure.fields,
    )
    # The combined stream is the only payload the decoder reads. Keeping the
    # components as well would double a 3-km forecast hour to about 700 MB and
    # let roughly four of them fill the managed cache budget, and it would buy
    # nothing: pruning removes a whole model-hour entry, so a surviving
    # component could never be reused on its own.
    for component in (pressure.path, surface.path):
        if component != combined_path:
            _quiet_remove(component)
    transferred = pressure.transferred_bytes + surface.transferred_bytes
    _api._emit_progress(progress_callback, "decoding", transferred)
    source = SimpleNamespace(
        grib=pressure.source_url,
        _sharpmod_source_url=source_url,
        _sharpmod_fields=fields,
        _sharpmod_search=build_noaa_search(pressure.fields),
        _sharpmod_transport=(
            f"{rrfs_nomads.TRANSPORT}+surface-companion"
        ),
    )
    # A companion-completed payload is always decoded from the local file, the
    # same way the CFS and invariant-height routes are: the combined stream is
    # the only place both halves of the ground contract exist together.
    return _api._LocalGribDataset(combined_path), source


def _retrieve_dataset(config, run_dt, fxx, member=None, download_dir=None,
                      progress_callback=None, cancelled=None, lat=None,
                      lon=None, on_bytes=None):
    """Route point products before locating indexed forecast grids."""
    if config.key in _api.POINT_PROVIDER_KEYS:
        if lat is None or lon is None:
            raise RetrievalError(
                "%s uses a point-only provider and requires lat/lon"
                % config.label
            )
        if config.key in _api.ECCC_POINT_KEYS:
            dataset = eccc_geomet.fetch_point(
                config.key,
                float(lat),
                float(lon),
                run_time=run_dt,
                fxx=int(fxx),
                progress_callback=progress_callback,
                cancelled=cancelled,
            )
            capability = eccc_geomet.get_capability(config.key)
            source = SimpleNamespace(
                grib=eccc_geomet.GEOMET_URL,
                _sharpmod_source_url=eccc_geomet.GEOMET_URL,
                _sharpmod_fields=capability.fields,
                _sharpmod_transport="wms-getfeatureinfo-point",
            )
            return dataset, source

        dataset = openmeteo.fetch_point(
            config.key,
            float(lat),
            float(lon),
            run_time=run_dt,
            fxx=int(fxx),
            progress_callback=progress_callback,
            cancelled=cancelled,
        )
        # The dataset already publishes the three ``_sharpmod_*`` attributes the
        # hour cache duck-types on; they are mirrored onto a source object so
        # this returns the same shape as every other branch.
        source = SimpleNamespace(
            grib=dataset._sharpmod_source_url,
            _sharpmod_source_url=dataset._sharpmod_source_url,
            _sharpmod_fields=dataset._sharpmod_fields,
            _sharpmod_transport=dataset._sharpmod_transport,
        )
        return dataset, source

    _api._emit_progress(progress_callback, "locating")
    if config.key in _api.DIRECT_GRIB_KEYS:
        return _api._retrieve_rrfs_dataset(
            config, run_dt, fxx,
            download_dir=download_dir,
            progress_callback=progress_callback,
            cancelled=cancelled,
            on_bytes=on_bytes,
        )
    if _api.hrrr_zarr_candidate(config, fxx, lat, lon):
        mode = os.environ.get("SHARPMOD_HRRR_BACKEND", "auto").strip().lower()
        _api._emit_progress(progress_callback, "downloading")
        try:
            dataset, source = fetch_hrrr_zarr_point(
                run_dt,
                int(fxx),
                float(lat),
                float(lon),
                cache_dir=download_dir,
                cancelled=cancelled,
                on_bytes=on_bytes,
            )
            _api._emit_progress(
                progress_callback,
                "decoding",
                getattr(source, "downloaded_bytes", 0),
            )
            return dataset, source
        except ZarrBackendUnavailable as exc:
            if mode == "zarr":
                raise RetrievalError(
                    "forced HRRR Zarr retrieval failed: %s" % exc
                ) from exc
            _api._LOGGER.info(
                "hrrr_zarr.fallback run=%s fxx=%03d reason=%s",
                run_dt.isoformat(), int(fxx), exc,
            )
    _api.require_runtime_dependencies()
    locate = _api.NwpSource
    companion_fetch = None
    try:  # pragma: no cover - live network / cache path
        source = locate(config, run_dt, int(fxx), member, cancelled=cancelled)
        if config.nwp_model == "hiresw":
            return source.open_href(download_dir, cancelled, on_bytes, progress_callback), source
        search, selected_fields, planned_inventory = _api._planned_model_search(
            source, config)
        contract_complete = _api._inventory_has_surface_contract(planned_inventory)
        missing_surface = () if contract_complete else tuple(
            _api.surface_contract_status(planned_inventory)["missing"]
        )
        # Terrain height is time-invariant, and ECMWF open data and GEFS
        # publish it only in the run's F000 file. When that single field is
        # all that is missing, complete the contract from the analysis file
        # instead of refusing.
        needs_invariant_height = (
            not contract_complete
            and int(fxx) != 0
            and missing_surface == ("surface_height",)
        )
        needs_surface_companion = not contract_complete and not needs_invariant_height
        if needs_surface_companion and config.key not in {"cfs", "ecmwf-ifs-9km"}:
            raise RetrievalError(
                "%s currently publishes no complete verified-surface "
                "contract (surface pressure/height, 2-m thermodynamics, and "
                "10-m winds); refusing a pressure-only sounding (missing: %s)"
                % (config.label, ", ".join(missing_surface) or "unknown")
            )
        from sharpmod.backends import get_backend

        if get_backend().name == "rust":
            from sharpmod_rs import ModelCompanionFetch

            companion_fetch = ModelCompanionFetch(
                locate, config, run_dt, int(fxx), member, download_dir,
                cancelled, on_bytes, needs_surface_companion,
                needs_invariant_height,
            )
        expected_bytes = _api._subset_download_bytes(planned_inventory)
        _api._emit_progress(progress_callback, "downloading", expected_bytes)
        transport = None
        local_path = None
        decode_point = None
        source_url = str(source.grib)
        if lat is not None and lon is not None and selected_fields \
                and _api._point_backends_enabled() and nomads_supported(config) \
                and _api._prefer_nomads_subset(
                    expected_bytes, config.key, source_url):
            try:
                from sharpmod.backends import get_backend

                point_fetch = download_nomads_subset
                if get_backend().name == "rust":
                    from sharpmod_rs import ModelPointSubset

                    point_fetch = ModelPointSubset(point_fetch)
                _path, _transferred_bytes, source_url = point_fetch(
                    source,
                    config,
                    search,
                    selected_fields,
                    float(lat),
                    float(lon),
                    save_dir=download_dir,
                    cancelled=cancelled,
                    on_bytes=on_bytes,
                )
                local_path = _api._local_grib_path(_path)
                transport = "nomads-subregion"
            except SourceRoutingUnavailable as exc:
                _api._LOGGER.info(
                    "model_sources.nomads_fallback model=%s run=%s fxx=%03d "
                    "reason=%s",
                    config.key, run_dt.isoformat(), int(fxx), exc,
                )
        if transport is None:
            if cancelled is not None and cancelled():
                raise DownloadCancelled("forecast-model download cancelled")
            transport = "optimized-ranges"
            if lat is not None and lon is not None and _api._direct_grib_enabled():
                from sharpmod.backends import get_backend

                if get_backend().name == "rust":
                    from sharpmod_rs import GribDownloadPoint
                    from sharpmod.backends.rust_backend import _eccodes_library_path

                    decode_point = GribDownloadPoint(
                        _eccodes_library_path(), float(lat), float(lon))
            try:
                _path, _transferred_bytes = _api.download_indexed_subset(
                    source,
                    search,
                    inventory=planned_inventory,
                    save_dir=download_dir,
                    cancelled=cancelled,
                    workers=range_worker_count(default=4),
                    on_bytes=on_bytes,
                    decode_point=decode_point,
                )
                local_path = _api._local_grib_path(_path)
            except OptimizedTransportUnavailable as exc:
                transport = "compat-ranges"
                _api._LOGGER.info(
                    "model_transport.fallback model=%s run=%s fxx=%03d "
                    "reason=%s",
                    config.key, run_dt.isoformat(), int(fxx), exc,
                )
                downloaded, _transferred_bytes = (
                    _api.download_indexed_subset_fallback(
                        source,
                        search,
                        inventory=planned_inventory,
                        save_dir=download_dir,
                        cancelled=cancelled,
                        on_bytes=on_bytes,
                    )
                )
                local_path = _api._local_grib_path(downloaded)
        if cancelled is not None and cancelled():
            raise DownloadCancelled("forecast-model download cancelled")
        if local_path is None:
            raise RetrievalError("%s subset download is incomplete" % config.label)
        companion_fields = ()
        if needs_surface_companion:
            (
                companion_path,
                _companion_bytes,
                companion_url,
                companion_fields,
            ) = companion_fetch.result() if companion_fetch is not None else _api._surface_companion(
                locate,
                config,
                run_dt,
                fxx,
                member,
                download_dir,
                cancelled,
                on_bytes=on_bytes,
            )
            local_path = _api._combine_grib_payloads(
                (local_path, companion_path),
                local_path.with_suffix(".verified-surface.grib2"),
            )
            source_url = f"{source_url};{companion_url}"
            transport = f"{transport}+surface-companion"
        elif needs_invariant_height:
            (
                companion_path,
                _companion_bytes,
                companion_url,
                companion_fields,
            ) = companion_fetch.result() if companion_fetch is not None else _api._surface_height_companion(
                locate,
                config,
                run_dt,
                member,
                download_dir,
                cancelled,
                on_bytes=on_bytes,
            )
            local_path = _api._combine_grib_payloads(
                (local_path, companion_path),
                local_path.with_suffix(".verified-surface.grib2"),
            )
            source_url = f"{source_url};{companion_url}"
            transport = f"{transport}+invariant-height-companion"
        if config.key == "gefs":
            local_path, pressure_url = source.append_gefs(
                local_path, download_dir, cancelled, on_bytes,
            )
            source_url = f"{source_url};{pressure_url}"
            transport = f"{transport}+gefs-b"
        source._sharpmod_fields = selected_fields
        if companion_fields:
            source._sharpmod_fields = tuple(dict.fromkeys(
                (*selected_fields, *companion_fields)
            ))
        if decode_point is not None:
            decode_point.finish(os.fspath(local_path))
        source._sharpmod_search = search
        source._sharpmod_transport = transport
        source._sharpmod_source_url = source_url

        return _api._LocalGribDataset(local_path), source
    except (RetrievalError, DownloadCancelled):
        raise
    except Exception as exc:  # pragma: no cover - live failure path
        raise RetrievalError(
            "failed to retrieve %s data for %s F%03d: %s"
            % (config.label, run_dt.isoformat(), int(fxx), exc)) from exc
    finally:
        if companion_fetch is not None:
            companion_fetch.close()
