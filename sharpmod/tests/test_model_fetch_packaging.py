"""Frozen-app packaging contracts for live forecast-model support."""

import tomllib
import runpy
import sys
from types import SimpleNamespace
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]


@pytest.mark.parametrize("flag,module", [
    ("--desktop-bridge", "sharpmod.bridge.server"),
    ("--sounding-render-worker", "sharpmod.bridge.render_worker"),
])
def test_frozen_launcher_routes_desktop_workers(monkeypatch, flag, module):
    monkeypatch.setattr(sys, "argv", ["sharppy-backend.exe", flag])
    monkeypatch.setitem(sys.modules, module, SimpleNamespace(main=lambda: 17))
    launcher = runpy.run_path(str(ROOT / "packaging" / "sharpmod_backend_launcher.py"))
    assert launcher["_run"]() == 17


@pytest.mark.parametrize("args", [[], ["--unknown"], ["--desktop-bridge", "extra"]])
def test_frozen_backend_requires_a_worker_command(monkeypatch, capsys, args):
    monkeypatch.setattr(sys, "argv", ["sharppy-backend.exe", *args])
    launcher = runpy.run_path(str(ROOT / "packaging/sharpmod_backend_launcher.py"))
    assert launcher["_run"]() == 2
    assert "started by the SHARPpy Reimagined desktop app" in capsys.readouterr().err


def test_supported_python_and_map_wrf_dependencies_are_bounded():
    with (ROOT / "pyproject.toml").open("rb") as stream:
        project = tomllib.load(stream)["project"]

    assert project["requires-python"] == ">=3.11,<3.14"
    assert project["license"] == "BSD-3-Clause"
    assert project["license-files"] == ["LICENSE", "NOTICE"]
    classifiers = set(project["classifiers"])
    for minor in ("3.11", "3.12", "3.13"):
        assert f"Programming Language :: Python :: {minor}" in classifiers
    assert {
        "Pillow>=13.1.0,<14",
        "netCDF4>=1.7,<2.0",
        "pyproj>=3.5,<4.0",
    } <= set(project["dependencies"])
    assert project["optional-dependencies"]["wrf"] == [
        "xarray>=2024.7,<2027.0",
    ]
