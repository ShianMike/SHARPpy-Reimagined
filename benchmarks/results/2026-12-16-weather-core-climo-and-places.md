# 500 hPa Climatology & CONUS Place Index Optimization (`perf/weather-core-climo-and-places`)

Date: 2026-12-16  
Branch: `perf/weather-core-climo-and-places`  
Files changed:
- `rust/weather-core/src/hgt500_climatology.rs`
- `rust/weather-core/src/place_names.rs`

## Summary of Optimizations

1. **500 hPa ERA5 climatology (`hgt500_climatology.rs`)**:
   - **`sample_gpm`**: Evaluates only the 4 bracketing grid corners directly from `climo.planes` (64 FMAs, 0 heap allocations) instead of calling `evaluate_grid` (464,640 FMAs + 116 KiB allocation) on every single point sample; bit-exact with full-grid bilinear evaluation.
   - **`evaluate_grid`**: Starts directly from plane 0 (`weight == 1.0`, strictly positive finite gpm values) and fuses 5 planes per SIMD pass in exact ascending order (3 passes instead of 16), preserving bit-for-bit IEEE-754 identity.
   - **`anomaly_row_dam` & `compute_anomaly_dam`**: Pre-interpolates the 240-longitude latitude slice once per row onto the stack (1 lerp per output column instead of 3 + half the gathers) and parallelizes `compute_anomaly_dam` across row bands via a fallible `std::thread::Builder::spawn_scoped` work queue when `rows * cols >= 131,072` (gracefully draining inline on thread-spawn failure).
   - **`decode_climatology`**: Pre-allocates the exact 929,296-byte decompression buffer to avoid repeated reallocations on cold start.

2. **CONUS place index & reverse-town lookup (`place_names.rs`)**:
   - **`place_labels_json`**: Caches the serialized static JSON payload in `OnceLock` instead of re-serializing all place labels on every call.
   - **`offline_conus_town_name`**: Precomputes `lat_rad`, `cos_lat`, `proxy_radius_km`, and conservative `proxy_hav_bound` per record; hoists query `lat_rad`/`cos_lat`; uses conservative haversine-bound pruning (`sin^2(dlat/2)` then `hav`) so `sqrt().asin()` runs only on improving or proxy-containing candidates; clamps cell iteration to index bounds.
   - **`load_index`**: Decompresses once into a single buffer (eliminating ~53,650 per-line `String` allocations), stores place labels in a single contiguous `String` arena (eliminating 52,818 per-record heap string allocations), indexes CONUS cells in a flat `27 × 61` grid (with overflow map fallback), and selects quarter-degree winners via a 16-slot stack array instead of a 4-tuple `HashMap`.
   - **`point_on_segment`**: Performs axis-aligned bounding-box rejection before computing cross-product and scale terms.

## Paired `--release` Benchmark Results

Measured in `cargo test --release --locked` on Windows x86-64 with paired alternating baseline-vs-optimized runs (reporting medians) and verified equivalence across all benchmarks.

| Workload | Baseline (ms) | Optimized (ms) | Delta / Speedup | Equivalence |
| --- | ---: | ---: | ---: | --- |
| `hgt500_climatology::sample_gpm` (×100) | 6.6390 | 0.0135 | **491.8× (-99.80%)** | bit-exact |
| `hgt500_climatology::evaluate_grid` (×50) | 3.015 | 1.950 | **-35.3%** | bit-exact |
| `hgt500_climatology::compute_anomaly_dam` (721×1440) | 2.659 | 1.757 | **-33.9%** | `<= 1e-4` dam (f32 ULP) |
| `place_names::place_labels_json` (×20) | 20.35 | 0.35 | **57.9× (-98.3%)** | byte-exact |
| `place_names::offline_conus_town_name` (384 CONUS @ 200 km) | 10.95 | 5.35 | **-51.1%** | exact (1,152 checks) |
| `place_names::load_index` (52.8k places + 831 polys) | 58.20 | 54.62 | **-6.2%** (~106k fewer allocs) | exact counts & labels |

## Verification

- `cargo fmt --manifest-path rust/weather-core/Cargo.toml -- --check`
- `cargo clippy --locked --manifest-path rust/weather-core/Cargo.toml --lib --tests -- -D warnings`
- `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib`
- `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib --target-dir rust/weather-core/target`
- `node packaging/change-policy.mjs main .`
