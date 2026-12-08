# Windows release builds

The release workflow resolves one immutable source commit and builds the
Windows and Linux downloads in parallel. Publishing requires successful
main checks for that commit and verified package downloads.

## Cache ownership and invalidation

| Cache owner | Stored inputs | Identity and restore behavior |
|---|---|---|
| setup-python | pip download cache | Windows architecture, exact Python version, root `pyproject.toml` and `constraints/release.txt`. Native package version changes do not create another pip cache. Every run installs the constrained package, compatibility-patched SHARPpy and native wheel, then runs `pip check`. |
| Cargo downloads | Registry index, compressed `.crate` archives and Git database | OS, architecture and both Windows build lockfiles. Partial restores may supply downloaded packages, which Cargo validates against the current lockfile. Unpacked registry sources are regenerated rather than archived alongside their compressed copies. |
| Scientific release dependencies | `rust/sharpmod-rs/target/release/{.fingerprint,build,deps}` | OS, architecture, actual pinned rustc identity (currently 1.88.0), CPython 3.13.16/cp313, release/default features, thin LTO, one codegen unit, lockfile and first-party manifests. Partial restores stay inside this compiler/ABI/profile namespace; Cargo checks dependency fingerprints against current inputs. |
| Desktop release dependencies | `src-tauri/target/release/{.fingerprint,build,deps}` | OS, architecture, exact pinned rustc version, release/default features, lockfile and first-party manifests. Partial restores stay inside this compiler/profile namespace and are rebuilt through Cargo. |
| setup-node | npm download cache | OS, architecture, package manager and `frontend/package-lock.json`. Node remains pinned and `npm ci` still runs; `node_modules` is not restored as an installed environment. |

Before successful post-job cache saves, the workflow removes artifacts owned
by `sharpmod-rs`, `sharpmod-weather` and `sharppy-reimagined` from the relevant
targets that will be saved. Exact hits are immutable and are not uploaded
again, so their final cleanup is skipped. Every runner compiles both scientific
first-party crates and the desktop application from the checked-out source.
Cached wheels and final
executables cannot substitute for these builds. A missing cache follows the
ordinary full build path. A broken dependency or artifact must still fail the
build or its existing verification gate.

Cache paths exclude installed Python environments, frontend installations,
release staging, signed outputs and secrets. Download archives have one owner
instead of being duplicated in both compilation caches. Compiled entries are
limited to dependency targets within a toolchain/profile namespace; GitHub's
repository cache quota and eviction policy bound retained history. A lockfile
change can add dependency versions to a partial restore, so monitor compressed
entry size when reviewing dependency updates. Bump the cache namespace when
changing toolchain policy, ABI, release features, LTO, codegen units, target
architecture or cache contents.

## Frozen scientific backend

Keep the default one-folder layout and the CPython 3.13.16 Windows x64 ABI.
The packaging specification recursively collects the app, SHARPpy decoders
and dynamically loaded provider modules. MetPy, Pint, numcodecs, pyproj,
netCDF4 and cftime use their maintained PyInstaller hooks and ordinary import
analysis, with installed distribution metadata retained for licensing and
runtime discovery. Dependency test trees and bytecode cache directories are
excluded from recursive collection. netCDF4's HDF5 compression-plugin DLLs are
collected explicitly in addition to the hook's external delvewheel libraries.

The spec explicitly includes `__main__` in Analysis exclusions. PyInstaller
already excludes that module while building its graph; declaring it before
Analysis prevents an in-place exclusion-list change from invalidating the next
warm analysis. This does not exclude the launcher script or alter its runtime
`__main__` behavior.

Do not assume a local warm analysis cache is portable to a fresh runner.
Analysis TOCs contain absolute paths and track input modification times;
fresh dependency installations can invalidate them even with identical package
versions. The workflow deliberately does not cache entire freezer work trees
or installed environments.

Official release mode still requires external, matching wheel metadata,
the native Rust extension, PSF/OpenSSL license files and the hermetic Windows
DLL search path. The workflow obtains the OpenSSL license from the pinned
CPython dependency source. A missing license remains a build error.

## Verification

The Windows release job builds the updater-signed NSIS installer and portable
ZIP. It verifies the installer signature against the updater manifest using the
release-mode Tauri updater, then clean-installs the EXE and extracts the ZIP.
Each runs the bundled sample through the real Winter renderer to check the
scientific backend and QtSvg. The final publication job computes checksums and
attests the packaged assets.

Dependency installation runs before the Tauri build receives its updater key.
The build packages the pinned Python/TLS runtime and validates wheel metadata
before freezing. Failure reports attach to the Windows job.

For installer changes, dispatch **Release** with `verify_windows_upgrade`
enabled and `publish_release` off. The candidate run checks an in-place upgrade
from the previous stable installer, stale runtime cleanup, and saved files.

## Release #72 / #73 regression

The GitHub jobs API and timestamped logs identify #72 as run `42190371418`
(v3.5.4, `84056a2634ae53028b931c8728a8a7e8b97bc07c`) and #73 as run
`42338901605` (v3.5.5, `bbdcb8414feb9bde89bcdefdf8cb05a3f3ac2a9e`).
The end-to-end increase is 301 seconds; 298 are in the Windows job.

| Measured interval | #72 | #73 | Delta |
|---|---:|---:|---:|
| Complete workflow | 1,093 s | 1,394 s | +301 s |
| Windows job, including post-job hooks | 889 s | 1,187 s | +298 s |
| Desktop cache restore | 36 s, partial v1 hit | 1 s, v2 miss | -35 s |
| Frontend install plus desktop/installer build | 199 s | 457 s | +258 s |
| Scientific wheel build and install | 132 s | 166 s | +34 s |
| Node setup | 11 s | 29 s | +18 s |
| Final updater verification | 107 s | 98 s | -9 s |
| All Windows post-job hooks | 47 s | 60 s | +13 s |

The desktop Cargo log reports 1m40s versus 5m39s: #72 compiled the two
first-party crates using restored dependencies, while #73 compiled the Tauri
dependency graph after the path/namespace migration missed. NSIS itself took
62.64 versus 70.87 seconds. The three Rust cache saves in #73 took 19 seconds
combined; first-party post-build cleanup took one second. Neither accounts
for five minutes of regression. `npm ci` moved out of the desktop build step,
so compare its combined interval rather than adding its new step twice.

#73 also missed both new scientific/download caches. It is a cold-cache
measurement, not evidence of steady-state cache performance. Scientific source
and dependency inputs differ from #72, so its extra compilation time cannot
be assigned solely to caching. Cold PyInstaller collection/startup decreased
about five seconds, while graph analysis increased about ten; whole freezing
rose from 132 to 137 seconds. This does not establish a hosted freezer speedup.

For a hosted comparison of this correction, use the existing non-publishing
candidate path, twice without clearing caches:

```powershell
gh workflow run release.yml --repo ShianMike/SHARPpy-Reimagined `
  --ref '<branch-containing-the-corrected-workflow>' `
  -f tag=v3.5.5 -F publish_release=false
```

Run and inspect each candidate to completion before starting the next. The
existing tag pins the same v3.5.5 application source; the selected branch
supplies the workflow. Publication stays disabled, and the existing installed
upgrade baseline remains v3.5.4. Record run IDs, matched cache keys, all job
and step times, post-job compression/upload, and the full critical path.
Compare like cache states and retain the first candidate's startup cost.
Passing local checks or a warmed candidate alone does not prove a hosted
end-to-end improvement over the 1,093-second baseline.
