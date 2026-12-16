# Benchmark Report: Map Product Derivations & Sounding Locator Tiles

**Date:** 2026-12-16
**Branch:** `perf/map-products-and-locator-tiles`
**Crate:** `sharpmod-rs` (`rust/sharpmod-rs`)
**Profile:** `cargo test --locked --release --lib -- --test-threads=1` (7 paired alternating rounds, median reported)

## Summary of Results

| Kernel / Workload | Fixture Size | Baseline Median | Optimized Median | Wall-Time Delta | Speedup |
| --- | --- | ---: | ---: | ---: | ---: |
| `locator_tiles::filter_global_lines_core` | 2,500 polylines × 32 vertices worldwide (20 local hits) | 516.69 µs | 51.39 µs | **-90.1%** | **10.05×** |
| `map_products::regional::shallow_shear` | 600 × 800 × 21 pressure-level grids (480,000 cells) | 7.03 ms | 2.37 ms | **-66.3%** | **2.97×** |
| `locator_tiles::decode_county_tile_core` | 120 county boundary polylines × 50 vertices (~76 KB JSON) | 531.50 µs | 202.72 µs | **-61.9%** | **2.62×** |
| `map_products::hrdps::prate_ptype` | 1,000 × 1,500 continental 2.5 km grid (1,500,000 cells) | 12.98 ms | 5.17 ms | **-60.2%** | **2.51×** |
| `map_products::convert_field` (`pressure_hpa`) | 721 × 1,440 global 0.25° MSLP grid (1,038,240 cells) | 2.39 ms | 1.41 ms | **-41.2%** | **1.70×** |
| `map_products::hrdps::bulk_shear_kt` | 1,000 × 1,500 continental 2.5 km grid (1,500,000 cells) | 15.50 ms | 9.28 ms | **-40.2%** | **1.67×** |
| `map_products::ptype::derive_gfs_prate_ptype` | 721 × 1,440 global 0.25° grid (~12% wet cells) | 7.57 ms | 5.96 ms | **-21.2%** | **1.27×** |

## Root Causes & Optimizations

1. **Zero-Allocation Bounding-Box Pre-Filter in `locator_tiles::filter_global_lines_core` (`-90.1%` / `10.05×`)**:
   - Previously, `filter_global_lines_core` allocated a wrapped `adjusted: Vec<(f64, f64)>` copy for every polyline in the worldwide coastline/border layer before checking whether its bounding box intersected the sounding locator's ~2° × 2.7° inset viewport.
   - Now performs a zero-allocation latitude bounding-box pre-filter (`py_min`/`py_max`, preserving exact CPython `NaN` operand survival semantics) followed by a zero-allocation wrapped-longitude bounding-box check, allocating `adjusted` only for overlapping polylines.

2. **Zero-DOM Streaming County Tile JSON Scanner (`locator_tiles::decode_county_tile_core`, `-61.9%` / `2.62×`)**:
   - Replaced full-document `serde_json::from_slice::<serde_json::Value>` DOM materialization and per-polyline `Vec<i64>` delta buffers with an RFC 8259 `AsciiJsonScanner` that streams delta pairs directly into a reusable `scratch: Vec<(f64, f64)>` buffer, prunes out-of-margin polylines immediately while scanning the remainder, and enforces 128-level recursion limits, lone UTF-16 surrogate rejection, `f64` overflow rejection (`1e400`), `-0` float classification (`as_i64() -> None`), boolean coercion (`true -> 1`, `false -> 0`), and post-`MAX_TILE_LINES` syntax validation.

3. **Parallel Chunked Regional 0–1 km AGL Shallow Shear (`map_products::regional::shallow_shear`, `-66.3%` / `2.97×`)**:
   - Parallelized the 21-grid terrain-following 0–1 km AGL shear interpolation across 4,096-cell Rayon chunks (`out.par_chunks_mut(4096)`) inside `py.detach`, with an immediate `surface.is_nan()` short-circuit before scanning pressure levels.

4. **HRDPS Contiguous Slice Extraction & Parallel Kernels (`map_products::hrdps`, `-60.2%` / `2.51×` on `prate-ptype`, `-40.2%` / `1.67×` on `bulk_shear_kt`)**:
   - Switched `extract_f32_grid` from element-wise `ndarray` iteration to `view.as_slice().map(|s| s.to_vec())` (`memcpy` fast path on C-contiguous arrays with logical-order iterator fallback for strided views), and parallelized `encode_hrdps_prate_ptype`, `snow_10_1_inches`, and `bulk_shear_kt` across 4,096-cell chunks inside `py.detach` (plus dry `accum <= 1.0 mm` short-circuiting below the `0.01 in/h` `RATE_FLOOR`).

5. **Parallel Field Conversion & Precipitation-Type Short-Circuits (`map_products.rs`, `ptype.rs`, `height_anomaly.rs`)**:
   - Parallelized `convert_field` (`pressure_to_hpa`) across 4,096-cell slices (`-41.2%` / `1.70×`).
   - Replaced unused `"crain"` full-grid extraction with shape-only `grid_shape` validation (eliminating a 4.15 MB `Vec<f32>` copy per global 0.25° GFS/HRRR/REFS-member p-type render while keeping identical `PyKeyError`/`PyTypeError`/`PyValueError` validation), switched `ptype::output` to `out.par_chunks_mut(4096)` inside `py.detach`, added dry/below-floor short-circuits before reading categorical/phase arrays, and added a contiguous `as_slice()` snapshot fast path to `derive_hgt500_anomaly`.

## Verification

- Verified bit-exact (`f32::to_bits()` / `f64::to_bits()`) output parity across multi-chunk (`97 × 103 = 9,991`-cell), strided/transposed, `NaN`, `±Infinity`, `-0.0`, and boundary threshold fixtures, plus a 38-case RFC 8259 / depth-limit oracle comparison against `serde_json::from_slice::<serde_json::Value>`.
