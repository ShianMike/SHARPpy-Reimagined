"""End-to-end regressions for live sounding color-scheme changes.

These tests deliberately exercise the same ``config_changed`` signal used by
the interactive picker.  A palette test that calls ``SPCWidget.updateConfig``
directly would miss the original defect: persisted light colors worked for a
new sounding, while changing an already-open sounding left most vendored
widgets in the dark palette.
"""

from __future__ import annotations

import os

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import numpy as np
import pytest
from qtpy import QtCore, QtGui
from sharppy.viz.preferences import PrefDialog
from sutils.config import Config

from sharpmod import colors, render as render_mod
from sharpmod.rendering.input import (
    _color_style_preferences,
    _apply_selected_color_style,
)
from sharpmod.tests._examples import examples_dir
from sharpmod.viz.SPCWindow import compose_window


@pytest.fixture(scope="module")
def mounted_sounding(qt_app, tmp_path_factory):
    """A real, fully mounted HRRR sounding and its live controller."""
    example = examples_dir() / "hrrr_point_36.68N_95.66W_f018.npz"
    if not example.exists():
        pytest.skip("HRRR .npz example unavailable")

    render_mod.install_font(qt_app)
    render_mod.install_render_patches()
    prof_col, _stn_id = render_mod.decode(str(example))
    config = render_mod.build_config(
        str(tmp_path_factory.mktemp("light-theme")))
    win, controller = compose_window(config, prof_col, mount=True)
    win.resize(1630, 1100)
    for _ in range(4):
        qt_app.processEvents()

    try:
        yield win, controller, config
    finally:
        win.close()
        controller.close()
        qt_app.processEvents()


def _apply_style(qt_app, controller, config, style):
    """Select ``style`` and use only the interactive controller signal."""
    _apply_selected_color_style(config, style)
    controller.config_changed.emit(config)
    for _ in range(4):
        qt_app.processEvents()


def test_destroyed_window_disconnects_live_preference_callback(
        qt_app, tmp_path, monkeypatch):
    """A picker-owned signal must never retain a deleted sounding window."""

    example = examples_dir() / "hrrr_point_36.68N_95.66W_f018.npz"
    if not example.exists():
        pytest.skip("HRRR .npz example unavailable")

    render_mod.install_font(qt_app)
    render_mod.install_render_patches()
    prof_col, _stn_id = render_mod.decode(str(example))
    config = render_mod.build_config(str(tmp_path))
    win, controller = compose_window(config, prof_col, mount=False)

    calls = []
    monkeypatch.setattr(
        "sharpmod.viz.SPCWindow.apply_preferences_to_window",
        lambda target, changed: calls.append((target, changed)),
    )
    controller.config_changed.emit(config)
    assert len(calls) == 1

    win.deleteLater()
    QtCore.QCoreApplication.sendPostedEvents(
        None, QtCore.QEvent.DeferredDelete
    )
    qt_app.processEvents()
    controller.config_changed.emit(config)

    assert len(calls) == 1
    controller.deleteLater()


def _renderer_surfaces(sw):
    """Return every sounding surface that owns a renderer palette."""
    candidates = {
        "spc_widget": sw,
        "skew_t": sw.sound,
        "hodograph": sw.hodo,
        "storm_slinky": sw.storm_slinky,
        "temperature_advection": sw.inferred_temp_advection,
        "wind_speed": sw.speed_vs_height,
        "storm_relative_winds": sw.srwinds_vs_height,
        "theta_e": sw.thetae_vs_pressure,
        "watch_type": sw.watch_type,
        "convective_table": sw.convective,
        "kinematic_table": sw.kinematic,
        "index_board": sw.index_board,
        "streamwiseness": sw.streamwiseness,
    }
    candidates.update({
        f"inset:{name}": widget
        for name, widget in sw.insets.items()
    })

    # Active left/right insets and streamwiseness also appear in ``insets``.
    # De-duplicate by identity while keeping a useful failure label.
    surfaces = {}
    seen = set()
    for name, widget in candidates.items():
        if widget is None or id(widget) in seen:
            continue
        seen.add(id(widget))
        surfaces[name] = widget
    return surfaces


def _surface_colors(widget):
    for bg_attr, fg_attr in (("bg_color", "fg_color"), ("bg", "fg")):
        if hasattr(widget, bg_attr) and hasattr(widget, fg_attr):
            return (
                QtGui.QColor(getattr(widget, bg_attr)).name().lower(),
                QtGui.QColor(getattr(widget, fg_attr)).name().lower(),
            )
    raise AssertionError(
        f"{type(widget).__module__}.{type(widget).__name__} has no palette pair")


def _assert_surface_palette(sw, *, bg, fg):
    actual = {
        name: _surface_colors(widget)
        for name, widget in _renderer_surfaces(sw).items()
    }
    expected = (bg.lower(), fg.lower())
    mismatches = {
        name: colors for name, colors in actual.items() if colors != expected
    }
    assert not mismatches, (
        f"renderer surfaces did not receive {expected}: {mismatches}")


def _image_luminance_fractions(widget):
    """Return dark/bright pixel fractions without platform-fragile goldens."""
    image = render_mod.grab_widget_pixmap(widget).toImage().convertToFormat(
        QtGui.QImage.Format.Format_RGB32)
    assert not image.isNull()
    assert image.width() > 1000
    assert image.height() > 700

    raw = np.frombuffer(image.bits(), dtype=np.uint8,
                        count=image.sizeInBytes())
    rows = raw.reshape(image.height(), image.bytesPerLine())
    bgra = rows[:, :image.width() * 4].reshape(
        image.height(), image.width(), 4)
    blue = bgra[..., 0].astype(np.float32)
    green = bgra[..., 1].astype(np.float32)
    red = bgra[..., 2].astype(np.float32)
    luminance = 0.0722 * blue + 0.7152 * green + 0.2126 * red
    return float(np.mean(luminance < 32)), float(np.mean(luminance > 223))


class _RecordingPainter:
    """Minimal QPainter stand-in that records colors used by draw paths."""

    def __init__(self):
        self.pen_colors = []

    def setPen(self, pen):  # noqa: N802 - Qt painter contract
        self.pen_colors.append(QtGui.QColor(pen.color()).name().lower())

    def __getattr__(self, _name):
        return lambda *_args, **_kwargs: None


def _reachable_patch_colors(sw):
    painters = {
        "corfidi": _RecordingPainter(),
        "hodo_0500": _RecordingPainter(),
        "speed_0500": _RecordingPainter(),
        "mpl": _RecordingPainter(),
        "tornado": _RecordingPainter(),
        "stp_stats": _RecordingPainter(),
    }
    sw.hodo.drawCorfidi(painters["corfidi"])
    sw.hodo.draw_hodo(
        painters["hodo_0500"], sw.hodo.prof, sw.hodo.colors)
    sw.speed_vs_height.draw_profile(painters["speed_0500"])
    sw.sound.draw_parcel_levels(painters["mpl"])
    sw.insets["COND STP"].draw_frame(painters["tornado"])
    sw.insets["STP STATS"].draw_frame(painters["stp_stats"])
    return {name: painter.pen_colors for name, painter in painters.items()}


def test_full_mounted_canvas_switches_dominant_luminance_with_theme(
        qt_app, mounted_sounding):
    win, controller, config = mounted_sounding

    _apply_style(qt_app, controller, config, "standard")
    dark, bright = _image_luminance_fractions(win.spc_widget)
    assert dark > 0.70
    assert bright < 0.15

    _apply_style(qt_app, controller, config, "inverted")
    dark, bright = _image_luminance_fractions(win.spc_widget)
    assert bright > 0.70
    assert dark < 0.15


def test_headless_build_config_preserves_selected_inverted_alert_colors(
        tmp_path):
    config_path = tmp_path / "sharpmod_render.ini"
    seeded = Config(str(config_path))
    PrefDialog.initConfig(seeded)
    seeded["preferences", "color_style"] = "inverted"
    seeded.toFile()

    config = render_mod.build_config(str(tmp_path))

    expected = _color_style_preferences("inverted")
    assert config["preferences", "color_style"] == "inverted"
    for key in (
            "bg_color", "fg_color", "temp_color", "dewp_color",
            "alert_l1_color", "alert_l2_color"):
        assert config["preferences", key].lower() == expected[key].lower()


def test_light_semantic_palette_is_complete_and_readable():
    expected_roles = {
        "neutral", "header", "rule", "cyan", "magenta", "red", "yellow",
        "green", "orange", "blue", "amber_l1", "amber_l2", "profile",
        "cyclonic", "anticyclonic", "border", "grid", "marker_gray",
        "marker_orange", "marker_yellow", "corfidi", "mpl", "hodo_0500",
        "tornado_ef1", "tornado_ef2", "tornado_ef3", "tornado_ef4",
        "conditional_grid",
    }
    palette = colors.semantic_palette("#ffffff", "#000000")

    assert set(palette) == expected_roles
    failures = {
        role: (color, colors.contrast_ratio(color, "#ffffff"))
        for role, color in palette.items()
        if colors.contrast_ratio(color, "#ffffff") < 4.5
    }
    assert not failures, f"low-contrast light-theme roles: {failures}"
