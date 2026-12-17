# Isobar Path Rounding, Pressure Smoothing, and Synoptic Center Detection (`2026-12-16`)

## Summary

Optimized the three display-isobar and MSLP analysis stages in `rust/sharpmod-rs`:

1. **Pressure-grid Gaussian smoothing (`contours/pressure.rs`)**:
   - Replaced AoS `(f64, f64)` sum/coverage buffers with SoA `hor_sum` and lazy `hor_cov` slices plus stack-allocated `Kernel` weights (`[f64; 25]`).
   - Added 4-tap fused SIMD accumulators (`accumulate_4_slices`, `accumulate_taps_1d`, `accumulate_vertical_rows`) preserving exact tap-by-tap IEEE-754 summation order.
   - Extended the uniform-coverage interior fast path to both global and all-finite regional rows, keeping only compact `2 * MAX_KERNEL_RADIUS` edge coverages (`edge_cov`) for all-finite regional rows so bands without NaNs never allocate `hor_cov` or scan interior coverage, and skipping redundant `source.is_finite()` reads when the vertical window is all-finite.
   - Switched output buffer initialization from serial `vec![f64::NAN; N]` page-faulting to `vec![0.0; N]` (`alloc_zeroed`, parallel lazy faulting) with explicit `f64::NAN` writes on masked cells.

2. **Synoptic High/Low center detection (`pressure_centers.rs`)**:
   - Fused box-smoothing pass 1 directly from `&[f32]` (`box_smooth_f32`), eliminating the intermediate 15 MiB `Vec<f64>` conversion allocation.
   - Replaced per-cell `index / width` and `index % width` divisions with 16-row parallel bands (`par_chunks_mut`), `alloc_zeroed` output buffers, and precomputed `row_finite` / `row_safe` flags enabling branchless AVX2-vectorizable 9-tap interior sums in exact row-major addition order.
   - Parallelized candidate row scanning across Rayon bands with an inline branchless 4-neighbor pre-filter on direct row slices preserving exact tie-breaking and NaN semantics.

3. **Isobar path assembly & corner rounding (`isobar_paths.rs`)**:
   - Replaced SipHash with a per-call randomly seeded `FastBuildHasher` for node-position (`by_position`) and duplicate-edge (`joins`) tables.
   - Parallelized both `round_corner` footprint checks and Bezier vertex emission (`build_trace`) across Rayon when `segments.len() >= 2_048 && traces.len() >= 4`, using a tiny serial prefix pass over `trace_balances` to preserve exact deterministic point-budget rounding.

## Paired Release Benchmark Results

Measured in paired alternating runs (`9` iterations, median reported, `cargo test --release --locked`) with exact bit-for-bit output equivalence verified against the original reference implementations before timing:

| Workload | Baseline | Optimized | Change | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `contours::pressure::smooth_grid` — HRRR `1059 × 1799` regional | 20.21 ms | 7.23 ms | **-64.2%** | 2.80× |
| `contours::pressure::smooth_grid` — HRRR `1059 × 1799` w/ NaNs | 21.26 ms | 12.56 ms | **-40.9%** | 1.69× |
| `contours::pressure::smooth_grid` — GFS `721 × 1440` global | 6.53 ms | 3.70 ms | **-43.4%** | 1.76× |
| `pressure_centers::detect` — HRRR `1059 × 1799` | 29.63 ms | 13.02 ms | **-56.1%** | 2.28× |
| `pressure_centers::detect` — GFS `721 × 1440` | 17.05 ms | 7.66 ms | **-55.1%** | 2.23× |
| `isobar_paths::smooth_paths` (`38,589` HRRR segments) | 6.10 ms | 4.71 ms | **-22.8%** | 1.30× |

## Correctness & Verification

- Bit-exact `f64::to_bits()` equivalence verified across:
  - `contours::pressure::tests::soa_smooth_grid_matches_reference_bit_for_bit_for_global_regional_and_masked_fields` (global, regional, masked, narrow `border * 2 >= width`, and coarse `radius == 0` grids).
  - `pressure_centers::tests::fused_box_smooth_and_parallel_scan_match_serial_reference_bit_for_bit` (both passes, inline 4-neighbor pre-filter vs `local_extreme`, global & regional with NaNs, infinities, flat ties, and `1e305` overflow boundary).
  - `isobar_paths::tests::parallel_rounding_matches_serial_prefix_balance_across_open_and_closed_traces` (parallel curve + balance emission above threshold, open and closed paths, NaN footprints, deterministic bit-exactness).
- Memory reduction: eliminates ~15 MiB `f32 -> f64` staging buffer in `pressure_centers::detect` and ~21.5 MiB per-band `hor_cov` allocations on all-finite regional `smooth_grid` frames.
