# Wave G Paired Release Benchmark Results (`rust/sharpmod-rs`)

- **Date:** 2026-12-17
- **Branch:** `perf/interpolation-stp-and-box-analysis`
- **Baseline commit:** `e898e956` (`origin/main`)
- **Toolchain & host:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `12th Gen Intel(R) Core(TM) i5-1235U`, Windows x86_64, `RAYON_NUM_THREADS=4`, `--release --test-threads=1`
- **Methodology:** Ephemeral paired `--release` harnesses embedded locally inside the `sharpmod-rs` modules during benchmarking and removed prior to commit so test targets remain clean. Each measurement ran `2` warmups followed by `7` interleaved alternating pairs (`AB` / `BA`) with `std::hint::black_box`, comparing verbatim `e898e956` baseline code (including true `O(log N)` `PreparedInterpolation::scalar_sharppy`) against the updated implementations on identical synthetic inputs after asserting bit-exact (`to_bits()`) or full structural equality. Batch 1 executed `interpolation`, `derived_indices`, `box_mean`, and `box_grid_analysis` (plus `validate_filename_core`); Batch 2 executed `sharptab_lapse_and_paths` after fixing an `m`-to-`km` scaling typo in the temporary baseline copy of `lapse_rate`. Fixture setup for `run_box_mean` occurred outside the timed regions. Medians and `[min..max]` ranges are reported, separating isolated kernel speedups from full end-to-end pipeline gains.

## Micro-Kernel Benchmarks

| Kernel | Workload & Synthetic Recipe | Baseline Median [Min..Max] | Optimized Median [Min..Max] | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `interpolate_pair` | 120-level descending log10 profile (`1000 - i * 7.5`), 2 targets (`850`, `500` hPa) x 50,000 | 37.831 ms [36.717..39.640] | 20.352 ms [19.933..21.712] | **1.86x** |
| `scalar_sharppy_hinted` (120 levels) | 500 descending 1-hPa steps (`950..451` hPa) vs `O(log N)` `scalar_sharppy` x 20,000 | 98.694 ms [92.803..106.124] | 60.577 ms [58.447..64.450] | **1.63x** |
| `scalar_sharppy_hinted` (1,000 levels) | 500 descending 1-hPa steps (`950..451` hPa) vs `O(log N)` `scalar_sharppy` x 20,000 | 141.407 ms [136.772..156.796] | 62.642 ms [60.868..67.840] | **2.26x** |
| `scalar_sharppy` unhinted control | 500 scattered queries on 1,000 levels vs `e898e956` `O(log N)` `scalar_sharppy` x 10,000 | 73.524 ms [72.242..94.075] | 70.034 ms [67.988..102.556] | **1.05x** |
| `validate_filename_core` | 8 mixed Windows/POSIX/drive-prefix/Unicode/dot paths x 50,000 (Batch 2; Batch 1: `28.844 -> 15.130 ms`, `1.91x`) | 27.450 ms [25.621..32.127] | 15.846 ms [14.078..17.292] | **1.73x** |
| `compute_field_statistics` | 256-node pseudo-random grid (`1500 + ((i*73)%256)*12.5`) x 50,000 | 130.120 ms [127.189..136.340] | 106.279 ms [99.635..113.391] | **1.22x** |
| `interpolate_member` | 64 members x 80 levels (`6` columns per member, precomputed descending log brackets) x 100 | 18.630 ms [17.503..20.780] | 13.900 ms [13.309..15.401] | **1.34x** |

## End-to-End Composite Pipeline Benchmarks

| Pipeline | Workload & Synthetic Recipe | Baseline Median [Min..Max] | Optimized Median [Min..Max] | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `compute_fast_effective_stp_cin` | 120-level supercell profile (`ebot=980`, `etop=500`, `mucape=2800`, `mu_el=12000`) vs `e898e956` `O(log N)` x 5,000 | 122.273 ms [117.264..124.525] | 80.326 ms [79.177..84.697] | **1.52x** |
| `lapse_rate_pres_core` + `lapse_rate_agl_core` | Two pressure layers (`850..500`, `700..500`) + AGL layer (`1000..4000` m) on 120 levels x 25,000 (Batch 2) | 97.647 ms [92.987..100.425] | 52.505 ms [49.966..54.575] | **1.86x** |
| `compute_envelope_stats` (scalar) | 64 members x 80 levels (`p10..p90`) x 1,000 | 64.750 ms [62.548..66.279] | 36.098 ms [35.151..37.674] | **1.79x** |
| `compute_envelope_stats` (circular `wdir`) | 64 members x 80 levels circular wind (`p10..p90`) x 1,000 | 129.147 ms [123.838..131.183] | 91.175 ms [89.608..95.542] | **1.42x** |
| `box_transect_columns` (pure-Rust 5 fields) | `tmpc`, `dwpc`, `wspd`, `wdir` + all-`-9999.0` `omeg` (`100 -> 80` levels, excluding PyO3 dict boxing) x 2,000 | 35.080 ms [34.692..36.879] | 27.356 ms [26.154..28.924] | **1.28x** |
| `compute_max_tevv` (valid `omeg`) | 120-level profile across overlapping `step=0..9` (0–6 km) windows x 5,000 | 39.372 ms [38.130..41.029] | 32.835 ms [31.235..33.522] | **1.20x** |
| `compute_max_tevv` (missing `omeg`) | 120-level radiosonde profile with `-9999.0` omega early exit x 50,000 | 33.599 ms [32.620..35.540] | 5.080 ms [4.847..5.744] | **6.61x** |
| `run_box_mean` (`RAYON_NUM_THREADS=4`) | Full 64-member x 80-level composite average (`lat`/`lon` solved from members, setup excluded) x 250 | 68.779 ms [64.976..71.860] | 62.858 ms [58.057..68.655] | **1.09x** |

## Raw Samples (ms)

Values below list the 7 paired runs (`AB`/`BA` order). Summary-table medians/ranges were formatted with Rust `{:.3}` (round-ties-to-even), whereas the raw arrays below were formatted with `(v * 1000.0).round() / 1000.0` (round-ties-away-from-zero), explaining the six `0.001 ms` tie rounding differences.

```text
interpolate_pair            base=[37.225, 36.717, 38.120, 37.831, 37.316, 39.640, 39.032] opt=[20.533, 19.933, 19.934, 20.432, 20.352, 20.093, 21.712]
scalar_sharppy_hinted_120   base=[92.803, 97.190, 98.694, 106.124, 98.768, 99.437, 96.820] opt=[59.745, 60.577, 59.038, 62.028, 61.869, 64.450, 58.447]
scalar_sharppy_hinted_1000  base=[141.407, 136.772, 147.016, 138.928, 156.796, 140.232, 152.945] opt=[67.840, 60.868, 61.940, 62.642, 66.277, 63.222, 62.496]
scalar_sharppy_unhinted_1k  base=[73.524, 91.524, 72.265, 94.075, 72.242, 84.526, 72.352] opt=[69.573, 92.819, 67.988, 102.556, 67.988, 88.258, 70.034]
validate_filename_core_b1   base=[26.471, 30.004, 29.242, 27.217, 28.868, 28.844, 26.467] opt=[15.130, 17.061, 16.094, 14.973, 14.672, 16.964, 15.017]
validate_filename_core_b2   base=[26.667, 32.127, 28.469, 25.621, 25.768, 27.450, 28.674] opt=[14.822, 14.078, 15.846, 17.292, 16.205, 15.745, 16.835]
compute_field_statistics    base=[129.871, 133.933, 133.553, 127.189, 128.324, 136.340, 130.120] opt=[106.015, 107.389, 103.883, 99.635, 113.391, 112.548, 106.279]
interpolate_member          base=[17.503, 18.239, 17.939, 18.784, 20.780, 18.630, 19.588] opt=[13.900, 13.614, 15.103, 13.519, 15.401, 13.310, 14.643]
compute_fast_effective_stp  base=[123.037, 122.273, 124.526, 118.118, 117.264, 122.657, 120.081] opt=[82.347, 83.406, 80.326, 80.312, 79.177, 80.292, 84.697]
lapse_rate_pres_and_agl     base=[92.987, 97.399, 97.981, 93.896, 98.692, 97.647, 100.425] opt=[52.739, 51.843, 49.967, 50.327, 52.505, 53.945, 54.575]
compute_envelope_scalar     base=[64.083, 64.750, 63.296, 66.279, 65.939, 62.548, 65.317] opt=[36.102, 35.163, 36.098, 37.674, 35.273, 35.151, 36.875]
compute_envelope_circular   base=[129.147, 125.053, 123.838, 129.186, 127.590, 131.183, 130.981] opt=[89.608, 91.175, 95.542, 91.279, 89.861, 90.020, 92.307]
box_transect_5_fields       base=[34.773, 34.692, 35.024, 35.293, 35.080, 35.307, 36.879] opt=[26.154, 27.460, 27.356, 28.900, 26.695, 27.230, 28.925]
compute_max_tevv_valid      base=[41.029, 38.130, 39.372, 39.376, 38.235, 40.516, 39.340] opt=[33.199, 31.997, 33.061, 31.235, 33.522, 31.287, 32.835]
compute_max_tevv_missing    base=[35.540, 33.223, 33.219, 33.599, 32.620, 34.417, 34.968] opt=[4.911, 5.104, 5.744, 4.847, 4.872, 5.081, 5.160]
run_box_mean                base=[70.259, 70.743, 67.327, 68.780, 65.294, 71.860, 64.976] opt=[63.393, 60.503, 62.858, 61.079, 68.655, 58.057, 66.072]
```

## Memory & Allocation Evidence

- **`interpolation::interpolate_pair` & empty fast path:** Replaces `pairs: Vec<(f64, f64)>` (`16 B * N`), merge-sort scratch buffer, and output allocation inside internal 2-point calls (`lapse_rate_agl_core`, `lapse_rate_pres_core`) with stack accumulators (`0` heap bytes).
- **`sharptab_lapse_and_paths::validate_filename_core` & `column_slice`:** Removes `components: Vec<&str>` per filename check (`0` intermediate Vecs) and borrows contiguous NumPy columns via `Cow::Borrowed`.
- **`derived_indices::stp` (`compute_fast_effective_stp_cin`) & `composites` (`compute_max_tevv`):** Eliminates the 1-hPa descending `ps: Vec<f64>` + `us: Vec<f64>` + `vs: Vec<f64>` (`3 * 8 B * ~500 ~= 12 KB` per call for a 500-hPa inflow depth) plus `layer_u`/`layer_v` helicity Vecs (`2 * 8 B * layer_levels`), and short-circuits missing-wind / missing-omega profiles before `omeg_clean` (`8 B * N`), `logp` (`8 B * N`), and `4` `PreparedInterpolation` allocations (`0` heap allocations on all-missing `omeg`).
- **`box_mean::run_box_mean`:** Replaces `31` baseline outer reduction/compaction/coordinate Vecs (`12` `nanmean_stack` mean/count Vecs + `9` intermediate `keep_*` Vecs including `keep_w` + `8` `final_*` compaction Vecs + `2` member `lats`/`lons` Vecs) with `8` pre-sized fused buffers compacted in place (saving `23` outer Vec allocations per call, or `21` when explicit `lat`/`lon` are supplied) while skipping dummy `mixr_col` when `dwpc` is `None`. Per-member interpolation trades `+1` short-lived member-local `Vec<LogBracket>` allocation (`32 B * L = 2.56 KB` at `L = 80`, at most `RAYON_NUM_THREADS` active concurrently across Rayon workers) to eliminate 5 redundant bracket searches across finite columns, leaving non-finite/irregular fallback directly on `interpolate_log_sorted`.
- **`box_grid_analysis` (`stats.rs`, `transect.rs`):** Hoists `present` out of the `80`-level loop in `compute_envelope_stats` (saving `79` heap allocations per call), replaces stable merge-sort scratch allocation with `sort_unstable_by`, shares one `log10(pres)` buffer and direct clean-column slicing across `box_transect_columns`, and defers fallback `Vec` allocation until the first valid row with at least two remaining levels (`0` heap allocations for all-missing columns such as radiosonde `omeg`).
