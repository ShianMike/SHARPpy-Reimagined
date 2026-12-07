# Rust-primary backend

## Backend selection

Set `SHARPMOD_BACKEND` before starting Python. Use `auto` for the default
selection and diagnostic fallback, `python` to use the reference scientific
implementation, and `rust` to require the native extension. Migrated weather,
map, and IGRA operations require the native extension in all three modes.
The [selector](../sharpmod/backends/selector.py) checks the package and API
versions and reports the reason for a fallback. From the active environment:

```powershell
python -c "from sharpmod.backends import backend_info; print(backend_info())"
```

## Build the local Rust extension

Start from the [source setup](../README.md#run-v3-from-source). Build with the
stable Rust toolchain. Check the [crate manifest](../rust/sharpmod-rs/Cargo.toml)
for the minimum supported version. Windows builds require the MSVC C++ linker.

```powershell
.\.gribenv\Scripts\Activate.ps1
python -m pip install -e ".[dev,rust-build]"
sharpmod-rust-sync
sharpmod-rust-sync --check
```

Run `sharpmod-rust-sync --force` after editing native source at the same package
version. Use `--check` to verify the installed backend without rebuilding.
For development from the crate directory, `maturin develop --release --locked`
installs the extension into the active Python environment.

The desktop bundles the extension. Source and Python package installs use a
separately built native extension. The [Rust workflow](../.github/workflows/rust.yml)
defines the CPython and platform wheel matrix. Match the wheel to the
interpreter, platform, and installed sharpmod version.

## Tests and checks

Run Cargo checks in the crate and compare the two backends through the
installed Python adapters. The [Rust workflow](../.github/workflows/rust.yml)
owns the CI test selection and NumPy coverage.

```powershell
cargo test --manifest-path rust/sharpmod-rs/Cargo.toml --locked
$env:SHARPMOD_BACKEND = "rust"
python -m pytest sharpmod/tests -k "backend or rust"
```

## Opt-in GRIB and transport checks

The transport benchmark uses bundled frames. Run it in release mode on an
idle machine. Set `SHARPPY_SHRF_ITERS` to change the sample count.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked --release --test shrf_performance -- --ignored --nocapture --test-threads=1
```

The [IFS 9 km regression](../rust/sharpmod-rs/tests/ecmwf_9km.rs) uses a saved
Open Data 2026-11-05 00Z F012 indexed GRIB subset. Use the pressure fields
(gh, t, u, v, r, w, vo), the F012 surface companion, and F000 terrain from the
same run. Reference SHA-256:
`f77fa5f1de818905fa17833b2432739a98151af4f6b9b7541dd1f2401039cdbf`.

```powershell
$env:SHARPMOD_ECMWF_9KM_FIXTURE = 'C:\path\to\ecmwf-ifs-9km-2026110500-f012-verified-surface.grib2'
$env:SHARPMOD_ECCODES_LIBRARY = 'C:\path\to\eccodes.dll'
cargo test --manifest-path rust/sharpmod-rs/Cargo.toml --locked --release --test ecmwf_9km -- --ignored --nocapture
```

Use the corresponding ecCodes library path on Linux. Keep complete-operation
measurements and backend-equivalence results together when tuning native code.
See the [benchmark guide](../benchmarks/README.md) for inputs and prior results.
