# Contributing

Thanks for helping improve SHARPpy Reimagined. This project is a Python
3.11–3.13 modernization of SHARPpy with a focus on reproducible sounding
rendering, decoder correctness, and weather-analysis tooling.

## Local Setup

```bash
python -m venv .venv
.venv\Scripts\activate
python -m pip install --upgrade pip
python -m pip install -e ".[dev,quality,era5,wrf,render]"
python scripts/install_sharppy_compat.py --sharppy-only
```

The compatibility installer verifies the pinned upstream SHARPpy wheel,
repairs only its obsolete NumPy dependency declaration, and finishes by
running `pip check`.

On Linux or macOS, activate the environment with:

```bash
source .venv/bin/activate
```

## Test Before Opening a PR

For the v3 React/Tauri interface, follow the
[frontend setup and checks](docs/frontend/ARCHITECTURE.md#run-test-and-build).
Use `npm run tauri -- dev` in `frontend/` for the current desktop.

Pull requests and pushes to `main` run the [science checks](.github/workflows/tests.yml)
and [frontend checks](.github/workflows/frontend.yml). Native and dependency
checks run within those jobs when their inputs change.

To review several PRs together, run `node scripts/pr-status.mjs 12 13 14`
from this checkout with the GitHub CLI signed in. Substitute up to 20 PR
numbers. One request returns a JSON line per PR with its head SHA, checks,
merge state and unresolved thread count. If `moreThreads` or `moreChecks`
is true, open the PR for the rest. A null status means no checks were found.
This is a snapshot. Verify the exact commit and required checks before merging.

For a full local offline Python run with the Rust extension installed:

```powershell
$env:QT_QPA_PLATFORM = 'offscreen'
$env:SHARPMOD_BACKEND = 'rust'
$env:SHARPMOD_HYPOTHESIS_PROFILE = 'fast'
python -m pytest -q -m 'not live_provider' -n 4 --dist=loadgroup
```

Run the opt-in public-provider checks from GitHub Actions by dispatching
**Tests** with `live_providers` enabled, or set
`SHARPMOD_RUN_LIVE_PROVIDER_TESTS=1` and run `python -m pytest -m live_provider`.

The [release workflow](.github/workflows/release.yml) checks the tag and package
versions, requires green main checks for publication, and smoke-tests the
installed Windows and Linux downloads. See the [Windows release build guide](docs/WINDOWS_RELEASE_BUILD.md)
for signing and packaging.

## Project Conventions

- Use the [architecture guide](docs/frontend/ARCHITECTURE.md) to find the
  frontend, bridge and scientific modules. The legacy Qt GUI remains in the
  [v2.0.0 Legacy release](https://github.com/ShianMike/SHARPpy-Reimagined/releases/tag/v2.0.0).
- Keep the `sharpmod` import/package name stable.
- Prefer package-relative resource access through `importlib.resources`.
- Keep optional data-source dependencies behind extras and lazy imports.
- Add regression tests for decoder, derived-parameter, and renderer behavior.
- Keep example data small enough for GitHub.

### A regression test has to fail on the old behavior

A test that passes both before and after a fix documents the fix; it does not
protect it. Before opening a PR that repairs a defect, put the original code
back and confirm the new test actually fails, then say so in the PR. Where the
defect was a wrong quantity rather than an exception, assert the magnitude —
a projection bug that drew a model boundary 118 px from the truth is guarded by
a test that fails if the error exceeds a pixel, and by a second one that
asserts the discarded approach is off by more than fifty. Either alone would let
someone restore the shortcut with a green suite.

### Defects in dependencies

When the bug is upstream, fix it upstream. Open the report and the pull request
against the project that owns the code, and reference both from ours.

Where waiting for a release would leave the symptom in front of users, a local
repair belongs at the dependency boundary and must meet these requirements.

- **Name the upstream report and fix** as module constants, so the reason a
  patch exists is discoverable from the patch.
- **Stand down automatically.** Detect a marker that only the fixed version
  carries and decline to patch when it is present, so upgrading the dependency
  is what retires the workaround rather than somebody remembering to delete it.
- **Apply at one chokepoint**, never at import of the patch module, so nothing
  is altered for code that does not go through us.
- **Degrade, do not guess.** A patch may make a failure recoverable; it must not
  invent data or change a scientific result.
- **Test it against the real dependency**, including that it declines when the
  marker is present, and state in the PR which parts of the upstream defect the
  local repair does *not* cover.

Do not vendor or fork a dependency to carry a fix, and do not pin a project to
an unreleased commit.

### Documentation that states facts

`installation.txt` mirrors `pyproject.toml`, and `pyproject.toml` is
authoritative. A change to dependencies, extras, or `[project.scripts]` is not
finished until the requirement summary, the extras section, the per-task table,
and the console-command list in `installation.txt` agree with it. The same goes
for anything here that names a lane, a script, or a flag: check it still exists
before shipping the sentence that promises it.
