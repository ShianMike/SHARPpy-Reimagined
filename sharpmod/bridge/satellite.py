"""Bridge validation for the shared native GOES map renderer."""

from __future__ import annotations

from typing import Any

from sharpmod.bridge import cancellation, params as p
from sharpmod.bridge.errors import BridgeError


def _short(exc: Exception) -> str:
    text = str(exc).strip()
    return text.splitlines()[0][:200] if text else type(exc).__name__


def goes_frame(params: dict[str, Any]) -> dict[str, Any]:
    """The GOES frame nearest ``valid_time``, rendered over the map's extent."""
    p.keys(params, ("valid_time",), ("channel",))
    when = p.time(params, "valid_time")
    import sharpmod_rs

    from sharpmod.providers import satellite_context as sat

    channel = p.choice(params, "channel", sharpmod_rs.goes_map_channels(), "infrared")
    try:
        return sharpmod_rs.goes_map_frame(p.iso(when), channel, cancellation.event())
    except sat.SatelliteContextError as exc:
        cancellation.check()
        raise BridgeError(
            "OVERLAY_FETCH_FAILED",
            f"The GOES satellite frame could not be loaded: {_short(exc)}.",
            True,
        ) from None


HANDLERS = {
    "satellite.goes": goes_frame,
}
