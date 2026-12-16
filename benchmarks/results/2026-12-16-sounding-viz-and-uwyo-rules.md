# Sounding Buoyancy Interpolation, Theme Contrast Resolution, and UWyo Rules Benchmarks

Measured on Windows x86_64 with `cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <bench> --ignored --exact --nocapture --test-threads=1` using 2 warmup iterations and 7 paired alternating rounds (baseline vs. optimized), reporting medians. Bit-exact IEEE-754 (`.to_bits()`) and structural parity were verified inside the harness prior to timing.

## Summary Medians

| Workload | Baseline Median | Optimized Median | Delta | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `uwyo_rules::parse_metadata_core` (2,500-line sounding page) | 276.40 µs | 2.60 µs | -99.1% | 106.31× |
| `viz_colors::resolve_theme_color_core` (34 colors × 3 themes × 20 reps) | 7282.70 µs | 684.20 µs | -90.6% | 10.64× |
| `viz_colors::semantic_palette_core` (28 roles × 40 reps, light canvas) | 3949.20 µs | 522.80 µs | -86.8% | 7.55× |
| `viz_colors::parse_rgb_core` (34 CSS hex strings × 200 reps) | 372.80 µs | 54.80 µs | -85.3% | 6.80× |
| `uwyo_rules::resolve_station_core` (900-station catalog, 3 queries) | 461.00 µs | 114.90 µs | -75.1% | 4.01× |
| `uwyo_rules::search_stations_core` (900-station catalog) | 136.50 µs | 42.30 µs | -69.0% | 3.23× |
| `skewt_buoyancy::env_on_parcel_core` (250×400 levels × 100 reps) | 843.80 µs | 280.40 µs | -66.8% | 3.01× |
| `skewt_buoyancy` hover readouts (`thetae_readout_core` + `srwinds_readout_core`, 250 levels × 30 cursor positions × 20 reps) | 3721.00 µs | 1528.30 µs | -58.9% | 2.43× |
| `uwyo_rules::looks_unavailable_core` (~100 KB ASCII sounding page) | 171.10 µs | 96.80 µs | -43.4% | 1.77× |

## Key Optimizations & Reverted Experiments
- **UWyo Metadata, Station Catalog & Unavailable Page Checks (`rust/sharpmod-rs/src/uwyo_rules.rs`)**:
  - `parse_metadata_core` exits early once `valid`, `loc`, and `lat` are resolved (avoiding scanning 2,500+ numeric sounding rows), removes unconditional per-line `.to_lowercase()`, and slices ASCII `<H2>` timestamps directly without `Vec<char>` allocation.
  - `looks_unavailable_core` scans ASCII inputs through a 4,096-byte stack buffer with 12-byte overlap and `make_ascii_lowercase()` so casefolding stays in L1 cache with zero heap allocation (preserving full `python_casefold` for non-ASCII inputs).
  - `search_stations_core` and `resolve_station_core` match ASCII catalog entries case-insensitively without per-entry `String` casefold allocations and defer `Vec<String>` cloning unless multiple ambiguous candidates must be returned.
  - `uwyo_pressure_spaced_indices` uses `pres.as_slice()` on contiguous arrays and pre-sizes `keep`.
- **Theme Contrast & Color Ramp Resolution (`rust/sharpmod-rs/src/viz_colors.rs`)**:
  - Added a bit-exact `OnceLock<[f64; 256]>` sRGB luminance LUT (`LINEAR_CHANNEL_LUT`) eliminating `powf(2.4)` calls during WCAG contrast walks.
  - Hoisted background luminance computation, eliminated speculative `hex_core` formatting on early returns, skipped repeated contrast evaluations when quantized RGB channels do not change between fade steps, and pre-parsed canvas theme colors across all 28 roles in `semantic_palette_core`.
  - Replaced heap-allocated `expanded: String` and `u8::from_str_radix` in `parse_rgb_core` with byte-level nibble decoding, removed `Vec<(f64, Rgb)>` staging in `box_field_ramp_rgb`, pre-sized `cell_vertices_core`, and added exact `PyFloat`/`PyInt`/`PyBool`/`PyString` fast paths at PyO3 coercion boundaries.
- **Skew-T Parcel Interpolation & Hover Readouts (`rust/sharpmod-rs/src/skewt_buoyancy.rs`)**:
  - `env_on_parcel_core` inspects ascending (`total_cmp().is_le()`) and strictly descending finite soundings without copying/sorting `(pressure, value)` pairs and pairs `interp_sorted_with_hint` with an `O(1)` sequential bracket hint while retaining exact `side="right"` duplicate semantics.
  - `thetae_readout_core` and `srwinds_readout_core` add an `O(log N)` monotonic finite binary-search fast path (deferring `u.hypot(v)` to at most two bracketing levels) and a single-pass unsorted fallback (`interp_single_deferred_y`) avoiding sorting and three `Vec` allocations.
  - Reverted a candidate single-pass edit to `cape_fill_polygons_core` after `--release` benchmarking showed `+6.4%` regression (`1743.70 µs` -> `1855.70 µs`).
