# Parallel Contour Extraction & Flat-Key Assembly (`perf/contour-extraction-parallel`)

Date: 2026-12-16  
Branch: `perf/contour-extraction-parallel`  
Files changed:
- `rust/sharpmod-rs/src/contours.rs`
- `rust/sharpmod-rs/src/contours/tests.rs`

## Summary of Optimizations

1. **Parallel row-band marching squares (`extract_strict`)**:
   - Partitions `(height - 1)` cell rows into Rayon bands (`>= 16` rows per band, rank-buffer memory capped at `8 MiB` across workers), using compact `u32` rank buffers (`2×` smaller cache footprint than `usize`) and batched `AtomicUsize` + `AtomicBool` early-abort on `TOO_DENSE`.
2. **O(1) level bracketing (`bracket_from_above`, `bracket_value`)**:
   - Checks `above`, `above + 1`, and `above - 1` first for smooth meteorological gradients, then uses a verified direct `(value / interval).floor()` index estimate before falling back to `partition_point`, preserving exact boundary behavior on fractional intervals.
3. **Flat-key counting scatter (eliminating `BTreeMap` & per-level `Vec` fragmentation)**:
   - Each band appends `(level_idx * 7 + bucket, T)` tuples into a single flat `Vec`, then `assemble_ordered` restores the exact `(level, crossing case, row-major)` ordering in one 2-pass counting scatter when `key_span <= 16_384` (falling back to stable `sort_by_key` for sparse huge level spans).
4. **Parallel strided fallback (`extract_display_at_stride`)**:
   - Parallelizes large strided fallback scans across row-index bands without allocating a row-start index vector, enforcing both `level_work` and segment count limits with early atomic abort.
5. **Measured decision on `project()`**:
   - Benchmarked Rayon parallel `project()` on 87,069 segments (`1.47 ms` serial vs `2.25 ms` parallel) and kept `project()` serial to avoid thread-wake overhead.

## Paired `--release` Benchmark Results

Measured in `cargo test --release --locked` on Windows x86-64 using paired alternating baseline-vs-optimized runs (9 rounds, reporting medians) with bit-for-bit equality verified on every field.

| Workload | Segments | Baseline (ms) | Optimized (ms) | Delta | Equivalence |
| --- | ---: | ---: | ---: | ---: | --- |
| GFS `721 × 1440` MSLP (4 hPa) | 31,940 | 6.52 | 2.56 | **-60.7%** | bit-exact |
| HRRR `1059 × 1799` MSLP (4 hPa) | 44,044 | 11.08 | 3.99 | **-64.0%** | bit-exact |
| HRRR `1059 × 1799` w/ NaNs (4 hPa) | 44,033 | 11.28 | 4.07 | **-63.9%** | bit-exact |
| GFS `721 × 1440` dense (2 hPa) | 63,122 | 8.65 | 3.56 | **-58.9%** | bit-exact |

## Verification

- `cargo fmt --manifest-path rust/sharpmod-rs/Cargo.toml -- --check`
- `cargo check --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib`
- `cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib contours` (20 passed, 0 failed)
- `node packaging/change-policy.mjs main .`
