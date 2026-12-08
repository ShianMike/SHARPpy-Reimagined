"""Packaging and CI contracts for the optional native backend."""

from __future__ import annotations

import ast
from email.parser import BytesParser
from email.policy import default
import os
from pathlib import Path
import re
import tomllib
from zipfile import ZipFile

from packaging.version import Version
import pytest


ROOT = Path(__file__).resolve().parents[2]
RUST_ROOT = ROOT / "rust" / "sharpmod-rs"


def _python_source_version() -> str:
    tree = ast.parse(
        (ROOT / "sharpmod" / "_version.py").read_text(encoding="utf-8")
    )
    for node in tree.body:
        if isinstance(node, ast.Assign):
            if any(
                isinstance(target, ast.Name) and target.id == "__version__"
                for target in node.targets
            ):
                value = ast.literal_eval(node.value)
                assert isinstance(value, str)
                return value
    raise AssertionError("sharpmod/_version.py does not define __version__")


def _load_workflow(name: str) -> dict:
    yaml = pytest.importorskip(
        "yaml", reason="PyYAML is required only for workflow structure checks"
    )
    # BaseLoader keeps the YAML 1.1 word ``on`` as a string instead of
    # interpreting it as a boolean, while still exercising a real YAML parser.
    workflow = yaml.load(
        (ROOT / ".github" / "workflows" / name).read_text(encoding="utf-8"),
        Loader=yaml.BaseLoader,
    )
    assert isinstance(workflow, dict)
    return workflow


def _wheel_candidates() -> list[Path]:
    override = os.environ.get("SHARPMOD_RS_WHEEL")
    if override:
        path = Path(override)
        return sorted(path.glob("*.whl")) if path.is_dir() else [path]
    return sorted((RUST_ROOT / "dist").glob("*.whl"))


def test_native_source_versions_and_numpy_dependency_match():
    python_version = _python_source_version()
    cargo = tomllib.loads((RUST_ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    maturin = tomllib.loads(
        (RUST_ROOT / "pyproject.toml").read_text(encoding="utf-8")
    )
    lock = tomllib.loads(
        (RUST_ROOT / "Cargo.lock").read_text(encoding="utf-8")
    )
    lock_packages = [
        package for package in lock["package"]
        if package.get("name") == "sharpmod-rs"
    ]

    assert cargo["package"]["version"] == python_version
    assert cargo["package"]["rust-version"] == "1.88"
    assert cargo["dependencies"]["libloading"] == "0.9"
    assert maturin["project"]["version"] == python_version
    assert len(lock_packages) == 1
    assert lock_packages[0]["version"] == python_version
    assert maturin["project"]["dependencies"] == ["numpy>=1.24,<3"]


def test_native_wheel_metadata_declares_compatible_numpy():
    wheels = _wheel_candidates()
    if not wheels:
        pytest.skip("no native wheel has been built for metadata inspection")

    expected_version = _python_source_version()
    for wheel in wheels:
        assert wheel.is_file(), f"native wheel does not exist: {wheel}"
        with ZipFile(wheel) as archive:
            metadata_paths = [
                name for name in archive.namelist()
                if name.endswith(".dist-info/METADATA")
            ]
            assert len(metadata_paths) == 1, (wheel, metadata_paths)
            metadata = BytesParser(policy=default).parsebytes(
                archive.read(metadata_paths[0])
            )

        assert metadata["Name"] == "sharpmod-rs"
        # Compared as parsed versions, not strings. A build backend writes the
        # PEP 440 *normalized* form into wheel metadata, so a pre-release such
        # as ``1.0.0-beta1`` is recorded as ``1.0.0b1``; string equality only
        # ever held while the version had no pre-release segment.
        assert Version(metadata["Version"]) == Version(expected_version)
        requirements = metadata.get_all("Requires-Dist", [])
        numpy_requirements = [
            requirement for requirement in requirements
            if re.match(r"(?i)^numpy(?=[<>=!~\s(;]|$)", requirement)
        ]
        assert len(numpy_requirements) == 1, (wheel, requirements)
        normalized = numpy_requirements[0].replace(" ", "")
        assert ">=1.24" in normalized, normalized
        assert "<3" in normalized, normalized


def test_release_write_permission_is_isolated_and_actions_are_immutable():
    workflow = _load_workflow("release.yml")
    assert workflow["permissions"] == {"contents": "read"}
    writers = {
        (job_name, permission)
        for job_name, job in workflow["jobs"].items()
        for permission, value in job.get("permissions", {}).items()
        if value == "write"
    }
    assert writers == {
        ("publish", "contents"),
        ("publish", "attestations"),
        ("publish", "id-token"),
    }

    action_ref = re.compile(r"^[^@]+@[0-9a-f]{40}$")
    for job in workflow["jobs"].values():
        for step in job.get("steps", []):
            uses = step.get("uses")
            if uses is not None:
                assert action_ref.fullmatch(uses), uses
