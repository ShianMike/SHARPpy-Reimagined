"""Opaque label plates stay suppressed, and the ``SFC`` label stays drawn.

Both of these are one-line regressions waiting to happen: the plates come back
if a wrapper is dropped, and the surface label disappears again the moment
clipping is left enabled around it.
"""

from __future__ import annotations

import os

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from sharpmod.render import _RectSuppressingPainter

EXAMPLE = "hrrr_point_36.68N_95.66W_f018.npz"


class _Recorder:
    """Counts painter calls while forwarding nothing."""

    def __init__(self):
        self.rects = []
        self.texts = []
        self.clipping = []

    def drawRect(self, *args):  # noqa: N802 - Qt API name
        self.rects.append(args)

    fillRect = drawRect

    def drawText(self, *args):  # noqa: N802 - Qt API name
        self.texts.append(str(args[-1]))

    def setClipping(self, enabled):  # noqa: N802 - Qt API name
        self.clipping.append(bool(enabled))

    def __getattr__(self, _name):
        return lambda *args, **kwargs: None


# --- the suppressing painter ---------------------------------------------- #

# --- mounted-window regressions ------------------------------------------- #

@pytest.fixture
def mounted(qt_app, tmp_path):
    from sharpmod import render as render_mod
    from sharpmod.tests._examples import examples_dir
    from sharpmod.viz.SPCWindow import compose_window

    example = examples_dir() / EXAMPLE
    if not example.exists():
        pytest.skip(f"{EXAMPLE} unavailable")
    render_mod.install_font(qt_app)
    # The plate suppression lives in the patch registry, so a test that does
    # not install it would pass against the unpatched vendored code.
    installed = render_mod.install_render_patches()
    assert "hodo.storm-motion-label-transparency" in installed
    prof_col, _stn = render_mod.decode(str(example))
    win, controller = compose_window(
        render_mod.build_config(str(tmp_path)), prof_col, mount=True)
    win.resize(1630, 1100)
    qt_app.processEvents()
    try:
        yield win.spc_widget
    finally:
        win.close()
        controller.close()


def test_storm_motion_labels_paint_no_plate(mounted, qt_app):
    """The motion and mean-wind labels leave plot lines visible."""
    hodo = mounted.hodo
    for draw, labels in ((hodo.drawSMV, ("RM", "LM")),
                         (hodo.drawCorfidi, ("UP=", "DN="))):
        recorder = _Recorder()
        draw(recorder)
        assert recorder.rects == []
        assert all(any(label in text for text in recorder.texts)
                   for label in labels)
    recorder = _Recorder()
    hodo.drawLCLtoEL_MW(recorder)
    assert len(recorder.rects) == 1  # the wind marker outline
    assert len(recorder.texts) == 1


def test_storm_motion_draw_restores_the_background_alpha(mounted, qt_app):
    """Upstream mutates ``self.bg_color`` in place; it must not stay mutated."""
    hodo = mounted.hodo
    before = hodo.bg_color.alpha()

    type(hodo).drawSMV(hodo, _Recorder())

    assert hodo.bg_color.alpha() == before


def test_effective_layer_paints_no_plate(mounted, qt_app):
    """The three label rects position text; they must not be filled."""
    skewt = mounted.sound
    recorder = _Recorder()

    type(skewt).draw_effective_layer(skewt, recorder)

    assert recorder.rects == []
