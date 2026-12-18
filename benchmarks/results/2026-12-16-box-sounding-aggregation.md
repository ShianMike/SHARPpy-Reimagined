# Benchmark: Box Sounding Spatial Grid Selection & Column Aggregation

Date: 2026-12-16
Branch: `perf/box-sounding-aggregation`
Base: `main` (`e898e95`)
Profile: `cargo test --locked --release --lib` (Windows x86_64, Rust 1.99.1)

## Bottlenecks Identified

1. **Spatial Cell Selection & Spherical Overlap (`rust/sharpmod-rs/src/box_soundings/{grid,geometry}.rs`)**:
   - `Grid::select` on Lambert Conformal grids (e.g. HRRR 3 km) called `Lambert::unproject` 33 times per candidate cell (`32` boundary subdivisions + `1` cell center, even for non-overlapping perimeter cells) without sharing identical edges or corners across adjacent cells, and `Bounds::overlap` performed 5–6 heap `Vec` allocations per candidate cell during 4-plane Sutherland-Hodgman clipping.
   - `Grid::select` on `RegularLatLon` grids (e.g. GFS 0.25°, ECMWF, ERA5) ran full polygon clipping and `spherical_area` on every axis-aligned latitude/longitude cell instead of analytic spherical rectangle intersection.
   - `spherical_area` invoked two `sin()` calls per polygon edge even on finely subdivided projected edges where `|dlat| <= 2e-3` rad.
2. **Log-Pressure Column Aggregation (`rust/sharpmod-rs/src/box_soundings/profile.rs`)**:
   - Across `M` descending common target pressures and `C` contributing native columns, `Column::at(pressure)` binary-searched `levels.partition_point(...)` from scratch on every `(pressure, column)` pair, recomputed `specific_humidity_from_dewpoint` (`exp()`) twice per pair for the bracketing levels, evaluated two `.ln()` calls per pair, and continued querying `column.vorticity_at(pressure)` on all upper-air levels even after `surface_vorticity` had already been resolved at the surface.

## Optimizations

- **Shared-Edge Lambert Selection, Analytic Lat/Lon Overlap & Zero-Allocation Clipping (`grid.rs`, `geometry.rs`)**:
  - Added an analytic spherical rectangle intersection path for `RegularLatLon` grids (`row_lat_factor = R^2 * (sin(hi_lat) - sin(lo_lat))` computed once per latitude row, with exact polygon fallback near the anti-meridian).
  - Shared unprojected 9-point horizontal and vertical edges and corners across adjacent Lambert cells across all scanning sign combinations (`i_negative`, `j_positive`), reducing boundary `unproject` calls from `32` to `~15` per cell and deferring center `unproject` until after positive overlap is confirmed.
  - Replaced the 5 heap `Vec` allocations in `Bounds::overlap` with stack ping-pong `[Coordinate; 64]` buffers (for `<= 32`-vertex cells) plus unwrapped bounding-box fast-reject (disjoint cells) and fast-accept (strictly interior cells skipping all 4 clipping passes), and added an `f64`-exact (`< 0.5 ULP`) 4th-order `sin(u)/u` evaluation in `spherical_area` for `|dlat| <= 2e-3` rad.
- **Prepared Column States & Monotonic Descending Cursors (`profile.rs`)**:
  - Precomputed above-common-surface level states (`specific_humidity_from_dewpoint`), `ln(p)`, and `ln(p_i / p_{i-1})` once per contributing column (reusing `level(0)` from validation), replaced per-query binary searches with an `O(1)` amortized monotonic descending cursor, hoisted `pressure.ln()` once per target pressure level, and skipped `vorticity_at` once `surface_vorticity` is resolved.

## Paired Alternating `--release` Benchmarks & Equivalence

All 20 unit and scientific equivalence tests pass; spatial cell indices match identically with relative overlap areas within `<= 1e-11`, and aggregated `9 × 10,856` profile matrices match within `1.091e-11` (`<= 3 ULPs` on `15,800 m` geopotential height; surface vorticity exact):

| Workload | Input Size | Baseline Median | Optimized Median | Delta | Speedup |
| --- | --- | ---: | ---: | ---: | ---: |
| `Grid::select` (GFS `0.25°` `RegularLatLon`) | `10° × 10°` (`1,681` cells) | `0.531 ms` | `0.020 ms` | `-96.2%` | `26.29×` |
| `profile::aggregate` (hybrid terrain columns) | `256` cols × `45` lvls (`10,856` common lvls) | `276.047 ms` | `87.742 ms` | `-68.2%` | `3.15×` |
| `Grid::select` (HRRR `3 km` `Lambert`) | `1.4° × 1.2°` (`1,980` cells) | `6.118 ms` | `2.086 ms` | `-65.9%` | `2.93×` |
