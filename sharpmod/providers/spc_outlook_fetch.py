"""Time-valid SPC outlook selection and overlay retrieval.

A layer is returned only when the product's own valid/expiry window covers the requested
time; shared product definitions and the provider-facing API remain in ``spc_outlook``."""

from __future__ import annotations

import json
from datetime import datetime, timedelta
from datetime import timezone
from sharpmod.maps.map_overlays import OverlayLayer
from typing import Callable
import urllib.request
from sharpmod.providers import spc_outlook as _api


def fetch_layer(
        valid_time: datetime,
        *,
        now: datetime | None = None,
        product: str = _api.DEFAULT_PRODUCT,
        opener: Callable[..., bytes] | None = None,
        should_cancel: Callable[[], bool] | None = None,
        disk_cache: bool = True,
        day: int | None = None,
) -> OverlayLayer | None:
    """Return the outlook layer for a valid time or an explicit latest issuance.

    ``None`` means "SPC published nothing that covers this time" -- before the
    2020 archive, beyond Day 3, or a quiet day with no outlook on file. That is
    an ordinary answer, not an error, and it is cached so repeated scrubbing
    over such a period stays local.

    A candidate is accepted only once its own ``VALID``/``EXPIRE`` window is
    confirmed to contain ``valid_time``.  The live endpoints in particular
    advance without warning, so trusting the URL alone would eventually draw
    yesterday's outlook over today's sounding.
    """
    if day is not None or (now is None and opener is None and not disk_cache):
        if should_cancel is not None and should_cancel():
            return None
        import sharpmod_rs

        if valid_time.tzinfo is None:
            raise ValueError("candidates_for requires a tz-aware valid_time")
        when_iso = (
            valid_time.astimezone(timezone.utc)
            .isoformat(timespec="seconds")
            .replace("+00:00", "Z")
        )
        options = {} if day is None else {"day": day}
        try:
            native = sharpmod_rs.spc_outlook_fetch(when_iso, product=product, **options)
        except (ValueError, RuntimeError) as exc:
            raise _api.OutlookError(str(exc)) from None
        if native is None:
            return None
        return _api._layer_from_native(json.loads(native))
    if now is None:
        now = datetime.now(timezone.utc)

    candidates = _api.candidates_for(valid_time, now, product)
    if not candidates:
        return None
    if _api._day_miss_cached(candidates):
        # This exact candidate set has already been walked to exhaustion.
        return None

    recent = any(
        request.live or (request.issued is not None
                         and request.issued > now - timedelta(days=1))
        for request in candidates)
    miss_ttl = _api.LIVE_CACHE_TTL_S if recent else _api.MISS_CACHE_TTL_S
    fallback: OverlayLayer | None = None
    exhausted = True
    for request in candidates:
        if should_cancel is not None and should_cancel():
            return None

        hit, cached = _api._cache_get(request.url)
        if hit:
            if cached is None:
                continue
            if cached.covers(valid_time):
                return cached
            fallback = cached if fallback is None else fallback
            continue

        # An archived issuance is immutable, so a previous session's copy is
        # as good as a fresh request and costs no network at all.
        from_disk = None if request.live or not disk_cache else _api._disk_read(request.url)
        if from_disk is not None:
            try:
                layer = _api.parse_outlook(
                    from_disk, source_url=request.url, day=request.day,
                    label=request.label, product=product, require_qualified=True)
            except _api.OutlookError:
                layer = None
            if (layer is not None and layer.valid_from is not None
                    and layer.valid_to is not None):
                _api._cache_put(request.url, layer, _api.ARCHIVE_CACHE_TTL_S)
                if layer.covers(valid_time):
                    return layer
                fallback = layer if fallback is None else fallback
                continue

        try:
            payload = _api._fetch_bytes(request.url, opener)
        except urllib.error.HTTPError as exc:
            if exc.code == 404:
                # Not yet issued, or never existed. Remember it and move on.
                _api._cache_put(request.url, None, miss_ttl)
                continue
            # A server-side error says nothing about whether the product
            # exists, so this walk must not be recorded as a settled "nothing
            # here" verdict that suppresses retries for hours.
            exhausted = False
            _api.logger.debug(
                "spc_outlook.http_error url=%s code=%s", request.url, exc.code)
            continue
        except (urllib.error.URLError, OSError, ValueError, _api.OutlookError) as exc:
            exhausted = False
            _api.logger.debug("spc_outlook.fetch_failed url=%s err=%s",
                         request.url, exc)
            continue

        try:
            layer = _api.parse_outlook(
                payload,
                source_url=request.url,
                day=request.day,
                label=request.label,
                product=product,
                require_qualified=True,
            )
        except _api.OutlookError as exc:
            _api.logger.debug("spc_outlook.decode_failed url=%s err=%s",
                         request.url, exc)
            exhausted = False
            continue

        if layer.valid_from is None or layer.valid_to is None:
            exhausted = False
            continue

        ttl = _api.LIVE_CACHE_TTL_S if request.live else _api.ARCHIVE_CACHE_TTL_S
        _api._cache_put(request.url, layer, ttl)
        if not request.live and disk_cache:
            _api._disk_write(request.url, payload)

        if layer.covers(valid_time):
            return layer
        # A real product that does not cover the target: keep it only as a last
        # resort and keep looking for one that does.
        fallback = layer if fallback is None else fallback

    if fallback is not None:
        _api.logger.debug(
            "spc_outlook.window_mismatch valid=%s using=%s",
            valid_time, fallback.source_url)
        return fallback
    if exhausted:
        # Every candidate was reachable and none of them held an outlook, so
        # record the verdict once for the whole set instead of relying on the
        # individual 404 tombstones surviving in the per-URL cache.
        _api._remember_day_miss(
            candidates, ttl=miss_ttl if recent else _api.DAY_MISS_CACHE_TTL_S)
    return None
