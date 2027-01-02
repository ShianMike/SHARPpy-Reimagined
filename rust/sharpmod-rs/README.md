# sharpmod-rs

`sharpmod-rs` is the supported primary numerical and direct pressure-level GRIB
point-decoding backend for
[SHARPpy Reimagined](https://github.com/ShianMike/SHARPpy-Reimagined). Official
Windows binaries bundle it, and the application's default `auto` mode uses
it after validating the versioned backend contract. It uses PyO3,
NumPy-compatible array views, a coarse-grained profile-kinematics workspace,
an SB/MU/ML parcel workspace, a traced five-parcel convective workspace,
explicit user-parcel ascents, DCAPE, memory-mapped GRIB input, and ecCodes to
minimize allocations and Python/Rust boundary crossings. The independently
optimized Python implementation remains the portable fallback.

The shared `../weather-core` crate owns velocity directory fetching, radar site
data, NWS warning/watch downloads and polygon processing, and IEM storm-report
downloads and CSV parsing. It also owns NWS surface-station discovery, concurrent
observation fetching, unit conversion, parsing and time matching. Native map modules extract/project contour segments
and sample, rotate and pack wind barbs. Their Python adapters wire the existing
calls to Rust; the replaced Python implementations are removed. Storm-report
objects, filtering and memory/disk caching keep their existing Python owner.
Surface station/observation objects, presentation and exports also retain their
existing interfaces; only selected observations are restored after a native fetch.
The radar sampler processes the shared Level II/III radial-to-pixel loop in
Rust, retaining WGS84 projection, native gate codes, palettes and PNG calibration.
Forecast-map inventory and byte-range HTTP downloads also run in the shared
Rust core, retaining pooled connections, retries, per-read timeouts, budgets and
cancellation. Existing range scheduling, decoding and field caches keep their
current owners.
GOES listing/image downloads share that client and retain bounded response bodies,
caller-supplied openers and cancellation. Listing XML, scan selection, NetCDF
decoding and image projection retain their existing provider. ECMWF JSON-line
inventories for both regular-grid and 9 km fields are parsed in Rust, retaining
record addresses, shared field names, pressure levels and accumulation intervals;
the Python adapter restores the public inventory rows.
IEM RAOB catalogue/profile requests also use the shared client, keeping one
attempt per request, the 8 MiB limit and existing provider errors. Rust assembles
the six numeric columns; standard JSON object decoding, exact station/time
selection and profile provenance keep their existing interfaces.
Ensemble member acquisition shares a four-worker Rust pool across requests,
overlapping independent GEFS/CFS transfers while restoring results and failure
ledgers in requested order. Started workers finish before their temporary
directory is removed; fatal errors retain the first failing requested member's
precedence. Existing extraction, direct decoding and collection interfaces are
called at the compatibility boundary. Explicit xarray decoding stays serial.
Sounding locators project boundary points and construct their Qt paths in Rust.
A module-owned cache retains up to 32 immutable path groups and 262,144 vertices,
keyed by linework, map bounds, pixel geometry and Qt path type. Painting retains
the original path order, clipping and cosmetic pens; Qt objects stay under the
interpreter and are never shared through a global native cache.
Height-stack interpolation for terrain-relative lapse-rate and low-level shear
maps also runs in Rust, preserving source rounding and missing brackets
with bounded, owned batches instead of full-grid interpolation temporaries.
Maximum parcel levels for accelerated sounding displays reuse the native lift
and pressure interpolation routines, retaining reported-level energy integration
and the existing 1 hPa refinement before restoring public SHARPpy parcel fields.
Convective-temperature searches reuse prepared interpolation fields and native
thermodynamics, preserving the stripped CAPE/CIN routine's reported levels and
fractional final layer. The default 100 hPa mean mixing ratio is shared with the
displayed profile value. Display K/total-totals indices, precipitable water,
pressure-weighted humidity, maximum temperature, lapse rates and inferred
temperature advection also run natively with the pinned SHARPpy sampling and
conversion constants. TEI, ESP, WNDG, significant-severe, SHIP and the complete
MMP predictor retain their original ingredients and missing-value conventions.
Explicitly replaced public MMP scalar adapters remain usable at the boundary.
Display wind layers prepare owned interpolation series once and share each
one-hPa pressure-weighted mean between the right and left storm-relative winds.
Endpoint shears and fixed-height wind values use the same prepared series.
The compatibility boundary retains the reference Bunkers, SRH, Corfidi and
critical-angle calculations, public tuple/list shapes and missing-wind guards.
IGRA header scans, level parsing, humidity-derived dewpoints and pressure filtering
also run in Rust, borrowing immutable archive text while detached from Python.
Existing IGRA objects, timestamps, provenance and archive/cache ownership remain
at the compatibility boundary.
SARS analogue matching also uses native loops and parsed-table reuse, preserving
the pinned hail/supercell criteria, result order and public NumPy tuple shapes.
The accelerated profile supplies its existing inputs and SHIP calculation;
upstream scientific reference functions remain available for comparisons.
Source environments without the native operation keep the existing SHARPpy
SARS compatibility call.
Storm Slinky trajectories prepare their environmental, wind, height and parcel
interpolation series once in Rust, then integrate the existing 25-second steps
without Python calls. The profile and widget paths share this kernel, retaining
the 5 m/s nudge, knot conversion, endpoint tolerance, AGL coordinates and masks.
Nonconvergent traces stop after 4095 steps and remain unavailable. Source-only
environments keep the existing SHARPpy trajectory call.

Rust owns portable NPZ safety checks and NPZ/JSON publication transactions,
including cancellation, generation matching and rollback. Model/ERA5/WRF bridge
opens keep cache outputs under native ownership until registration succeeds.
WRF selects NetCDF point hyperslabs before NumPy materializes scientific data;
native code destaggers and transforms only those columns. GeoMet point fan-out
and Open-Meteo request orchestration/normalization retain their existing public
datasets and credential adapters. HRRR F000 Zarr metadata, bounded chunk jobs,
numeric sampling and normalization run in Rust with numcodecs as the compiled
decompressor. NOMADS and indexed GRIB transfers share native streaming, atomic
file publication and cancellation, including injected HTTP sessions.

The `nwp` module shares publication delays and archive boundaries between
the catalog, availability probes and automatic GRIB downloads. An explicit
run bypasses the publication estimate. The module uses
[oxidize-nwp](https://github.com/ShianMike/oxidize-nwp)
to resolve indexed forecast products and parse NOAA and ECMWF inventories.
It validates message bounds against the GRIB object, supplies inclusive byte
ranges to the existing transport and shares one availability deadline across
pressure, surface and terrain requests. Cargo pins the library to
[04af8e7](https://github.com/ShianMike/oxidize-nwp/commit/04af8e7cba3ccd1e7f87f8498fc94e998aac6ef3)
with default features disabled. The CLI is unnecessary. The NAM catalog
provides the final initialization for both grids. Historical CONUS HiResW
uses the NSSL member archive and has its own earlier cutoff.

Qt retains painting and its calibrated coordinate transforms. Rust assembles
edit targets, inspection records and original values, validates a complete edit
request before applying it, and copies each changed array once. The existing
Python facades preserve public interfaces, profile construction, capability
manifests and external file/credential adapters. Complex oracle-dependent
composites still retain the pinned scientific reference.
The native workspace kernels own their small
profile columns and release the GIL. Kinematics returns Bunkers motion plus all
requested surface layers in one call. Parcels returns the standard
surface-based, lowest-300-hPa most-unstable, and 100-hPa mixed-layer summaries
in one call. The extended API adds forecast and effective parcels, full plotting
traces, explicit user parcels, and DCAPE; the Python compatibility layer maps
those typed results back to SHARPpy's public objects and falls back to the
pinned oracle on failure. ECAPE also rechecks that oracle for its exact
upper-bound contract.

ECAPE's reference workspace now runs in Rust: MetPy-compatible liquid-water
thermodynamics, parcel ascent, LFC/EL selection, CAPE, NCAPE and Bunkers inflow
share one owned-buffer call that releases the GIL. It retains the distinct
MetPy 1.7.1 convention rather than substituting the SHARPpy parcel workspace.
The portable Python reference and exact SHARPpy upper bound remain available.
See [the measured migration report](../../docs/performance/ECAPE_RUST_MIGRATION.md)
for first-render, memory and numerical validation results.

The direct GRIB decoder also recognizes the HRRR surface pressure/terrain,
2-m temperature/dewpoint, and 10-m wind records. It removes every isobar below
the selected terrain and inserts that verified surface row before returning
the matrix.

Build it with Rust 1.89 or newer on the stable channel into the repository's
Python 3.11 development environment from the repository root:

```powershell
python -m pip install -e ".[dev,rust-build]"
Set-Location rust\sharpmod-rs
python -m maturin develop --release
Set-Location ..\..
```

Then verify the import:

```powershell
python -c "import sharpmod_rs; print(sharpmod_rs.__version__)"
```

Rust-only checks run with:

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo bench
```

Application code should import `sharpmod.backends`, not this module directly.
See `docs/RUST_BACKEND.md` in the repository for selection, fallback,
diagnostics, platform targets, equivalence tests, and limitations.

### NSSL MPAS forecast-hour check

The ignored F001 test decodes 43 fields each from MPAS-HTPO and MPAS-RN.
Set `SHARPMOD_MPAS_ECCODES` to the ecCodes shared library and choose one
source for the test.

- For local files, set `SHARPMOD_MPAS_SAMPLE_DIR` to the directory containing
  `HTPO-F001.grib2.gz` and `RN-F001.grib2.gz`. Missing files fail locally.
- For NOAA, set `SHARPMOD_MPAS_LIVE_RUN` to a published 00 or 12 UTC cycle
  listed for both models in the [NSSL archive for the run year](https://data.nssl.noaa.gov/thredds/catalog/FRDD/NSSL-MPAS/2026/catalog.html).
  The app's range reader fetches the two hourly members, about 170 MB total.

Example from the repository root in a fresh PowerShell session with the
Python and ecCodes libraries on `PATH` and the Windows GRIB environment installed.

```powershell
$env:SHARPMOD_MPAS_ECCODES = (Resolve-Path .gribenv\Lib\site-packages\eccodes\eccodes.dll).Path
$env:SHARPMOD_MPAS_LIVE_RUN = "2026-12-28T00:00:00Z"
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- --ignored --exact grib::nssl_mpas_grid::tests::nssl_mpas_f001_archive_fields --nocapture
```
