"""The bridge's map operations against real sharpmod, with offline stand-ins.

The providers' network calls are replaced by the stand-ins of
``scripts/export_map_fixtures.py``; the bridge code, the HRRR derivation and
reprojection, the SPC parser, and the place index are the real ones.
"""

from __future__ import annotations

import base64
import importlib.util
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path

import numpy as np
import pytest

from sharpmod.bridge import fields, map_layers
from sharpmod.bridge.errors import BridgeError

ROOT = Path(__file__).resolve().parents[2]
CONTRACTS = ROOT / "src-tauri" / "contracts"
EXPORTER = ROOT / "scripts" / "export_map_fixtures.py"


def _exporter():
    spec = importlib.util.spec_from_file_location("export_map_fixtures", EXPORTER)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


EXPORT = _exporter()


@pytest.fixture(autouse=True)
def map_cache(tmp_path, monkeypatch):
    monkeypatch.setenv("SHARPMOD_HRRR_FIELD_CACHE", str(tmp_path / "maps"))


@pytest.fixture
def offline(monkeypatch):
    with EXPORT.stand_ins():
        try:
            yield
        finally:
            # Undo test overrides before stand_ins restores the real providers.
            monkeypatch.undo()


@pytest.mark.parametrize("fail", [False, True])
def test_offline_restores_providers_after_test_overrides(fail):
    from sharpmod.providers import hrrr_field, radar_mosaic

    download = hrrr_field._download_fields
    radar = radar_mosaic.fetch_frame
    patches = pytest.MonkeyPatch()
    fixture = offline.__wrapped__(patches)
    try:
        next(fixture)
        patches.setattr(hrrr_field, "_download_fields", lambda *_args, **_kwargs: {})
        patches.setattr(radar_mosaic, "fetch_frame", lambda *_args, **_kwargs: None)
        if fail:
            with pytest.raises(RuntimeError, match="test failed"):
                fixture.throw(RuntimeError("test failed"))
    finally:
        fixture.close()
        patches.undo()
    assert hrrr_field._download_fields is download
    assert radar_mosaic.fetch_frame is radar


def test_downloaded_frames_survive_memory_eviction_and_corrupt_files_reload(offline, monkeypatch):
    from sharpmod.bridge import contours, frame_cache
    from sharpmod.providers import hrrr_field

    request = {"model": "hrrr", "product": "hgt-wind-500", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
    grid = fields.grid(request)
    lines = contours.contours(request)
    hrrr_field.clear_cache()
    monkeypatch.setattr(hrrr_field, "_download_fields", lambda *_args, **_kwargs: pytest.fail("redownloaded a saved frame"))
    assert fields.grid(request) == grid
    assert contours.contours(request) == lines
    model, product, run, hour = fields._request(request)
    frame_cache.path("contours", model, product.key, run, hour, fields.FRAME).unlink()
    assert fields.grid(request) == grid  # A missing auxiliary file must not block an offline raster.
    target = frame_cache.path("grid", model, product.key, run, hour, fields.FRAME)
    assert target != frame_cache.path("grid", "rrfs-a", product.key, run, hour, fields.FRAME)
    assert target != frame_cache.path("grid", model, product.key, run, hour, (1, 1))
    target.write_bytes(b"interrupted download")
    assert frame_cache.read(target) is None
    with pytest.raises(BridgeError):
        fields.grid({**request, "forecast_hour": -1})


def test_the_committed_map_fixtures_are_current():
    for relative, data in EXPORT.build().items():
        assert (CONTRACTS / relative).read_bytes() == data, (
            f"{relative} is stale; run scripts/export_map_fixtures.py"
        )


@pytest.mark.parametrize("south", [12.190000000000005, 12.190000000000017])
def test_transported_bounds_ignore_platform_projection_roundoff(south):
    assert fields._bounds((-152.87862250405016, -49.41598658564436, south, 61.30917328500873)) == {
        "west": -152.8786225, "east": -49.41598659, "south": 12.19, "north": 61.30917329,
    }


def test_cold_raster_and_geometry_share_one_acquisition(offline, monkeypatch):
    from concurrent.futures import ThreadPoolExecutor
    from threading import Event
    from sharpmod.bridge import contours
    from sharpmod.providers import hrrr_field

    hrrr_field.clear_cache()
    original = hrrr_field._download_fields
    calls = []
    downloading, resume = Event(), Event()
    def download(*args, **kwargs):
        calls.append((args[0].key, kwargs["model"]))
        downloading.set()
        assert resume.wait(timeout=5)
        return original(*args, **kwargs)
    monkeypatch.setattr(hrrr_field, "_download_fields", download)
    request = {"model": "hrrr", "product": "hgt-wind-500", "run_time": EXPORT.RUN_TIME, "forecast_hour": 2}
    with ThreadPoolExecutor(2) as pool:
        raster = pool.submit(fields.grid, request)
        assert downloading.wait(timeout=5)
        geometry = pool.submit(contours.contours, request)
        resume.set()
        grid, lines = raster.result(timeout=10), geometry.result(timeout=10)
    assert calls == [("hgt-wind-500", "hrrr")]
    assert grid["data_base64"] and lines["wind"] and lines["paths"]
    hrrr_field.clear_cache()
    assert fields.grid(request) == grid and contours.contours(request) == lines
    assert len(calls) == 1 and not fields._FLIGHTS
    from sharpmod.bridge.frame_cache import cached_hours, path
    cache_request = {"model": "hrrr", "products": ["hgt-wind-500"], "run_time": EXPORT.RUN_TIME, "hours": [1, 2]}
    assert cached_hours(cache_request) == [2]
    model, product, run, hour = fields._request(request)
    path("contours", model, product.key, run, hour, fields.FRAME).unlink()
    assert cached_hours(cache_request) == []


@pytest.mark.parametrize("model", ("ecmwf-ifs-9km", "openmeteo-ecmwf-ifs025"))
def test_global_forecast_cache_uses_native_steps_through_f360(model):
    from sharpmod.bridge.frame_cache import cached_hours, path, write
    from sharpmod.tools.model_extract import forecast_hours

    request = {"model": model, "products": ["tmp-2m"],
               "run_time": "2026-10-26T00:00:00Z", "hours": list(forecast_hours(model, cycle_hour=0))}
    write(path("grid", model, "tmp-2m", datetime(2026, 10, 26, tzinfo=UTC), 360, fields.FRAME),
          {"product": "tmp-2m", "forecast_hour": 360})
    assert len(request["hours"]) == 85
    assert cached_hours(request) == [360]
    for invalid in ({"hours": [147]}, {"run_time": "2026-10-26T18:00:00Z", "hours": [150]}):
        with pytest.raises(BridgeError, match="ECMWF publishes"):
            cached_hours({**request, **invalid})


def test_auxiliary_failure_keeps_the_raster_and_can_retry(offline, monkeypatch):
    from sharpmod.bridge import contours
    original = contours._from_decoded
    def fail(*_args):
        raise BridgeError("FIELD_FETCH_FAILED", "too many contours", False)
    monkeypatch.setattr(contours, "_from_decoded", fail)
    request = {"model": "hrrr", "product": "hgt-wind-500", "run_time": EXPORT.RUN_TIME, "forecast_hour": 3}
    assert fields.grid(request)["data_base64"]
    with pytest.raises(BridgeError, match="too many contours"):
        contours.contours(request)
    monkeypatch.setattr(contours, "_from_decoded", original)
    assert contours.contours(request)["wind"]
    assert not fields._FLIGHTS


@pytest.mark.parametrize("model", ["hrrr", "rrfs-a", "nam-3km-conus", *(f"refs-m{i}" for i in range(1, 6))])
def test_model_catalogues_reuse_scales_and_only_offer_published_products(model):
    from sharpmod.providers import hrrr_products as hp

    catalog = fields.catalog({"model": model})
    assert catalog["field_model"] == model
    assert len(catalog["products"]) == {"hrrr": 49, "rrfs-a": 47, "nam-3km-conus": 44}.get(model, 148)
    assert any(item["key"] == "ltng" for item in catalog["products"]) == (model != "nam-3km-conus")
    if model == "nam-3km-conus":
        with pytest.raises(BridgeError, match="not a nam-3km-conus field product"):
            fields._request({"model": model, "product": "ltng", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1})
    for product in hp.available_products(model):
        if product.key.endswith("-ptype"):
            # The p-type composites carry their own four-band ramps instead of a
            # shared palette: four 17-swatch bands plus a legend group each.
            assert product.palette.stepped and len(product.palette.stops) == 68
            assert product.palette.ptype_labels is not None and len(product.palette.ptype_labels) == 4
        else:
            shared_key = (
                "apcp" if product.key.startswith("qpf-")
                else "tmp-2m" if product.key == "tmp-2m-wind"
                else "dpt-2m" if product.key == "dpt-2m-wind"
                else "mlcin" if product.key == "sbcin"
                else "refc" if product.key == "refd-1km"
                else "snod" if product.key == "snow-1h"
                else product.key
            )
            if shared_key in hp.PRODUCTS:
                assert product.palette is hp.PRODUCTS[shared_key].palette
            elif product.key == "lcl":
                assert (product.palette.minimum, product.palette.maximum, product.palette.units) == (0.0, 10000.0, "m")
                assert product.palette.stepped
                assert len(product.palette.tick_values()) == 16
            elif model.startswith("refs-m"):
                assert product.palette.units and product.palette.minimum < product.palette.maximum
            else:
                assert product.key == "cape-0-3km"
        for spec in product.all_fields:
            if model == "nam-3km-conus":
                assert spec.source == hp.SOURCE_SURFACE
            if model != "hrrr" and spec.variable == "REFC":
                assert spec.level == "entire atmosphere (considered as a single layer)"
            if spec.variable == "LTNG":
                assert spec.level == "entire atmosphere"
                assert spec.forecast == ("max fcst" if model == "rrfs-a" or model.startswith("refs-") else "")
    if model.startswith("refs-"):
        assert "Composite Parameters" in catalog["categories"]
        assert "Winter Weather" in catalog["categories"]
        assert {
            "scp", "stp", "sbcin", "lcl", "ehi-0-1km", "ehi-0-3km",
            "qpf-1h", "qpf-1h-ptype", "qpf-6h", "qpf-12h", "qpf-24h", "apcp", "snow-1h",
        } <= {item["key"] for item in catalog["products"]}
        assert {item["key"] for item in catalog["products"]}.isdisjoint(hp._REFS_UNSUPPORTED)


def test_refs_member_composites_use_published_surface_and_shear_fields():
    from sharpmod.providers import hrrr_products as hp

    products = {item.key: item for item in hp.available_products("refs-m1")}
    scp = products["scp"].derive({
        "sbcape": np.array([[1000.0, np.nan]], dtype=np.float32),
        "srh03": np.array([[50.0, 50.0]], dtype=np.float32),
        "ushr06": np.array([[20.0, 20.0]], dtype=np.float32),
        "vshr06": np.array([[0.0, 0.0]], dtype=np.float32),
    })
    np.testing.assert_allclose(scp[0, 0], 1.0)
    assert np.isnan(scp[0, 1])

    stp = products["stp"].derive({
        "sbcape": np.array([[1500.0, 1500.0]], dtype=np.float32),
        "sbcin": np.array([[-50.0, -50.0]], dtype=np.float32),
        "tmp2m": np.array([[293.15, 297.15]], dtype=np.float32),
        "dpt2m": np.array([[285.15, 285.15]], dtype=np.float32),
        "srh01": np.array([[150.0, 150.0]], dtype=np.float32),
        "ushr06": np.array([[20.0, 20.0]], dtype=np.float32),
        "vshr06": np.array([[0.0, 0.0]], dtype=np.float32),
    })
    np.testing.assert_allclose(stp[0], [1.0, 0.5], rtol=1e-6)

    sbcin = products["sbcin"].derive({
        "sbcin": np.array([[-75.0, np.nan]], dtype=np.float32),
    })
    np.testing.assert_allclose(sbcin[0, 0], -75.0)
    assert np.isnan(sbcin[0, 1])

    lcl = products["lcl"].derive({
        "tmp2m": np.array([[293.15, 285.15, np.nan]], dtype=np.float32),
        "dpt2m": np.array([[285.15, 290.15, 285.15]], dtype=np.float32),
    })
    np.testing.assert_allclose(lcl[0, :2], [1000.0, 0.0], rtol=1e-6)
    assert np.isnan(lcl[0, 2])

    ehi01 = products["ehi-0-1km"].derive({
        "sbcape": np.array([[1600.0, np.nan]], dtype=np.float32),
        "srh01": np.array([[200.0, 200.0]], dtype=np.float32),
    })
    np.testing.assert_allclose(ehi01[0, 0], 2.0, rtol=1e-6)
    assert np.isnan(ehi01[0, 1])

    ehi03 = products["ehi-0-3km"].derive({
        "sbcape": np.array([[1600.0, np.nan]], dtype=np.float32),
        "srh03": np.array([[300.0, 300.0]], dtype=np.float32),
    })
    np.testing.assert_allclose(ehi03[0, 0], 3.0, rtol=1e-6)
    assert np.isnan(ehi03[0, 1])

    assert products["sbcin"].label == "Surface-Based CIN"
    assert products["lcl"].label == "Surface-Based LCL Height"
    assert products["ehi-0-1km"].label == "Energy Helicity Index (EHI): 0-1 km AGL"
    assert products["ehi-0-3km"].label == "Energy Helicity Index (EHI): 0-3 km AGL"
    for key, expected_label, expected_hours in (
        ("qpf-1h", "1-h QPF", 1),
        ("qpf-6h", "6-h QPF", 6),
        ("qpf-12h", "12-h QPF", 12),
        ("qpf-24h", "24-h QPF", 24),
        ("apcp", "Total QPF", 0),
        ("snow-1h", "1-h Snowfall", 1),
        ("qpf-1h-ptype", "1-h QPF Rate, Precipitation Type, 1000-500 mb Thickness", 1),
    ):
        assert products[key].label == expected_label
        assert products[key].max_hours == expected_hours
    # 2.54 mm over the trailing hour is a 0.1 in/h rate; the categorical flags
    # pick the band, freezing rain first among the frozen types.
    qpf_ptype = products["qpf-1h-ptype"].derive({
        "apcp": np.full((1, 4), 2.54, dtype=np.float32),
        "crain": np.array([[1.0, 0.0, 0.0, 0.0]], dtype=np.float32),
        "csnow": np.array([[0.0, 1.0, 0.0, 0.0]], dtype=np.float32),
        "cfrzr": np.array([[0.0, 0.0, 1.0, 0.0]], dtype=np.float32),
        "cicep": np.array([[0.0, 0.0, 0.0, 1.0]], dtype=np.float32),
    })
    np.testing.assert_allclose(qpf_ptype[0], [0.1004, 10.1004, 20.1004, 30.1004], atol=1e-5)
    snow = products["snow-1h"].derive({"asnow": np.array([[0.0254, np.nan]], dtype=np.float32)})
    np.testing.assert_allclose(snow[0, 0], 1.0, rtol=1e-6)
    assert np.isnan(snow[0, 1])


def test_switching_models_keeps_separate_numeric_grids(offline, monkeypatch):
    from sharpmod.providers import hrrr_field

    calls = []
    def download(_product, _run, _hour, *, model, **_kwargs):
        calls.append(model)
        return {"refc": np.full(hrrr_field.HRRR_SHAPE, len(calls), dtype=np.float32)}

    monkeypatch.setattr(hrrr_field, "_download_fields", download)
    models = ["hrrr", "rrfs-a", "nam-3km-conus", *(f"refs-m{i}" for i in range(1, 6))]
    for _repeat in range(2):
        for value, model in enumerate(models, start=1):
            grid = fields.grid({"model": model, "product": "refc", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1})
            assert grid["value_min"] == grid["value_max"] == value
            if model.startswith("refs-"):
                assert f"m00{model[-1]}" in grid["source_url"]
    assert calls == models


@pytest.mark.parametrize(("model", "hour"), [("nam-3km-conus", 60), ("rrfs-a", 84), ("refs-m5", 60)])
def test_model_forecast_limits_apply_to_grids_and_contours(model, hour):
    request = {"model": model, "product": "hgt-wind-300", "run_time": EXPORT.RUN_TIME, "forecast_hour": hour}
    assert fields._request(request)[-1] == hour
    for changes in ({"forecast_hour": hour + 1}, {"run_time": "2026-10-04T17:00:00Z"}):
        with pytest.raises(BridgeError):
            fields._request({**request, **changes})
    with pytest.raises(BridgeError, match="not a refs-m5 field product"):
        fields._request({**request, "model": "refs-m5", "product": "mlcape"})


def test_nam_one_kilometre_shear_interpolates_above_terrain_and_keeps_missing():
    from sharpmod.providers import hrrr_products as hp

    product = next(item for item in hp.available_products("nam-3km-conus") if item.key == "shear-0-1km")
    terrain = np.array([[0, 2000, np.nan]], dtype=np.float32)
    inputs = {"sfchgt": terrain, "ugrd10": np.array([[3, 3, 3]]), "vgrd10": np.array([[4, 4, 4]])}
    for level, height in zip(hp._SHEAR_LEVELS, (600, 1400, 2400, 3400, 4400, 6400), strict=True):
        inputs[f"hgt{level}"] = np.full(terrain.shape, height)
        for component, base, slope in (("ugrd", 3, 0.01), ("vgrd", 4, 0.02)):
            inputs[f"{component}{level}"] = base + (height - terrain - 10) * slope
    result = product.derive(inputs)
    np.testing.assert_allclose(result[0, :2], np.hypot(9.9, 19.8) * hp.MS_TO_KT, rtol=1e-6)
    assert np.isnan(result[0, 2])


def test_the_grid_is_the_derived_field_quantized_without_visible_loss(offline):
    from sharpmod.providers import hrrr_field

    grid = fields.grid(
        {"product": "refc", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
    )
    cells = np.frombuffer(base64.b64decode(grid["data_base64"]), dtype="<u2")
    run = datetime(2026, 10, 4, 18, tzinfo=UTC)
    values = hrrr_field.cached_derived("hrrr:refc", run, 1, EXPORT.FIXTURE_FRAME).reshape(-1)
    decoded = np.where(
        cells == grid["nodata"], np.nan, cells * grid["scale"] + grid["offset"]
    )
    finite = np.isfinite(values)
    assert np.array_equal(finite, np.isfinite(decoded))
    assert (
        np.nanmax(np.abs(decoded[finite] - values[finite])) <= grid["scale"] / 2 + 1e-6
    )
    assert grid["value_min"] == pytest.approx(float(np.nanmin(values)))
    assert (grid["width"], grid["height"]) == EXPORT.FIXTURE_FRAME


@pytest.mark.parametrize(
    ("key", "record", "value", "units", "ticks"),
    [
        ("rh-2m", "rh2m", 67.5, "%", list(range(0, 101, 10))),
        ("ltng", "ltng", 18.5, "flashes", [0, 0.1, 0.3, 1, 3, 6, 15]),
    ],
)
def test_native_surface_grid_keeps_values_units_and_catalogue_scale(
    offline, monkeypatch, key, record, value, units, ticks
):
    from sharpmod.providers import hrrr_field

    monkeypatch.setattr(
        hrrr_field,
        "_download_fields",
        lambda *_args, **_kwargs: {
            record: np.full(hrrr_field.HRRR_SHAPE, value, dtype=np.float32)
        },
    )
    grid = fields.grid(
        {"product": key, "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
    )
    cells = np.frombuffer(base64.b64decode(grid["data_base64"]), dtype="<u2")
    finite = cells != grid["nodata"]
    assert finite.any() and (~finite).any()
    np.testing.assert_array_equal(cells[finite] * grid["scale"] + grid["offset"], value)
    assert grid["units"] == units
    assert grid["value_min"] == grid["value_max"] == value
    assert "wrfsfcf01.grib2" in grid["source_url"]
    product = next(item for item in fields.catalog({})["products"] if item["key"] == key)
    assert product["category"] == "Surface"
    assert product["palette"]["ticks"] == ticks


@pytest.mark.parametrize("missing", ["ugrd300", "vgrd300"])
def test_missing_wind_component_is_a_field_failure_not_an_internal_error(offline, monkeypatch, missing):
    from sharpmod.bridge import contours
    from sharpmod.providers import hrrr_field

    original = hrrr_field._download_fields

    def incomplete(*args, **kwargs):
        decoded = original(*args, **kwargs)
        decoded.pop(missing, None)
        return decoded

    monkeypatch.setattr(hrrr_field, "_download_fields", incomplete)
    request = {"product": "hgt-wind-300", "run_time": "2026-10-04T18:00:00Z", "forecast_hour": 0}
    for operation in (fields.grid, contours.contours):
        with pytest.raises(BridgeError) as failure:
            operation(request)
        assert failure.value.code == "FIELD_FETCH_FAILED"
        assert failure.value.retryable is False


def test_missing_contour_keeps_scalar_winds_usable_and_reports_auxiliary_failure(offline, monkeypatch):
    from sharpmod.bridge import contours
    from sharpmod.providers import hrrr_field

    original = hrrr_field._download_fields

    def incomplete(*args, **kwargs):
        decoded = original(*args, **kwargs)
        decoded.pop("hgt300", None)
        return decoded

    monkeypatch.setattr(hrrr_field, "_download_fields", incomplete)
    request = {"product": "hgt-wind-300", "run_time": "2026-10-04T18:00:00Z", "forecast_hour": 0}
    assert fields.grid(request)["data_base64"]
    with pytest.raises(BridgeError) as failure:
        contours.contours(request)
    assert failure.value.code == "FIELD_FETCH_FAILED"


def test_wind_barbs_rotate_to_earth_and_keep_weak_calm_and_missing_winds():
    from pyproj import Transformer
    from sharpmod.bridge.contours import wind_grid
    from sharpmod.models.lambert_grid import HRRR_GRID, HRRR_PROJ4
    from sharpmod.providers import hrrr_field, hrrr_products

    product = hrrr_products.PRODUCTS["hgt-wind-300"]
    u = np.zeros(HRRR_GRID.shape, dtype=np.float32)
    v = np.zeros_like(u)
    indices = np.array([500 * u.shape[1] + col for col in (100, 600, 900, 1200, 1700)])
    u.ravel()[indices] = [10, 50, 0, np.nan, 20]
    v.ravel()[indices] = [0, 10, 0, 0, -10]
    mapping = hrrr_field._IndexMap(
        5,
        1,
        hrrr_field.COVERAGE_BOUNDS,
        indices,
        np.array([True, True, True, True, False]),
    )
    result = wind_grid(product, {"ugrd300": u, "vgrd300": v}, mapping)
    cells = np.frombuffer(base64.b64decode(result["data_base64"]), dtype="<u2")
    assert list(cells >> 9)[:3] == [
        4,
        20,
        0,
    ]  # 20 kt remains visible below the 50 kt colour floor.
    assert list(cells[3:]) == [65535, 65535]
    inverse = Transformer.from_crs(HRRR_PROJ4, "EPSG:4326", always_xy=True)
    for index, cell in zip(indices[:2], cells[:2], strict=True):
        lon, _ = inverse.transform(
            HRRR_GRID.x0 + index % u.shape[1] * HRRR_GRID.spacing,
            HRRR_GRID.y0 + index // u.shape[1] * HRRR_GRID.spacing,
        )
        turn = np.radians((lon - HRRR_GRID.lon_origin) * HRRR_GRID._n)
        earth_u = u.ravel()[index] * np.cos(turn) + v.ravel()[index] * np.sin(turn)
        earth_v = v.ravel()[index] * np.cos(turn) - u.ravel()[index] * np.sin(turn)
        expected = round(float(np.degrees(np.arctan2(-earth_u, -earth_v)) % 360)) % 360
        assert int(cell & 511) == expected


def test_a_forecast_hour_past_the_cycle_is_refused_honestly(offline):
    with pytest.raises(BridgeError) as info:
        fields.grid(
            {"product": "refc", "run_time": "2026-10-04T17:00:00Z", "forecast_hour": 30}
        )
    assert info.value.code == "FIELD_UNAVAILABLE"
    assert "F018" in str(info.value)
    with pytest.raises(BridgeError) as info:
        fields.grid(
            {"product": "nope", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
        )
    assert info.value.code == "INVALID_ARGUMENT"


@pytest.mark.parametrize(
    ("error", "code", "retryable"),
    [
        ("HrrrFieldUnavailable", "FIELD_UNAVAILABLE", False),
        ("HrrrFieldOffline", "FIELD_FETCH_FAILED", True),
    ],
)
def test_field_failures_become_structured_errors(
    offline, monkeypatch, error, code, retryable
):
    from sharpmod.providers import hrrr_field

    def fail(*_args, **_kwargs):
        raise getattr(hrrr_field, error)("no data")

    monkeypatch.setattr(hrrr_field, "_download_fields", fail)
    with pytest.raises(BridgeError) as info:
        fields.grid(
            {"product": "mlcape", "run_time": EXPORT.RUN_TIME, "forecast_hour": 2}
        )
    assert (info.value.code, info.value.retryable) == (code, retryable)


def test_outlook_areas_keep_spc_colours_and_holes(offline):
    cat = map_layers.spc_outlook({"product": "cat", "valid_time": EXPORT.OUTLOOK_TIME})[
        "outlook"
    ]
    assert [area["label"] for area in cat["areas"]] == ["TSTM", "MRGL", "SLGT"]
    assert [len(area["rings"]) for area in cat["areas"]] == [2, 2, 1]
    assert cat["covers"] is True
    none = map_layers.spc_outlook(
        {"product": "wind", "valid_time": EXPORT.OUTLOOK_TIME}
    )
    assert none["outlook"] is None


def test_published_outlook_with_no_risk_keeps_its_validity(monkeypatch):
    from sharpmod.maps.map_overlays import build_layer
    from sharpmod.providers import spc_outlook_fetch

    valid = datetime(2026, 10, 28, 12, tzinfo=UTC)
    expiry = datetime(2026, 10, 29, 12, tzinfo=UTC)
    layer = build_layer("spc_outlook", "SPC outlook", [],
                        valid_from=valid, valid_to=expiry)
    monkeypatch.setattr(spc_outlook_fetch, "fetch_layer", lambda *a, **kw: layer)
    result = map_layers.spc_outlook({
        "product": "wind", "valid_time": "2026-10-28T18:00:00Z",
    })["outlook"]
    assert result is not None
    assert result["covers"] is True
    assert result["areas"] == []
    assert result["valid_from"] == "2026-10-28T12:00:00Z"
    assert result["valid_to"] == "2026-10-29T12:00:00Z"


def test_outlook_and_radar_failures_are_retryable(offline, monkeypatch):
    from sharpmod.providers import radar_mosaic, spc_outlook, spc_outlook_fetch

    def outlook_fail(*_args, **_kwargs):
        raise spc_outlook.OutlookError("bad payload")

    def radar_fail(*_args, **_kwargs):
        raise radar_mosaic.RadarError("HTTP 503")

    monkeypatch.setattr(spc_outlook_fetch, "fetch_layer", outlook_fail)
    monkeypatch.setattr(radar_mosaic, "fetch_frame", radar_fail)
    for call in (
        lambda: map_layers.spc_outlook(
            {"product": "cat", "valid_time": EXPORT.OUTLOOK_TIME}
        ),
        lambda: map_layers.radar_mosaic({}),
    ):
        with pytest.raises(BridgeError) as info:
            call()
        assert (info.value.code, info.value.retryable) == ("OVERLAY_FETCH_FAILED", True)


def test_browser_radar_keeps_the_providers_default_resolution(offline, monkeypatch):
    from sharpmod.providers import radar_mosaic

    fetch = radar_mosaic.fetch_frame
    calls = []

    def record(product, **kwargs):
        calls.append(kwargs)
        return fetch(product, **kwargs)

    monkeypatch.setattr(radar_mosaic, "fetch_frame", record)
    assert map_layers.radar_mosaic({})["byte_length"] > 0
    assert calls == [{}]


def test_places_are_the_major_cities_then_one_town_per_quarter_degree():
    from sharpmod.maps.map_geography import MAJOR_CITIES

    places = map_layers.place_labels({})["places"]
    cities = [place for place in places if place["tier"] == 1]
    assert [place["name"] for place in cities] == [
        name for name, _lat, _lon in MAJOR_CITIES
    ]
    towns = [place for place in places if place["tier"] == 2]

    def quarter(value: float) -> tuple[int, int]:
        whole = int(np.floor(value))
        return whole, min(3, int((value - whole) * 4.0))

    cells = {(quarter(town["lat"]), quarter(town["lon"])) for town in towns}
    assert len(towns) > 1000 and len(cells) == len(towns)


def test_availability_splits_bundled_and_extra_stations(offline):
    listed = map_layers.station_availability(
        {"observation_time": "2026-10-04T12:00:00Z"}
    )
    assert listed["listed_ids"] == ["72357", "72451"]
    assert [station["id"] for station in listed["extra_stations"]] == ["99901"]
    with pytest.raises(BridgeError) as info:
        map_layers.station_availability({"observation_time": "2026-10-06T12:00:00Z"})
    assert info.value.code == "INVALID_ARGUMENT"


def test_surface_plots_split_speeds_and_distinguish_every_state(offline):
    from sharpmod.bridge import surface_plots

    result = surface_plots.plots(
        {"latitude": 35.2, "longitude": -97.4, "valid_time": "2026-10-04T21:00:00Z"}
    )
    plots = {plot["id"]: plot for plot in result["plots"]}
    # 20 kt from the west: a staff pointing back into the wind, two barbs.
    assert plots["KOUN"]["staff"] == {
        "angle_deg": 180.0,
        "pennants": 0,
        "barbs": 2,
        "halves": 0,
    }
    assert plots["KOUN"]["upper_text"] == "22" and plots["KOUN"]["lower_text"] == "12"
    assert plots["KOUN"]["temperature_c"] == 21.5
    assert plots["KOUN"]["dewpoint_c"] == 12.2
    # Calm stands without a staff; a speed without a direction asks instead.
    assert plots["KOKC"]["wind_state"] == "calm" and plots["KOKC"]["staff"] is None
    assert plots["KSPS"]["wind_state"] == "direction-missing"
    # A stale plot keeps its offset; a checked station and a failed query
    # arrive once each, never twice over.
    assert plots["KSWA"]["stale"] and plots["KSWA"]["offset_min"] == -45.0
    assert plots["KHBR"]["availability"] == "unavailable"
    assert plots["KFOO"]["availability"] == "unknown"
    assert len(plots) == 6
    assert result["counts"] == {
        "matched": 4,
        "stale": 1,
        "no_observation": 1,
        "failed": 1,
        "nearby": 6,
        "queried": 6,
        "unqueried": 0,
    }
    # The speed split the paint path draws: 50s as pennants, 10s as barbs,
    # and the 5 remainder as one half-barb at the staff's inner end.
    assert surface_plots._staff_spec(-65.0, 0.0) == {
        "angle_deg": 0.0,
        "pennants": 1,
        "barbs": 1,
        "halves": 1,
    }
    assert surface_plots._staff_spec(0.0, None) is None
    assert surface_plots._staff_spec(-5.0, -1e-15)["angle_deg"] == 0.0


def test_the_map_handlers_load_no_qt_module():
    code = (
        "import sys; from sharpmod.bridge import fields, map_layers; "
        "fields.catalog({}); map_layers.place_labels({}); "
        "print(sorted(m for m in sys.modules if m.startswith(('PySide', 'PyQt'))))"
    )
    out = subprocess.run(
        [sys.executable, "-c", code], capture_output=True, text=True, check=True
    )
    assert out.stdout.strip() == "[]"


def test_refs_sbcape_variants_share_contours_and_cache_each_statistic(offline, monkeypatch):
    import sharpmod_rs
    from sharpmod.bridge import contours, frame_cache
    from sharpmod.providers import hrrr_field

    calls = []

    def fake_refs_zarr(key, run, hour, timeout, should_cancel=None):
        calls.append(key)
        if key in {"ehi-0-1km", "ehi-0-3km"}:
            srh_name, srh_val = ("srh01", 200.0) if key == "ehi-0-1km" else ("srh03", 300.0)
            return (
                {
                    "sbcape": np.full(hrrr_field.HRRR_SHAPE, 1600.0, dtype=np.float32),
                    srh_name: np.full(hrrr_field.HRRR_SHAPE, srh_val, dtype=np.float32),
                },
                "https://www.spc.noaa.gov/exper/refs/data/2026/10/04/refs-spc_20261004_1800.zarr",
            )
        if key == "scp":
            return (
                {
                    "mucape": np.full(hrrr_field.HRRR_SHAPE, 2000.0, dtype=np.float32),
                    "srh03": np.full(hrrr_field.HRRR_SHAPE, 150.0, dtype=np.float32),
                    "ushr06": np.full(hrrr_field.HRRR_SHAPE, 20.0, dtype=np.float32),
                    "vshr06": np.zeros(hrrr_field.HRRR_SHAPE, dtype=np.float32),
                },
                "https://www.spc.noaa.gov/exper/refs/data/2026/10/04/refs-spc_20261004_1800.zarr",
            )
        if key == "qpf-1h-ptype":
            # The REFS mean decode pairs the consensus composite with the mean
            # sea-level pressure (hPa) and the hydrostatic thickness (dam).
            columns = np.linspace(0.0, 1.0, hrrr_field.HRRR_SHAPE[1], dtype=np.float32)
            return (
                {
                    "qpf1h_ptype": np.full(hrrr_field.HRRR_SHAPE, 10.0804, dtype=np.float32),
                    "mslp": np.tile(980.0 + 60.0 * columns, (hrrr_field.HRRR_SHAPE[0], 1)),
                    "thickness": np.tile(520.0 + 40.0 * columns, (hrrr_field.HRRR_SHAPE[0], 1)),
                },
                "https://www.spc.noaa.gov/exper/refs/data/2026/10/04/refs-spc_20261004_1800.zarr",
            )
        fill = {
            "qpf-3h": 0.45,
            "qpf-6h": 0.85,
            "qpf-24h": 1.75,
            "qpf-48h": 2.6,
            "snow-1h": 0.65,
            "sbcape-min": 250.0,
            "sbcape": 1200.0,
            "sbcape-max": 2400.0,
            "mucape": 1850.0,
            "srh-0-1km": 220.0,
            "stp": 2.5,
            "refc-4h": 55.0,
            "refc-24h": 62.5,
            "wind-10m-4h": 38.0,
            "wind-10m-24h": 44.0,
        }[key]
        scalar_only = {
            "qpf-3h": "qpf3h",
            "qpf-6h": "qpf6h",
            "qpf-24h": "qpf24h",
            "qpf-48h": "qpf48h",
            "snow-1h": "snow1h",
            "srh-0-1km": "srh01",
            "stp": "stp",
            "refc-4h": "refc4h",
            "refc-24h": "refc24h",
            "wind-10m-4h": "wspd10m4h",
            "wind-10m-24h": "wspd10m24h",
        }
        if key in scalar_only:
            return (
                {scalar_only[key]: np.full(hrrr_field.HRRR_SHAPE, fill, dtype=np.float32)},
                "https://www.spc.noaa.gov/exper/refs/data/2026/10/04/refs-spc_20261004_1800.zarr",
            )
        scalar_field = "mucape" if key == "mucape" else "sbcape"
        return (
            {
                scalar_field: np.full(hrrr_field.HRRR_SHAPE, fill, dtype=np.float32),
                "ushr06": np.full(hrrr_field.HRRR_SHAPE, 15.0, dtype=np.float32),
                "vshr06": np.zeros(hrrr_field.HRRR_SHAPE, dtype=np.float32),
            },
            "https://www.spc.noaa.gov/exper/refs/data/2026/10/04/refs-spc_20261004_1800.zarr",
        )

    monkeypatch.setattr(sharpmod_rs, "refs_zarr_map_fields", fake_refs_zarr)
    monkeypatch.setattr(sharpmod_rs, "available_refs_map_products", lambda products, _run, _hour, _timeout: products)
    cat = fields.catalog({"model": "refs", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1})
    cat_by_key = {item["key"]: item for item in cat["products"]}
    assert cat_by_key["qpf-3h"]["forecast_hours"] == list(range(3, 61, 3))
    assert cat_by_key["qpf-6h"]["forecast_hours"] == list(range(6, 61, 6))
    assert cat_by_key["qpf-24h"]["forecast_hours"] == [30, 42, 54]
    assert cat_by_key["qpf-48h"]["forecast_hours"] == [54]
    assert cat_by_key["refc-4h"]["forecast_hours"] == list(range(4, 61))
    assert cat_by_key["wind-10m-4h"]["forecast_hours"] == list(range(4, 61))
    assert cat_by_key["refc-24h"]["forecast_hours"] == [30, 42, 54]
    assert cat_by_key["wind-10m-24h"]["forecast_hours"] == [30, 42, 54]
    for key, expected in (("sbcape-min", 250.0), ("sbcape", 1200.0), ("sbcape-max", 2400.0)):
        request = {"model": "refs", "product": key, "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
        grid = fields.grid(request)
        lines = contours.contours(request)
        assert grid["product"] == key
        assert grid["value_min"] == pytest.approx(expected)
        assert grid["value_max"] == pytest.approx(expected)
        assert lines["product"] == "sbcape" and lines["wind"]
    mucape_req = {"model": "refs", "product": "mucape", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
    mucape_grid = fields.grid(mucape_req)
    mucape_lines = contours.contours(mucape_req)
    assert mucape_grid["product"] == "mucape"
    assert mucape_grid["value_min"] == pytest.approx(1850.0)
    assert mucape_lines["product"] == "mucape" and mucape_lines["wind"]
    # The composite carries mean isobars plus the thickness overlay the REFS
    # mean decode published alongside its consensus grid.
    qpf_request = {"model": "refs", "product": "qpf-1h-ptype", "run_time": EXPORT.RUN_TIME, "forecast_hour": 1}
    qpf_grid = fields.grid(qpf_request)
    assert qpf_grid["product"] == "qpf-1h-ptype"
    assert qpf_grid["value_min"] == pytest.approx(10.0804, abs=1e-3)
    assert qpf_grid["units"] == "in"
    qpf_lines = contours.contours(qpf_request)
    assert qpf_lines["product"] == "qpf-1h-ptype"
    assert qpf_lines["unit"] == "hPa" and qpf_lines["interval"] == 2.0
    assert qpf_lines["thickness"]["unit"] == "dam"
    assert qpf_lines["thickness"]["interval"] == 6.0
    for key, hour, expected, expected_units in (
        ("qpf-3h", 3, 0.45, "in"),
        ("qpf-6h", 6, 0.85, "in"),
        ("qpf-24h", 30, 1.75, "in"),
        ("qpf-48h", 54, 2.6, "in"),
        ("snow-1h", 1, 0.65, "in"),
        ("srh-0-1km", 1, 220.0, "m^2/s^2"),
        ("ehi-0-1km", 1, 2.0, ""),
        ("ehi-0-3km", 1, 3.0, ""),
        ("scp", 1, 6.0, ""),
        ("stp", 1, 2.5, ""),
        ("refc-4h", 4, 55.0, "dBZ"),
        ("refc-24h", 30, 62.5, "dBZ"),
        ("wind-10m-4h", 4, 38.0, "kt"),
        ("wind-10m-24h", 30, 44.0, "kt"),
    ):
        req = {"model": "refs", "product": key, "run_time": EXPORT.RUN_TIME, "forecast_hour": hour}
        grid = fields.grid(req)
        assert grid["product"] == key
        assert grid["value_min"] == pytest.approx(expected, abs=1e-3)
        assert grid["units"] == expected_units
        assert grid["attribution"] == "NOAA Storm Prediction Center REFS"
        with pytest.raises(BridgeError) as err:
            contours.contours(req)
        assert err.value.code == "INVALID_ARGUMENT"
        assert "carries no contour lines" in err.value.message
    assert calls == [
        "sbcape-min", "sbcape", "sbcape-max", "mucape",
        "qpf-1h-ptype", "qpf-3h", "qpf-6h", "qpf-24h", "qpf-48h",
        "snow-1h",
        "srh-0-1km", "ehi-0-1km", "ehi-0-3km", "scp", "stp", "refc-4h", "refc-24h", "wind-10m-4h", "wind-10m-24h",
    ]
    assert frame_cache.cached_hours({
        "model": "refs", "products": ["sbcape-min"], "run_time": EXPORT.RUN_TIME, "hours": [1, 2],
    }) == [1]
