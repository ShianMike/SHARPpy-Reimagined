"""Windows release packaging must be version-consistent and unambiguous."""

from __future__ import annotations

import importlib.util
import os
from pathlib import Path
import sys

import pytest

from sharpmod._version import __version__ as package_version


ROOT = Path(__file__).resolve().parents[2]
CONTRACT_PATH = ROOT / "packaging" / "release_contract.py"


def _load_contract():
    spec = importlib.util.spec_from_file_location(
        "_sharpmod_release_contract_tests", CONTRACT_PATH
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


CONTRACT = _load_contract()


class _FakeDistribution:
    def __init__(self, version: str, metadata_path: Path):
        self.version = version
        self.metadata = {"Name": "sharpmod", "Version": version}
        self._path = metadata_path


def _version_root(tmp_path: Path, version: str = "0.8.1") -> Path:
    root = tmp_path / "repo"
    package = root / "sharpmod"
    package.mkdir(parents=True)
    (package / "_version.py").write_text(
        f'__version__ = "{version}"\n', encoding="utf-8"
    )
    return root


def _workflow_path() -> Path:
    return ROOT / ".github" / "workflows" / "release.yml"


def _workflow_text() -> str:
    """The workflow as raw text, for asserting that something is absent.

    Parsed structure is the right tool for checking a step's shape, but a token
    can hide in a script body, an env block, or a comment -- so absence is
    checked against the file itself.
    """
    return _workflow_path().read_text(encoding="utf-8")


def _workflow() -> dict:
    yaml = pytest.importorskip(
        "yaml", reason="PyYAML is required only for workflow structure checks"
    )
    return yaml.load(_workflow_text(), Loader=yaml.BaseLoader)


def test_release_contract_reads_source_and_maps_pe_version():
    version = CONTRACT.read_source_version(ROOT)

    assert version == package_version
    assert CONTRACT.pe_version_tuple("0.8.1") == (0, 8, 1, 0)
    assert CONTRACT.pe_version_tuple("12.34.56.7rc1") == (12, 34, 56, 7)
    with pytest.raises(CONTRACT.ReleaseContractError, match="MAJOR.MINOR.PATCH"):
        CONTRACT.pe_version_tuple("1.2")
    assert CONTRACT.is_sharpmod_metadata_destination("sharpmod-0.8.1.dist-info")
    assert CONTRACT.is_sharpmod_metadata_destination("sharpmod.egg-info")
    assert not CONTRACT.is_sharpmod_metadata_destination("sharpmod_rs-0.8.1.dist-info")


def test_release_contract_rejects_mismatched_installed_metadata(tmp_path, monkeypatch):
    root = _version_root(tmp_path)
    metadata_path = tmp_path / "site" / "sharpmod-0.7.9.dist-info"
    metadata_path.mkdir(parents=True)
    distribution = _FakeDistribution("0.7.9", metadata_path)
    monkeypatch.setattr(
        CONTRACT.importlib_metadata,
        "distribution",
        lambda _name: distribution,
    )

    with pytest.raises(CONTRACT.ReleaseContractError, match="versions do not match"):
        CONTRACT.validate_installed_sharpmod(root)


def test_release_contract_accepts_normalized_prerelease_metadata(
    tmp_path, monkeypatch
):
    root = _version_root(tmp_path, "1.0.0-beta1")
    metadata_path = tmp_path / "site" / "sharpmod-1.0.0b1.dist-info"
    metadata_path.mkdir(parents=True)
    distribution = _FakeDistribution("1.0.0b1", metadata_path)
    monkeypatch.setattr(
        CONTRACT.importlib_metadata,
        "distribution",
        lambda _name: distribution,
    )

    report = CONTRACT.validate_installed_sharpmod(root)

    assert report["source_version"] == "1.0.0-beta1"
    assert report["installed_version"] == "1.0.0b1"


def test_official_contract_requires_external_wheel_metadata(tmp_path, monkeypatch):
    root = _version_root(tmp_path)
    in_tree = root / "sharpmod-0.8.1.dist-info"
    in_tree.mkdir()
    distribution = _FakeDistribution("0.8.1", in_tree)
    monkeypatch.setattr(
        CONTRACT.importlib_metadata,
        "distribution",
        lambda _name: distribution,
    )
    with pytest.raises(CONTRACT.ReleaseContractError, match="outside"):
        CONTRACT.validate_installed_sharpmod(
            root,
            require_dist_info=True,
            require_external_metadata=True,
        )

    external_egg = tmp_path / "site" / "sharpmod.egg-info"
    external_egg.mkdir(parents=True)
    distribution._path = external_egg
    with pytest.raises(CONTRACT.ReleaseContractError, match="wheel-style"):
        CONTRACT.validate_installed_sharpmod(root, require_dist_info=True)

    external_dist = tmp_path / "site" / "sharpmod-0.8.1.dist-info"
    external_dist.mkdir()
    distribution._path = external_dist
    report = CONTRACT.validate_installed_sharpmod(
        root,
        require_dist_info=True,
        require_external_metadata=True,
    )
    assert report["source_version"] == "0.8.1"
    assert report["metadata_format"] == "dist-info"
    assert report["metadata_path"] == str(external_dist.resolve())


def test_official_windows_dll_path_excludes_unrelated_host_tools(tmp_path):
    prefix = tmp_path / "venv"
    base = tmp_path / "python"
    windows = tmp_path / "Windows"
    rogue_icu = tmp_path / "host-tools" / "poppler" / "bin"
    for directory in (
        prefix / "Scripts",
        prefix / "DLLs",
        base / "DLLs",
        windows / "System32",
        rogue_icu,
    ):
        directory.mkdir(parents=True)

    result = CONTRACT.build_windows_release_dll_path(
        os.pathsep.join((str(rogue_icu), str(prefix / "Scripts"))),
        python_prefix=prefix,
        base_prefix=base,
        python_executable=prefix / "Scripts" / "python.exe",
        system_root=windows,
    )
    entries = tuple(Path(value) for value in result.split(os.pathsep))

    assert rogue_icu.resolve() not in entries
    assert prefix.resolve() in entries
    assert (prefix / "DLLs").resolve() in entries
    assert base.resolve() in entries
    assert (base / "DLLs").resolve() in entries
    assert (windows / "System32").resolve() in entries
    assert len(entries) == len(set(entries))
