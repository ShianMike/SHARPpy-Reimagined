"""Layer-derived thermodynamic parameters for SharpTab.

Successor to ``sharppy.sharptab.params``. This module hosts the layer
thermodynamic computations that operate on an analyzed profile. The first
resident is the surface-to-1 km AGL lapse rate (Requirement 3).

Design principle (SHARPpy Reimagined design.md, "Design Principles"):

    *Missing data propagates, never crashes.* Every computation returns
    :data:`~sharpmod.sharptab.constants.MISSING` rather than raising when a
    required input is absent/masked or the profile is too shallow to define the
    requested layer.

Physical-range clamping of results to :data:`MISSING` (Requirement 14.6) is a
responsibility of the Profile lazy-attribute wiring (task 8.1), *not* of these
raw computations, so :func:`lapse_rate` returns the numeric lapse rate for any
layer it can resolve and reserves :data:`MISSING` for genuinely undefined inputs.
"""

from __future__ import annotations

import numpy as np
import numpy.ma as ma

from . import interp
from . import parcels
from .constants import MISSING, is_missing
from sharpmod.upstream.upstream_warnings import known_sharppy_numerical_warnings

__all__ = ["lapse_rate", "layer_cape_agl", "layer_cape_isotherm"]

_MAX_NATIVE_SIX_KM_CAPE_LEVEL_GAP_M = 500.0

#: Sentinel distinguishing "no native result is available" (fall back to the
#: ``interp``-based path) from ``None`` (a computed missing value).
_NATIVE_UNAVAILABLE = object()


def _native_lapse_column(prof, name):
    """Return one reported-level column as a NaN-filled contiguous float array.

    Masked entries cross the boundary as NaN, which the native interpolation
    kernel filters. Returns ``None`` when the profile does not expose the
    column as array data.
    """
    field = _get_masked_field(prof, name)
    if field is None:
        return None
    return np.ascontiguousarray(field.filled(np.nan), dtype=float).reshape(-1)


def _native_lapse_rate_agl(prof, lower, upper):
    """Native height-AGL lapse rate, or ``_NATIVE_UNAVAILABLE``.

    The native kernel reproduces the ``interp.temp_at_hght_agl`` path exactly
    for any profile exposing the raw ``hght``/``tmpc`` columns and a usable
    ``sfc`` index; any surprise (absent columns, an unusable index) falls back
    to the ``interp``-based path below.
    """
    try:
        hght = _native_lapse_column(prof, "hght")
        tmpc = _native_lapse_column(prof, "tmpc")
        if hght is None or tmpc is None:
            return _NATIVE_UNAVAILABLE
        sfc = int(getattr(prof, "sfc", 0))
        import sharpmod_rs

        return sharpmod_rs.sharptab_lapse_rate_agl(
            hght, tmpc, sfc, float(lower), float(upper))
    except Exception:
        return _NATIVE_UNAVAILABLE


def _native_lapse_rate_pres(prof, lower, upper):
    """Native pressure-coordinate lapse rate, or ``_NATIVE_UNAVAILABLE``.

    ``logp`` follows the ``interp`` convention: the profile's own ``logp``
    column when it exposes one, ``log10(pres)`` otherwise. Profiles exposing
    neither, or anything the native call cannot consume, fall back to the
    ``interp``-based path below.
    """
    try:
        hght = _native_lapse_column(prof, "hght")
        tmpc = _native_lapse_column(prof, "tmpc")
        logp = _native_lapse_column(prof, "logp")
        if logp is None:
            pres = _native_lapse_column(prof, "pres")
            if pres is not None:
                with np.errstate(divide="ignore", invalid="ignore"):
                    logp = np.log10(pres)
        if hght is None or tmpc is None or logp is None:
            return _NATIVE_UNAVAILABLE
        import sharpmod_rs

        return sharpmod_rs.sharptab_lapse_rate_pres(
            logp, hght, tmpc, float(lower), float(upper))
    except Exception:
        return _NATIVE_UNAVAILABLE


def _lapse_bound(value):
    """A float layer bound for the native combiner, or ``None`` when missing."""
    if is_missing(value):
        return None
    return float(value)


def lapse_rate(prof, lower, upper, agl=False):
    """Compute the lapse rate ``(T_lower - T_upper) / depth`` in degrees C/km.

    The lapse rate is the temperature *decrease* across the layer normalised by
    the layer depth, so a normally cooling atmosphere yields a positive value.

    Parameters
    ----------
    prof : profile-like
        Any object exposing the standard reported-level arrays
        (``pres``, ``hght``, ``tmpc``, ...) consumed by
        :mod:`sharpmod.sharptab.interp`.
    lower : float
        Layer bottom. Height in metres AGL when ``agl`` is ``True``; otherwise
        pressure in hPa.
    upper : float
        Layer top. Height in metres AGL when ``agl`` is ``True``; otherwise
        pressure in hPa.
    agl : bool, optional
        When ``True``, ``lower`` / ``upper`` are heights above ground level
        (metres) and the layer-bound temperatures are obtained via
        :func:`interp.temp_at_hght_agl`; the layer depth is the AGL height
        difference. When ``False`` (default), ``lower`` / ``upper`` are pressure
        levels (hPa) and the depth is derived from the interpolated heights of
        those levels.

    Returns
    -------
    float or MISSING
        The lapse rate in degrees C/km, or
        :data:`~sharpmod.sharptab.constants.MISSING` when:

        * the layer bottom and top coincide (zero depth),
        * either layer-bound temperature is missing/masked -- which includes the
          surface temperature or surface height being masked, and the case where
          the highest valid level lies below the requested top (the top
          temperature cannot be interpolated), or
        * (pressure mode) either layer-bound height is missing/masked.

    Notes
    -----
    For the SFC-1 km AGL lapse rate the caller uses
    ``lapse_rate(prof, 0, 1000, agl=True)`` which evaluates
    ``(T_sfc - T_1km) / 1.0 km``. When 1 km AGL is not a reported level its
    temperature is interpolated between the two bracketing reported levels
    (Requirement 3.3); when the profile does not reach 1 km AGL the top
    temperature is :data:`MISSING` and the whole result propagates as
    :data:`MISSING` (Requirement 3.4).
    """
    if lower == upper:
        return MISSING

    if agl:
        native = _native_lapse_rate_agl(prof, lower, upper)
        if native is not _NATIVE_UNAVAILABLE:
            return MISSING if native is None else native
        t_lower = interp.temp_at_hght_agl(prof, lower)
        t_upper = interp.temp_at_hght_agl(prof, upper)
        # The AGL depth is the bound difference, so the bounds themselves
        # carry the layer heights to the native combiner.
        z_lower, z_upper = lower, upper
    else:
        native = _native_lapse_rate_pres(prof, lower, upper)
        if native is not _NATIVE_UNAVAILABLE:
            return MISSING if native is None else native
        t_lower = interp.temp(prof, lower)
        t_upper = interp.temp(prof, upper)
        z_lower = interp.hght(prof, lower)
        z_upper = interp.hght(prof, upper)

    import sharpmod_rs

    value = sharpmod_rs.sharptab_lapse_rate_from_bounds(
        _lapse_bound(t_lower), _lapse_bound(t_upper),
        _lapse_bound(z_lower), _lapse_bound(z_upper),
    )
    return MISSING if value is None else value


# ---------------------------------------------------------------------------
# Layer-integrated CAPE (6CAPE and HGZ CAPE) -- task 5.2
# ---------------------------------------------------------------------------
#
# ``6CAPE`` is CAPE integrated over the SFC -> 6 km AGL layer (Requirement 21);
# ``HGZ CAPE`` is CAPE integrated over the hail-growth-zone layer bounded by the
# -10 degrees C and -30 degrees C isotherms (Requirement 19). Both are computed
# by lifting a surface-based parcel and accumulating positive buoyancy only
# between the two layer-bound pressures.
#
# The layer bounds are resolved with :mod:`sharpmod.sharptab.interp` so a bound
# that is not a reported level is interpolated between the two bracketing
# reported levels (Requirements 19.3, 21.3): ``pres_at_hght_agl`` for the 6 km
# AGL top and ``pres_at_isotherm`` for the -10 / -30 degrees C isotherms.
#
# The buoyancy integral itself is delegated to the installed
# ``sharppy.sharptab.params.cape`` -- the sanctioned reference oracle, mirroring
# how :mod:`sharpmod.sharptab.ecape` uses ``sharppy`` for its parcel ascent
# (design.md, Property 10: agreement with the upstream SHARPpy value). ``sharppy``
# is imported lazily; if it is unavailable the helpers degrade to :data:`MISSING`
# rather than raising, honouring the design principle *missing data propagates,
# never crashes*.


def _get_masked_field(prof, name):
    """Return ``prof.<name>`` as a NaN-masked float array, or ``None`` if absent."""
    arr = getattr(prof, name, None)
    if arr is None:
        return None
    return ma.masked_invalid(ma.asanyarray(arr, dtype=float))


def _has_masked(*arrays) -> bool:
    """Return ``True`` if any of the given arrays is absent or has a masked entry."""
    for arr in arrays:
        if arr is None:
            return True
        if ma.getmaskarray(arr).any():
            return True
    return False


@known_sharppy_numerical_warnings()
def _layer_cape(prof, pbot, ptop):
    """Return the positive buoyancy (CAPE, J/kg) of a SFC parcel between ``pbot``/``ptop``.

    ``pbot`` / ``ptop`` are the (already resolved) layer-bound pressures in hPa
    with ``pbot > ptop`` (pressure decreases upward). The undiluted surface-based
    parcel buoyancy integral is obtained from the installed ``sharppy`` package.

    Returns :data:`MISSING` when the required pressure/height/temperature/moisture
    data is missing or masked, when ``sharppy`` is unavailable, or on any
    unexpected failure -- this function never raises.
    """
    pres = _get_masked_field(prof, "pres")
    hght = _get_masked_field(prof, "hght")
    tmpc = _get_masked_field(prof, "tmpc")
    dwpc = _get_masked_field(prof, "dwpc")

    if pres is None or hght is None or tmpc is None or dwpc is None:
        return MISSING

    n = int(pres.size)
    if n < 2 or hght.size != n or tmpc.size != n or dwpc.size != n:
        return MISSING

    # Layer-scoped masking (Req 19.5 / 21.5): drop levels lacking a usable
    # vertical coordinate (masked pres/hght/tmpc) rather than rejecting the whole
    # profile for a single missing level, and require at least two that remain.
    # A still-masked moisture datum on a retained level is carried as the -9999
    # sentinel, which the sharppy CAPE oracle masks.
    core_valid = ~(ma.getmaskarray(pres) | ma.getmaskarray(hght)
                   | ma.getmaskarray(tmpc))
    m = int(np.count_nonzero(core_valid))
    if m < 2:
        return MISSING

    pres_f = np.asarray(ma.asanyarray(pres)[core_valid].filled(-9999.0), dtype=float)
    hght_f = np.asarray(ma.asanyarray(hght)[core_valid].filled(-9999.0), dtype=float)
    tmpc_f = np.asarray(ma.asanyarray(tmpc)[core_valid].filled(-9999.0), dtype=float)
    dwpc_f = np.asarray(ma.asanyarray(dwpc)[core_valid].filled(-9999.0), dtype=float)

    # Winds are not needed for CAPE but ``create_profile`` requires them; use the
    # profile's winds (on the retained levels) when present, otherwise a benign
    # calm column.
    wdir = _get_masked_field(prof, "wdir")
    wspd = _get_masked_field(prof, "wspd")
    if wdir is None or wspd is None or wdir.size != n or wspd.size != n:
        wdir_f = np.zeros(m, dtype=float)
        wspd_f = np.zeros(m, dtype=float)
    else:
        wdir_f = np.asarray(ma.asanyarray(wdir)[core_valid].filled(0.0), dtype=float)
        wspd_f = np.asarray(ma.asanyarray(wspd)[core_valid].filled(0.0), dtype=float)

    try:
        from sharppy.sharptab import profile as sp_profile
        from sharppy.sharptab import params as sp_params
    except Exception:
        return MISSING

    try:
        # Reuse the prepared, masked thermodynamic columns when all original
        # coordinates survived the layer filter.
        if m == n and isinstance(prof, sp_profile.BasicProfile):
            sp_prof = prof
        else:
            sp_prof = sp_profile.create_profile(
                profile="default",
                pres=pres_f,
                hght=hght_f,
                tmpc=tmpc_f,
                dwpc=dwpc_f,
                wdir=wdir_f,
                wspd=wspd_f,
                missing=-9999.0,
                strictQC=False,
            )
        pcl = sp_params.cape(sp_prof, pbot=float(pbot), ptop=float(ptop))
        bplus = pcl.bplus
    except Exception:
        return MISSING

    if is_missing(bplus):
        return MISSING
    bplus = float(bplus)
    if not np.isfinite(bplus):
        return MISSING
    return bplus


def _native_six_km_cape_eligible(prof) -> bool:
    """Return whether reported-level spacing is dense enough for cached 6CAPE.

    The native parcel workspace closely matches the reference integral on
    model-style profiles, but the two integrations can diverge materially when
    the environmental column has kilometre-scale gaps. Include the interpolated
    6-km boundary in the spacing check so a large final gap cannot slip through.
    """
    import sharpmod_rs

    hght = _get_masked_field(prof, "hght")
    if hght is None or hght.size < 2:
        return False

    try:
        sfc = int(getattr(prof, "sfc", 0))
    except (TypeError, ValueError):
        return False

    arr = np.ascontiguousarray(hght.filled(np.nan), dtype=float).reshape(-1)
    return sharpmod_rs.native_six_km_cape_eligible(
        arr, sfc, _MAX_NATIVE_SIX_KM_CAPE_LEVEL_GAP_M,
    )


def layer_cape_agl(prof, bottom, top):
    """Compute CAPE (J/kg) integrated over the ``bottom`` -> ``top`` m AGL layer.

    Used for 6CAPE via ``layer_cape_agl(prof, 0, 6000)``: the CAPE of a
    surface-based parcel accumulated between the surface and 6 km AGL
    (Requirement 21).

    Parameters
    ----------
    prof : profile-like
        Any object exposing the standard reported-level arrays (``pres``,
        ``hght``, ``tmpc``, ``dwpc``, ...).
    bottom : float
        Layer bottom height in metres AGL (``0`` for the surface).
    top : float
        Layer top height in metres AGL (``6000`` for 6CAPE).

    Returns
    -------
    float or MISSING
        The layer CAPE in J/kg, or
        :data:`~sharpmod.sharptab.constants.MISSING` when:

        * the layer is degenerate -- its top is at or below its bottom
          (``top <= bottom``) (Requirement 21.4),
        * the profile does not extend to ``top`` m AGL, so the top-bound
          pressure cannot be interpolated (Requirement 21.4),
        * the resolved layer collapses in pressure (``pbot <= ptop``), or
        * required pressure/temperature/moisture data is missing or masked
          (Requirement 21.5).

    Notes
    -----
    The layer-bound pressures are interpolated from the reported levels via
    :func:`interp.pres_at_hght_agl` (Requirement 21.3). The cached native
    surface-parcel result is reused for sufficiently resolved 0--6 km columns;
    sparse columns retain the reference ``sharppy`` parcel ascent. Never raises.
    """
    if top <= bottom:
        return MISSING

    pbot = interp.pres_at_hght_agl(prof, bottom)
    ptop = interp.pres_at_hght_agl(prof, top)
    if is_missing(pbot) or is_missing(ptop):
        return MISSING

    pbot = float(pbot)
    ptop = float(ptop)
    if pbot <= ptop:
        # Degenerate: the top is at or below the bottom in pressure terms.
        return MISSING

    if (
        np.isclose(bottom, 0.0)
        and np.isclose(top, 6000.0)
        and _native_six_km_cape_eligible(prof)
    ):
        sbpcl = parcels.parcel(prof, "surface")
        if sbpcl is not None and np.isfinite(sbpcl.cape_6km):
            return float(sbpcl.cape_6km)

    return _layer_cape(prof, pbot, ptop)


def layer_cape_isotherm(prof, temp_bottom, temp_top):
    """Compute CAPE (J/kg) integrated over the ``temp_bottom`` -> ``temp_top`` layer.

    Used for HGZ CAPE via ``layer_cape_isotherm(prof, -10, -30)``: the CAPE of a
    surface-based parcel accumulated across the hail-growth-zone layer bounded by
    the -10 degrees C (bottom) and -30 degrees C (top) isotherms (Requirement 19).

    Parameters
    ----------
    prof : profile-like
        Any object exposing the standard reported-level arrays (``pres``,
        ``hght``, ``tmpc``, ``dwpc``, ...).
    temp_bottom : float
        Temperature (degrees C) of the layer bottom isotherm (warmer; ``-10``).
    temp_top : float
        Temperature (degrees C) of the layer top isotherm (colder; ``-30``).

    Returns
    -------
    float or MISSING
        The layer CAPE in J/kg, or
        :data:`~sharpmod.sharptab.constants.MISSING` when:

        * the profile does not span both isotherms, so a bound cannot be
          interpolated (Requirement 19.4),
        * the layer is degenerate -- the top isotherm level is at or below the
          bottom isotherm level (``pbot <= ptop`` in pressure) (Requirement 19.4),
          or
        * required pressure/temperature/moisture data is missing or masked
          (Requirement 19.5).

    Notes
    -----
    The isotherm-bound pressures are interpolated from the reported levels via
    :func:`interp.pres_at_isotherm` (Requirement 19.3); the buoyancy integral is
    delegated to the reference ``sharppy`` parcel ascent.

    The HGZ layer sits *well above* the parcel's LCL. ``sharppy``'s
    ``params.cape`` only integrates positive buoyancy correctly when its
    ``pbot`` is at or below the LCL: when ``pbot`` is elevated it seeds the
    moist ascent with the LCL parcel temperature *placed at* ``pbot``, yielding
    a spuriously warm, hugely buoyant parcel (HGZ CAPE far exceeding the
    profile's total CAPE). To avoid that, both buoyancy integrals are anchored
    at the surface -- where ``cape`` is valid -- and differenced. Because
    ``cape`` accumulates only positive layer contributions, the difference

        CAPE(sfc -> -30 C) - CAPE(sfc -> -10 C)

    is exactly the positive buoyancy the parcel gains *inside* the -10/-30 C
    layer, i.e. HGZ CAPE as a subset of the parcel's total CAPE. Never raises.
    """
    pbot = interp.pres_at_isotherm(prof, temp_bottom)
    ptop = interp.pres_at_isotherm(prof, temp_top)
    if is_missing(pbot) or is_missing(ptop):
        return MISSING

    pbot = float(pbot)
    ptop = float(ptop)
    if pbot <= ptop:
        # Degenerate: the colder isotherm is not above the warmer isotherm.
        return MISSING

    # Anchor the parcel ascent at the surface so ``sharppy``'s cape() integrates
    # the layer correctly (see Notes).
    sfc = interp.pres_at_hght_agl(prof, 0.0)
    if is_missing(sfc):
        return MISSING
    sfc = float(sfc)
    if sfc <= ptop:
        # The whole column is at/above the colder isotherm: no HGZ below its top.
        return MISSING

    # Positive buoyancy accumulated from the surface up to the cold (-30 C) bound.
    cape_to_top = _layer_cape(prof, sfc, ptop)
    if is_missing(cape_to_top):
        return MISSING

    # ...and up to the warm (-10 C) bound. When the surface is already at/above
    # the warm isotherm, there is no sub-HGZ layer to subtract.
    if sfc > pbot:
        cape_to_bottom = _layer_cape(prof, sfc, pbot)
        if is_missing(cape_to_bottom):
            return MISSING
    else:
        cape_to_bottom = 0.0

    hgz = float(cape_to_top) - float(cape_to_bottom)
    if not np.isfinite(hgz):
        return MISSING
    # Clamp tiny negative residue from differencing two independent integrals.
    return max(hgz, 0.0)
