# Optimize chart layout, timeline ledger, box export format, and box mean rules

Windows x64, rustc 1.99.1, locked dependencies, `--release` profile (`lto = "thin"`, `codegen-units = 1`).
Base `e898e95` (origin/main).
These modules are independent of the preceding performance PRs.

## Summary of Changes

- **`rust/sharpmod-rs/src/chart_layout.rs`**:
  - Pre-sized `hodo_label_for_height_core` and truncated trailing zeros/decimal point in place to avoid a second heap allocation per height label.
  - Updated `prepare_height_wind_samples_core` to skip sorting when already non-decreasing, deduplicate sorted triples in place (`dedup_by`), drop the three intermediate `profile_*` vectors, and share a single `partition_point` lookup for both `u` and `v` via `interp_uv_from_samples` (keeping exact `level <= first_height` handling).
  - Replaced `projection_candidates`'s heap `Vec` with a fixed stack `[(f64, f64); 4]` array, precomputed the 16 ring `(cos, sin)` unit directions once in `RING_DIRECTIONS`, added a candidate-0 fit fast path + reusable `seeds`/`candidates` scratch buffers in `layout_height_level_markers_core`, and added an `abs(dx) < sep && abs(dy) < sep` pre-check before `hypot()`.
  - Replaced per-row `Vec<usize>` and `desired: Vec<f64>` allocations in `skewt_layout_surface_labels_core` with contiguous `Range<usize>` slices and a reused `lefts` scratch buffer.
- **`rust/sharpmod-rs/src/timeline_ledger.rs`**:
  - Added zero-allocation `normalize_state_static` (16-byte ASCII lowercase stack fast path with exact Unicode `.to_lowercase()` fallback) shared by `normalize_state_text`, single-allocation `frame_describe`, and single-pass `[usize; 7]` `coverage_summary`.
  - Avoided unconditional uppercasing and duplicate `F{hour:03}` formatting in `frame_caption`.
  - Switched `compute_ensemble_ledger` duplicate and membership checks from `O(N^2)` slice scans to `HashSet<&str>` above 8 members while preserving exact validation precedence and `<= 8` stack behavior.
- **`rust/sharpmod-rs/src/box_export_format.rs`**:
  - Replaced four heap allocations in `format_g6` (`format!`, `.replace`, `to_string()`/`format!` significand, `"0".repeat`) with a `[u8; 32]` stack `{:.5e}` formatter and a single output allocation (`String::with_capacity(18)`).
- **`rust/sharpmod-rs/src/box_mean_rules.rs`**:
  - Borrowed contiguous 1-D NumPy arrays via `Cow<'_, [f64]>` in `readonly_array1` (allocating only for strided arrays).
  - Pre-sized `pairs` in `interpolate_log_pressure_core`, skipping sorting for non-decreasing coordinates and reversing in place when strictly decreasing (`w[0].0 > w[1].0`) so duplicate keys preserve `np.interp` order.
  - Changed `nanmean_stack_core` from column-major `Axis(1)` iteration to pre-sized row-major `Axis(0)` accumulation, preserving exact per-column sequential IEEE-754 addition order bit for bit while reading contiguous memory.

## Paired `--release` Benchmark Results

| Workload | Baseline ns | Optimized ns | Time change | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `chart_layout::prepare_height_wind_samples_core` (120 levels) | 4,121.0 | 2,833.4 | -31.2% | 1.45x |
| `chart_layout::layout_height_level_markers_core` (12 markers) | 287,958.5 | 244,779.5 | -15.0% | 1.18x |
| `chart_layout::skewt_layout_surface_labels_core` (24 labels) | 905.8 | 493.6 | -45.5% | 1.84x |
| `timeline_ledger::coverage_summary` (120 frames) | 9,809.2 | 2,326.4 | -76.3% | 4.22x |
| `timeline_ledger::compute_ensemble_ledger` (200 members) | 146,894.5 | 41,038.5 | -72.1% | 3.58x |
| `box_export_format::format_g6` (400 floats) | 158,861.0 | 67,351.5 | -57.6% | 2.36x |
| `box_mean_rules::interpolate_log_pressure_core` (80 src -> 100 tgt, 50 members) | 65,460.0 | 52,455.0 | -19.9% | 1.25x |
| `box_mean_rules::nanmean_stack_core` (132x200) | 32,012.0 | 20,724.4 | -35.3% | 1.54x |

All paired runs verified bit-exact / exact structural parity between baseline and optimized implementations on every warmup and timed pass. Run the regression tests in the project environment with:

```powershell
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- chart_layout timeline_ledger box_export_format box_mean_rules
```

## Reproduction

Each paired benchmark alternated baseline-first and optimized-first execution order across 10 iterations (3 warmups followed by 7 timed passes) in a single `--release` process (`--test-threads=1`), reporting median per-call latency in nanoseconds:

- `chart_layout`: 500 inner iterations for `prepare_height_wind_samples_core` (120 levels, 14 target heights) and `skewt_layout_surface_labels_core` (24 labels); 200 inner iterations for `layout_height_level_markers_core` (12 markers across free and exclusion-overlapping positions).
- `timeline_ledger`: 500 inner iterations for `coverage_summary` (120 mixed-state frames); 200 inner iterations for `compute_ensemble_ledger` (200 requested, 170 loaded, 30 failed members).
- `box_export_format`: 200 inner iterations formatting 400 floats spanning fixed-point, scientific, small, and large magnitudes.
- `box_mean_rules`: 100 inner iterations for 50 × 80-level descending log-pressure interpolations onto 100 target levels; 500 inner iterations for `nanmean_stack_core` on a 132 × 200 matrix with NaN entries.
