# Wave G Paired Release Benchmark Results (`rust/sharpmod-rs`)

- **Date:** 2026-12-17
- **Branch:** `perf/interpolation-stp-and-box-analysis`
- **Baseline commit:** `e898e956` (`origin/main`)
- **Toolchain & host:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `12th Gen Intel(R) Core(TM) i5-1235U`, Windows x86_64, `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <target> --ignored --nocapture --test-threads=1`
- **Methodology:** 7 interleaved alternating pairs (`AB` / `BA`) after warmups with `std::hint::black_box`, comparing pre-change `e898e956` baseline logic against the updated implementations on identical synthetic inputs (bit-exact `to_bits()` / full structural equality verified before timing). Medians and `[min..max]` ranges are reported, separating isolated kernel speedups from full end-to-end pipeline gains.

## Micro-Kernel Benchmarks

| Kernel | Workload & Synthetic Recipe | Baseline Median [Min..Max] | Optimized Median [Min..Max] | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `interpolate_pair` | 120-level descending log10 profile (`1000 - i * 7.5`), 2 targets (`850`, `500` hPa) x 50,000 | 38.397 ms [36.242..40.499] | 23.860 ms [23.155..24.582] | **1.61x** |
| `scalar_sharppy_hinted` | 500 descending 1-hPa steps (`950..451` hPa) against 120-level `PreparedInterpolation` x 5,000 | 114.310 ms [113.824..116.833] | 12.937 ms [11.929..14.652] | **8.84x** |
| `validate_filename_core` | 8 mixed Windows/POSIX/drive-prefix/dot paths x 50,000 | 33.900 ms [31.807..36.311] | 17.222 ms [16.154..18.587] | **1.97x** |
| `compute_field_statistics` | 256-node pseudo-random grid (`1500 + ((i*73)%256)*12.5`) x 50,000 | 132.760 ms [130.574..136.477] | 108.811 ms [104.132..110.510] | **1.22x** |
| `interpolate_member` | 64 members x 80 levels (`6` columns per member, precomputed descending log brackets) x 100 | 26.548 ms [25.242..27.877] | 22.129 ms [20.768..23.204] | **1.20x** |

## End-to-End Composite Pipeline Benchmarks

| Pipeline | Workload & Synthetic Recipe | Baseline Median [Min..Max] | Optimized Median [Min..Max] | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `compute_fast_effective_stp_cin` | 120-level supercell profile (`ebot=980`, `etop=500`, `mucape=2800`, `mu_el=12000`) x 5,000 | 360.000 ms [354.082..375.978] | 83.418 ms [80.585..87.007] | **4.32x** |
| `lapse_rate_pres_core` + `lapse_rate_agl_core` | Two pressure layers (`850..500`, `700..500`) + AGL layer (`1000..4000` m) on 120 levels x 25,000 | 111.554 ms [110.209..114.794] | 62.075 ms [60.122..63.647] | **1.80x** |
| `compute_envelope_stats` (scalar) | 64 members x 80 levels (`p10..p90`) x 1,000 | 65.501 ms [62.208..67.752] | 37.613 ms [35.196..49.633] | **1.74x** |
| `compute_envelope_stats` (circular `wdir`) | 64 members x 80 levels circular wind (`p10..p90`) x 1,000 | 124.547 ms [122.441..127.929] | 114.593 ms [112.732..117.965] | **1.09x** |
| `box_transect_columns` (5 fields) | `tmpc`, `dwpc`, `wspd`, `wdir`, `omeg` on 100 levels onto 80-level ladder x 2,000 | 40.360 ms [38.318..42.779] | 31.694 ms [28.547..32.141] | **1.27x** |
| `compute_max_tevv` | 120-level profile across overlapping `step=0..9` (0–6 km) windows x 5,000 | 42.801 ms [40.569..44.169] | 37.117 ms [35.479..39.765] | **1.15x** |
| `run_box_mean` (parallel Rayon) | Full 64-member x 80-level composite average (`lat`/`lon` solved from members) x 250 | 76.762 ms [68.750..126.764] | 67.502 ms [59.621..118.662] | **1.14x** |

## Memory & Allocation Evidence

- **`interpolation::interpolate_pair` & empty fast path:** Replaces 1 `pairs: Vec<(f64, f64)>` (`16 B * N`), merge-sort scratch buffer, and output allocation inside internal 2-point calls (`lapse_rate_agl_core`, `lapse_rate_pres_core`) with stack accumulators (`0` heap bytes).
- **`sharptab_lapse_and_paths::validate_filename_core` & `column_slice`:** Removes `components: Vec<&str>` per filename check (`0` intermediate Vecs) and avoids copying contiguous NumPy columns via `Cow::Borrowed`.
- **`derived_indices::stp` (`compute_fast_effective_stp_cin`) & `composites` (`compute_max_tevv`):** Eliminates the 1-hPa descending `ps: Vec<f64>` + `us: Vec<f64>` + `vs: Vec<f64>` (`3 * 8 B * ~500 ~= 12 KB` per call for a 500-hPa inflow depth) plus `layer_u`/`layer_v` helicity Vecs (`2 * 8 B * layer_levels`), and short-circuits missing-wind / missing-omega profiles before `logp` (`8 B * N`) and `4` `PreparedInterpolation` allocations (`8 * 8 B * N`).
- **`box_mean::run_box_mean`:** Replaces `8` intermediate level reduction Vecs, `keep_w`, `8` separate `final_*` Vecs, and member `lats`/`lons` Vecs with pre-sized fused buffers compacted in place (saving ~20 heap allocations per call at 80 levels).
- **`box_grid_analysis` (`stats.rs`, `transect.rs`):** Hoists `present` out of the `80`-level loop in `compute_envelope_stats` (saving `79` heap allocations per call), replaces stable merge-sort scratch allocation with `sort_unstable_by`, and computes `pres.log10()` once instead of 5 times across `box_transect_columns` while borrowing clean slices directly.
