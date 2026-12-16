# Monotone angular pruning for ERA5 2D nearest-grid-point selection

Windows x64, Intel Core i5-1235U, Rust 1.99.1 (`--release`, `RAYON_NUM_THREADS=4`), base `e898e95`.

`era5_math::select_nearest_grid_point_2d_core` previously evaluated the full
haversine formula (`sin`, `cos`, `sqrt`, `asin`) on every cell of a 2-D
curvilinear grid (e.g., 1,038,240 cells on a 0.25° global grid). In addition,
`select_nearest_grid_point_1d_core` allocated two intermediate score vectors
and `surface_relative_vorticity_core` allocated three vectors and sorted the
entire column to find the lowest eligible level.

This change:
- Seeds a tight finite distance upper bound via a small coarse 2-D sample plus
  one local refinement pass before scanning the full grid in parallel.
- Derives strict, rounding-safe latitude and longitude pruning bounds
  (`pruning_bounds_deg`) for valid geographic cells (`|lat| <= 90` and finite
  `lo - lon0`), skipping >99% of cells without any trigonometric calls while
  evaluating the exact original haversine formula on all surviving, non-finite,
  overflowing-longitude, or out-of-range cells (preserving exact first-NaN and
  exact lowest-index tie semantics).
- Keeps the Python GIL held in `era5_select_nearest_grid_point_2d` and
  `era5_great_circle_distance_km` so contiguous NumPy buffers stay zero-copy
  and protected against concurrent Python writes without copying 16 MiB.
- Removes all intermediate `Vec` allocations and sorting from
  `select_nearest_grid_point_1d_core` and `surface_relative_vorticity_core`.

## Results

Paired alternating release runs (`21` pairs after `3` warmups, `RAYON_NUM_THREADS=4`,
`721 × 1440` 0.25° global grid = `1,038,240` cells, bit-exact indices & coordinates
verified against brute-force `arg_min(distances(...))`):

| Query | Base ms | Opt ms | PyO3 2D ms | Change |
| --- | ---: | ---: | ---: | ---: |
| `midlat_norman` (`35.2226, -97.4395`) | 13.210 | 0.787 | 0.813 | **-94.0%** |
| `antimeridian` (`12.34, 179.92`) | 12.347 | 0.800 | 0.867 | **-93.5%** |
| `near_pole` (`88.7, -42.1`) | 14.002 | 0.820 | 0.859 | **-94.1%** |

## Verification

Exact equivalence against brute-force haversine scanning verified across
mid-latitude, antimeridian, polar, mixed `0..360` / `-180..180`, multi-revolution
`+720°`, out-of-range latitudes (`|lat| > 90`), overflowing longitude
differences (`±1e308`), `NaN`, `±Inf`, and cross-chunk ties via:

```text
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib era5_math
```
