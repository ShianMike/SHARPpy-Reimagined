# Benchmark Results — Hodograph Pens, Winter Tables, Interactive Geometry, QC, and Render Cache (Wave N)

- **Date:** 2026-12-17
- **Branch:** `perf/hodograph-winter-tables-and-render`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no ignored or extra benchmark targets remain in crate sources.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `sounding_render::request_validate_and_choice` | `1,000 ×` interactive `Request::new` validation + key/cache/choice checks | `6.9482 ms` | `1.2372 ms` | `5.62x` |
| `interactive_profile::tie_even_stamps` | `1,000 × 8` tie-to-even `".0f"` pressure stamp formats | `2.2134 ms` | `0.4083 ms` | `5.42x` |
| `winter_tables::escape_and_ascii_snow` | `10,000 × 5` XML text escapes + ASCII snow checks | `12.1876 ms` | `2.4175 ms` | `5.04x` |
| `hodograph::rings_and_speed_pen` | `1 ×` ring configure + `50`-speed `PySet`/`QPen` lookups (`QColor` `fg_color`) | `0.0598 ms` | `0.0254 ms` | `2.35x` |
| `quality_control::valid_scan_500_levels` | `5,000 × 500`-level valid profile QC scans | `21.7072 ms` | `17.2344 ms` | `1.26x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `winter_tables::e2e_diagnostics_svg` | `40 ×` full `diagnostics` winter table SVG renders | `13.3819 ms` | `3.8072 ms` | `3.51x` |
| `hodograph::e2e_ring_loop_50` | `100 ×` ring configure + axes draw + `50`-ring pen lookups (`QColor` `fg_color`) | `7.2127 ms` | `2.9426 ms` | `2.45x` |
| `interactive_profile::e2e_120_level_geometry` | `10 ×` paired `120`-level target + inspection geometry builds | `8.9024 ms` | `4.7022 ms` | `1.89x` |
| `sounding_render::e2e_cache_hit_and_image_read` | `200 × 256 KiB` bounded PNG read + 4-entry `OrderedDict` key scan | `14.6966 ms` | `9.2296 ms` | `1.59x` |
| `quality_control::e2e_mixed_profiles` | `5,000 × 250`-level mixed valid/missing/out-of-range QC scans | `10.3221 ms` | `8.2981 ms` | `1.24x` |

## Raw 7-Sample Timings (ms)

- `hodograph::rings_and_speed_pen`:
  - `base`: `[0.0651, 0.0639, 0.0596, 0.0598, 0.0595, 0.0594, 0.0599]`
  - `opt`: `[0.0252, 0.0251, 0.0256, 0.0254, 0.0255, 0.0253, 0.0255]`
- `hodograph::e2e_ring_loop_50`:
  - `base`: `[6.9565, 7.2377, 7.2127, 7.5519, 7.0683, 7.6404, 7.1930]`
  - `opt`: `[3.0381, 2.9379, 2.9399, 2.9292, 2.9426, 2.9429, 2.9717]`
- `interactive_profile::tie_even_stamps`:
  - `base`: `[2.1408, 2.0353, 2.0571, 2.2851, 2.2929, 2.4376, 2.2134]`
  - `opt`: `[0.3843, 0.3864, 0.4083, 0.4008, 0.4372, 0.4685, 0.4235]`
- `interactive_profile::e2e_120_level_geometry`:
  - `base`: `[8.9024, 9.5959, 9.0346, 8.7516, 12.4955, 7.9114, 8.6564]`
  - `opt`: `[4.7022, 4.5144, 4.6799, 6.3187, 4.9182, 4.5989, 5.3056]`
- `quality_control::valid_scan_500_levels`:
  - `base`: `[21.7072, 22.6224, 22.7274, 22.2649, 20.2022, 20.5983, 20.9014]`
  - `opt`: `[17.9068, 17.1358, 17.6984, 16.9560, 16.9085, 17.2344, 18.1779]`
- `quality_control::e2e_mixed_profiles`:
  - `base`: `[10.0488, 10.3221, 11.4252, 10.2329, 10.3359, 9.8837, 10.6719]`
  - `opt`: `[8.3085, 8.4663, 8.3362, 8.2466, 7.7243, 8.2981, 7.8463]`
- `sounding_render::request_validate_and_choice`:
  - `base`: `[6.3827, 5.9516, 6.3492, 7.2824, 7.1046, 7.1681, 6.9482]`
  - `opt`: `[1.5730, 1.2115, 1.2450, 1.2439, 1.2372, 1.1997, 1.2096]`
- `sounding_render::e2e_cache_hit_and_image_read`:
  - `base`: `[14.8442, 14.0921, 14.6966, 15.1518, 14.6423, 15.5693, 13.6484]`
  - `opt`: `[8.5752, 9.3990, 8.3968, 10.3118, 8.2804, 9.2296, 11.6688]`
- `winter_tables::escape_and_ascii_snow`:
  - `base`: `[12.9207, 13.0465, 12.0428, 12.4765, 11.4487, 12.0504, 12.1876]`
  - `opt`: `[2.4152, 2.4562, 2.4175, 2.3487, 2.6098, 3.4644, 2.3075]`
- `winter_tables::e2e_diagnostics_svg`:
  - `base`: `[13.6253, 12.7767, 12.3749, 12.5870, 13.3819, 28.0396, 13.5074]`
  - `opt`: `[3.6026, 4.7846, 3.8072, 3.7366, 3.6390, 6.1093, 4.7899]`

## Memory & Allocation Tradeoffs

- `winter_view/tables.rs`: writes XML-escaped strings directly into a pre-reserved `12 KiB` SVG buffer without intermediate `String::replace` allocations, checks ASCII `ptype` for `"snow"` without lowercasing, batches all 10 split-row measurements and the footer metric probe into a single `QSvgRenderer.load` call using interned identifiers, and caches wrapped footer columns per `(renderer_class, probe_width)` pair.
- `hodograph.rs`: pre-sizes `rings()` output vectors once, avoids per-call `String` extraction on `wind_units`, builds `_sharpmod_hodo_ring_labels` from the already-computed `rings` slice when label and ring increments match, uses `PySet::contains` fast paths, and caches 0.72-alpha speed-label `QPen` instances per `(QPen_class, QColor_class, QColor_rgba_bits | fg_color_str)` tuple with bounded eviction.
- `interactive_profile/geometry.rs`: destructures profile columns instead of collecting per-level `Vec<Option<f64>>`, binds `pres_to_pix`/`tmpc_to_pix`/`uv_to_pix` lazily once per call, clips coordinates prior to building Python dicts/labels, formats tie-to-even `".0f"` pressure stamps in Rust for `|p| < 2^52` once per level, constructs field dicts directly in Rust, and accumulates `inspection` level rows in a single typed `Vec` before sorting.
- `quality_control.rs`: hoists missing-sentinel branching out of the per-level loop via generic specialization, replaces `Option<f64>` tracking with `±Inf` sentinels, pre-slices columns for bounds-check elimination, and returns an empty `Vec` on clean profiles without building a temporary array.
- `sounding_render/mod.rs` & `files.rs`: pre-sizes `Vec::with_capacity` in `Image::read` from bounded file metadata, validates request keys and choices directly in Rust in exact `INVALID_ARGUMENT`/`SOUNDING_NOT_FOUND` precedence using `param_keys_core`, scans reverse `OrderedDict` items up to the newest matching alias on cache hits, and skips empty/non-evicting `prune` calls when `len <= max_images`.
