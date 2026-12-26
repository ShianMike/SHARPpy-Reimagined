"""Bounded live-provider probes for model availability and recent surface-field contracts.

The helpers bound forecast requests and report whether the extraction path can
retrieve required fields; they support preflight diagnostics without running a full
point decode."""

from __future__ import annotations

from datetime import timedelta
from datetime import timezone
from sharpmod.providers import eccc_geomet
from sharpmod.providers import openmeteo
from sharpmod.providers import rrfs_nomads
from sharpmod.models.model_surface import SURFACE_CONTRACT_VERSION
from sharpmod.models.model_transport import DownloadCancelled
from sharpmod.tools.era5_extract import _as_datetime
import threading
import tempfile
import time
from sharpmod.tools import model_extract as _api


class _BoundedProbeRequests:
    """Thread-scoped timeout/cancellation proxy for direct NOMADS calls."""

    def __init__(
        self,
        delegate,
        *,
        owner_thread: int,
        request_timeout: float,
        deadline: float | None,
        cancelled,
    ):
        self._delegate = delegate
        self._owner_thread = int(owner_thread)
        self._request_timeout = max(0.1, float(request_timeout))
        self._deadline = deadline
        self._cancelled = cancelled

    def __getattr__(self, name):
        return getattr(self._delegate, name)

    def _owner_call(self) -> bool:
        return threading.get_ident() == self._owner_thread

    def _remaining(self) -> float:
        _api._probe_cancel_if_requested(self._cancelled)
        if self._deadline is None:
            return self._request_timeout
        remaining = self._deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError("forecast-model availability probe timed out")
        return min(self._request_timeout, remaining)

    @staticmethod
    def _clamp_timeout(value, limit: float):
        if value is None:
            return limit
        if isinstance(value, (tuple, list)):
            return tuple(min(max(0.1, float(item)), limit) for item in value)
        return min(max(0.1, float(value)), limit)

    def _request(self, method: str, *args, **kwargs):
        if not self._owner_call():
            return getattr(self._delegate, method)(*args, **kwargs)
        limit = self._remaining()
        kwargs["timeout"] = self._clamp_timeout(kwargs.get("timeout"), limit)
        response = getattr(self._delegate, method)(*args, **kwargs)
        try:
            self._remaining()
        except (TimeoutError, DownloadCancelled):
            response.close()
            raise
        return response

    def get(self, *args, **kwargs):
        return self._request("get", *args, **kwargs)

    def head(self, *args, **kwargs):
        return self._request("head", *args, **kwargs)


def probe(
    model,
    run_time=None,
    fxx=0,
    member=None,
    open_subset=False,
    *,
    cancelled=None,
    request_timeout: float | None = None,
    deadline_seconds: float | None = None,
):
    """Return a live availability probe dict for one supported model."""
    _api._probe_cancel_if_requested(cancelled)
    config = _api.get_config(model)
    if config.unavailable_reason:
        return {
            "model": config.key,
            "label": config.label,
            "fxx": int(fxx),
            "available": False,
            "subset_opened": False,
            "surface_contract_complete": False,
            "error": "%s cannot produce a sounding: %s"
            % (config.label, config.unavailable_reason),
        }
    if config.key in _api.OPENMETEO_POINT_KEYS:
        if member is not None:
            return {
                "model": config.key,
                "label": config.label,
                "fxx": int(fxx),
                "available": False,
                "subset_opened": False,
                "error": "%s is deterministic and has no members"
                % config.label,
            }
        # Manifest-only. Open-Meteo requests are metered against the user's own
        # allowance, and the interface re-probes whenever a selection changes,
        # so a background availability check here would spend their quota on
        # keystrokes. Ingestion is confirmed when the sounding is fetched.
        return openmeteo.probe(
            config.key, run_time=run_time, fxx=fxx, cancelled=cancelled)

    if config.key in _api.ECCC_POINT_KEYS:
        if member is not None:
            return {
                "model": config.key,
                "label": config.label,
                "fxx": int(fxx),
                "available": False,
                "subset_opened": False,
                "error": "%s is deterministic and has no members"
                % config.label,
            }
        result = eccc_geomet.probe(
            config.key,
            run_time=run_time,
            fxx=fxx,
            cancelled=cancelled,
            request_timeout=request_timeout,
            deadline_seconds=deadline_seconds,
        )
        if open_subset:
            result["note"] = (
                "GeoMet availability is layer-based; point values are "
                "opened during extraction."
            )
        return result
    run_dt = _api._run_datetime(run_time, config)
    result = {
        "model": config.key,
        "label": config.label,
        "run": run_dt.strftime("%Y-%m-%d %H:%M"),
        "fxx": int(fxx),
        "available": False,
        "subset_opened": False,
        "surface_contract_complete": False,
        "surface_contract_present": [],
        "surface_contract_missing": [
            name for name, _expression in _api._SURFACE_CONTRACT_EXPRESSIONS
        ],
        "surface_contract_version": SURFACE_CONTRACT_VERSION,
    }
    try:
        _api._probe_cancel_if_requested(cancelled)
        if config.key in _api.DIRECT_GRIB_KEYS:
            if member is not None and member != config.kwargs.get("member"):
                raise ValueError("select a configured RRFS or REFS model instead of overriding its member")
            if int(fxx) not in _api.forecast_hours(config, cycle_hour=run_dt.hour):
                raise ValueError("forecast hour is not published by this model")
            timeout = 5.0 if request_timeout is None else request_timeout
            deadline = (None if deadline_seconds is None else
                        time.monotonic() + max(0.1, float(deadline_seconds)))
            with rrfs_nomads._new_session() as session:
                bounded = _api._BoundedProbeRequests(
                    session, owner_thread=threading.get_ident(),
                    request_timeout=timeout, deadline=deadline, cancelled=cancelled,
                )
                domain = config.kwargs["domain"]
                fixed_member = config.kwargs.get("member")
                release, url, pressure = rrfs_nomads._pressure_inventory(
                    bounded, domain, run_dt, fxx, member=fixed_member,
                    timeout=timeout, cancelled=cancelled,
                )
                rrfs_nomads.pressure_field_plan(pressure)
                surface_url = rrfs_nomads.build_url(
                    release, run_dt, fxx, rrfs_nomads.SURFACE_PRODUCT,
                    domain, member=fixed_member,
                )
                surface, _total = rrfs_nomads._inventory(
                    bounded, surface_url, timeout=timeout, cancelled=cancelled,
                )
                bounded._remaining()
                if open_subset:
                    _api.require_runtime_dependencies()
                    import cfgrib

                    with tempfile.TemporaryDirectory(prefix="sharpmod-probe-") as directory:
                        payloads = rrfs_nomads.fetch_pair(
                            config.key, domain, run_dt, fxx,
                            download_dir=directory, member=fixed_member,
                            session=bounded, timeout=timeout, workers=1, cancelled=cancelled,
                        )
                        variables = set()
                        for payload in payloads:
                            _api._probe_cancel_if_requested(cancelled)
                            datasets = cfgrib.open_datasets(payload.path, backend_kwargs={"indexpath": ""})
                            try:
                                variables.update(str(name) for ds in datasets for name in ds.data_vars)
                            finally:
                                for ds in datasets:
                                    ds.close()
                        bounded._remaining()
                        result.update(subset_opened=True, data_vars=sorted(variables))
            contract = _api.surface_contract_status({
                "search_this": [record.line for record in surface],
            })
            result.update(
                available=True, grib=url, surface_grib=surface_url,
                provider=rrfs_nomads.PROVIDER, transport=rrfs_nomads.TRANSPORT,
                inventory_rows=len(pressure) + len(surface),
                surface_contract_complete=contract["complete"],
                surface_contract_present=list(contract["present"]),
                surface_contract_missing=list(contract["missing"]),
            )
            return result
        _api.require_runtime_dependencies()
        budget = _api.NwpProbeBudget(request_timeout, deadline_seconds)
        source = _api.NwpSource(
            config, run_dt, int(fxx), member, cancelled=cancelled, budget=budget,
        )
        result["grib"] = source.grib
        inv = source.inventory()
        result["inventory_rows"] = len(inv["search_this"])
        if config.key in {"ecmwf-ifs-9km", "cfs"}:
            surface = _api.NwpSource(
                config, run_dt, int(fxx), member, surface=True,
                cancelled=cancelled, budget=budget,
            )
            result["surface_grib"] = surface.grib
            inv = surface.inventory()
            result["inventory_rows"] += len(inv["search_this"])
        _api._probe_cancel_if_requested(cancelled)
        contract = _api.surface_contract_status(inv)
        result["surface_contract_complete"] = contract["complete"]
        result["surface_contract_present"] = list(contract["present"])
        result["surface_contract_missing"] = list(contract["missing"])
        result["surface_contract_version"] = SURFACE_CONTRACT_VERSION
        if config.nwp_model == "hiresw":
            source.describe_archive(result)
        if (
            not contract["complete"]
            and int(fxx) != 0
            and tuple(contract["missing"]) == ("surface_height",)
            and _api._f000_publishes_surface_height(
                _api.NwpSource,
                config,
                run_dt,
                member=member,
                cancelled=cancelled, budget=budget,
            )
        ):
            # Extraction completes this from the run's F000 invariant
            # terrain height, so this request remains usable.
            result["surface_contract_invariant_companion"] = True
            result["surface_contract_complete"] = True
            result["surface_contract_present"] = [
                *contract["present"], "surface_height",
            ]
            result["surface_contract_missing"] = []
        if open_subset:
            _api._probe_cancel_if_requested(cancelled)
            with tempfile.TemporaryDirectory(prefix="sharpmod-probe-") as directory:
                ds, _source = _api._retrieve_dataset(
                    config, run_dt, fxx, member=member, download_dir=directory,
                    cancelled=cancelled,
                )
                try:
                    variables = {
                        str(name) for group in ds._open_fallback_sources()
                        for name in group.data_vars
                    }
                finally:
                    ds.close()
            result["subset_opened"] = True
            result["data_vars"] = sorted(variables)
        result["available"] = True
    except DownloadCancelled:
        raise
    except Exception as exc:
        result["error"] = "%s: %s" % (type(exc).__name__, exc)
    return result


def probe_recent_surface_contract(
    model,
    *,
    reference_time=None,
    fxx=0,
    member=None,
    lookback_cycles=8,
    open_subset=False,
):
    """Probe completed cycles until one live inventory can be classified."""
    config = _api.get_config(model)
    limit = int(lookback_cycles)
    if limit < 1:
        raise ValueError("lookback_cycles must be at least 1")
    anchor = (
        _api._run_datetime(None, config)
        if reference_time is None
        else _as_datetime(reference_time)
    )
    if anchor.tzinfo is None:
        anchor = anchor.replace(tzinfo=timezone.utc)
    cursor = anchor.astimezone(timezone.utc).replace(
        minute=0,
        second=0,
        microsecond=0,
    )
    cycles = set(int(hour) for hour in config.cycles)
    candidates = []
    while len(candidates) < limit:
        if cursor.hour in cycles:
            candidates.append(cursor)
        cursor -= timedelta(hours=1)

    attempts = []
    last = None
    for candidate in candidates:
        last = _api.probe(
            config.key,
            run_time=candidate,
            fxx=fxx,
            member=member,
            open_subset=open_subset,
        )
        attempts.append({
            "run": last.get("run", candidate.strftime("%Y-%m-%d %H:%M")),
            "available": bool(last.get("available")),
            "error": last.get("error"),
        })
        if last.get("available"):
            break
    if last is None:  # pragma: no cover - limit validation prevents this
        raise RuntimeError("no provider cycles were probed")
    last["attempted_runs"] = attempts
    last["lookback_cycles"] = limit
    return last
