# Bicubic Map Reprojection Optimization (`2026-12-16`)

## Summary

Optimized all four native-to-map Catmull-Rom bicubic reprojection paths in `rust/sharpmod-rs/src/map_raster/reproject.rs` (`regular_global`, `regional`, `regular_global_ptype`, `regional_ptype`):

1. **Bounded, fallible column mapping (`GlobalColumns`) & hoisted row weights**:
   - For multi-row frames (`height >= 4` and `width <= 4_096`), fallibly reserves (`try_reserve_exact`, `<= 320 KiB`, tracked under the process-wide `8 MiB` `MAX_GLOBAL_OPTIONAL_BYTES` optional budget) wrapped 4-column indices `[x0, left, right, x3]`, Catmull-Rom `wx` weights, and `near_x` once per output column after the output buffer is allocated. Single-row, wider, or memory-constrained calls fall back automatically to zero-allocation `OnTheFly` per-column evaluation.
   - Hoists `wy = catmull_rom_weights(ty)` once per output row.

2. **Separable vertical collapse for scalar `regular_global` with exact row-outer parity (bounded fallible scratch)**:
   - Collapses touched columns vertically (`sum_uy s(ux, uy) * wy[uy]`) and guards the horizontal dot product with a conservative binary64 rounding bound (`64 * f64::EPSILON * row_max_abs`), recomputing the 16-term row-outer sum whenever `[cubic - bound, cubic + bound]` straddles zero (including `-0.0` when `bound == 0.0`) or any `f32` rounding boundary so `regular_global` and `regional` stay bit-exact (`0` ULP) across contiguous-with-scratch, direct, strided, and baseline row-outer paths.
   - For contiguous global grids (`columns <= 16_384`, `columns <= cells`, and `touched_count < 3 * width`), fallibly reserves (`try_reserve_exact` within `MAX_GLOBAL_OPTIONAL_BYTES`) touched column runs and a per-worker reusable `col_y` buffer (`<= 128 KiB`), falling back to zero-scratch direct row evaluation if reservation fails.

3. **Decoded 4-column sliding stencil cache with exact row-outer accumulation for `regular_global_ptype` and `regional_ptype`**:
   - Preserves the baseline row-outer 16-term accumulation order (`cubic += rate * wx[ux] * wy[uy]`) across all global, regional, contiguous, strided, and boundary-extrapolated precipitation-type paths so outputs are bit-exact (`0` ULP) with the baseline and wet/missing decisions at `scale.floor` never flip to `NoData`.
   - Eliminates the 16× per-pixel closure branch in `regular_global_ptype` by maintaining the `[[f64; 4]; 4]` decoded rate window outside the inner loop over contiguous row slices, reusing already-decoded inner corners on fresh reloads, and extending the constant-inner-square shortcut to boundary rows and `regional_ptype`.

4. **Contiguous slice fast paths, constant-square shortcuts, and fallible output reservation**:
   - Uses contiguous `&[f32]` / `&[f64]` chunked slices (`par_chunks_mut(4096)`) for `regional` and `regional_ptype`, reading 4×4 stencils directly from four 4-element row slices and reusing the 4 decoded inner rates in `regional_ptype`.
   - Allocates output frames via fallible `Vec::try_reserve_exact(cells)` reservation (mapping capacity failures to `ReprojectError::OutOfMemory` / Python `MemoryError` rather than aborting) followed by `resize(cells, 0.0_f32)`, with explicit `f32::NAN` writes for out-of-domain, dry, or missing pixels.

## Paired Release Benchmark Results

### Initial Series (`e9ef28a` vs baseline `e898e95`, following initial `b9dae7b` run)

Measured at revision `e9ef28a` (updating the initial `b9dae7b` optimization run against baseline `e898e95`, prior to `ac75bb8`/`4a13f6d` replacing `vec![0.0_f32; cells]` with fallible `try_reserve_exact` + `resize(cells, 0.0_f32)` and adding the `0`-ULP scalar midpoint recomputation guard) in paired alternating runs (`9` iterations after warmup, median reported, `cargo test --release --locked`) on `1920 × 1080` map frames:

| Workload | Baseline (`e898e95`) | Optimized (`e9ef28a`) | Change | Speedup | Max `f32` ULP diff |
| --- | ---: | ---: | ---: | ---: | ---: |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` global | 8.62 ms | 5.68 ms | **-34.2%** | 1.52× | 1 |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` CONUS | 7.81 ms | 4.89 ms | **-37.4%** | 1.60× | 0 (`<= 1`) |
| `regional` — HRRR `1059 × 1799` → `1920 × 1080` | 12.66 ms | 10.11 ms | **-20.1%** | 1.25× | 1 |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` global | 7.06 ms | 5.38 ms | **-23.7%** | 1.31× | 0 (bit-exact) |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` CONUS | 6.18 ms | 4.48 ms | **-27.6%** | 1.38× | 0 (bit-exact) |
| `regional_ptype` — HRRR `1059 × 1799` → `1920 × 1080` | 15.21 ms | 9.87 ms | **-35.1%** | 1.54× | 0 (bit-exact) |

### Post-Hardening Spot-Check (`4a13f6d`+ vs baseline `e898e95`)

Rerun in paired alternating `--release` runs (`9` iterations after warmup, median reported) after adding fallible `try_reserve_exact` + `resize(cells, 0.0_f32)` output reservation and the `0`-ULP scalar midpoint recomputation guard (`4a13f6d`+; note that baseline `regular_global` in `e898e95` used `vec![0.0; cells]` lazy `alloc_zeroed` page faulting whereas `allocate_output_frame` now eagerly zero-fills after `try_reserve_exact` so OOM fails fallibly instead of aborting):

| Workload | Baseline (`e898e95`) | Hardened (`4a13f6d`+) | Change | Speedup | Max `f32` ULP diff |
| --- | ---: | ---: | ---: | ---: | ---: |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` global | 6.69 ms | 7.86 ms | +17.3% | 0.85× | 0 (bit-exact) |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` CONUS | 6.63 ms | 6.18 ms | **-6.7%** | 1.07× | 0 (bit-exact) |
| `regional` — HRRR `1059 × 1799` → `1920 × 1080` | 13.19 ms | 11.93 ms | **-9.6%** | 1.11× | 0 (bit-exact) |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` global | 9.29 ms | 8.44 ms | **-9.2%** | 1.10× | 0 (bit-exact) |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` CONUS | 7.00 ms | 6.89 ms | **-1.7%** | 1.02× | 0 (bit-exact) |
| `regional_ptype` — HRRR `1059 × 1799` → `1920 × 1080` | 16.17 ms | 12.21 ms | **-24.5%** | 1.33× | 0 (bit-exact) |

## Correctness & Verification

- Extracted unit tests into `rust/sharpmod-rs/src/map_raster/reproject/tests.rs` and verified:
  - Exact `f32::to_bits()` parity between contiguous C-order fast paths and Fortran-ordered (`as_slice() == None`) fallback paths across `regular_global` (separable global, separable zoomed, downsampled direct, and `OnTheFly` wide frames), `regional` (multi-chunk `> 4_096` cells covering interior, boundary, and out-of-domain pixels), `regular_global_ptype`, and `regional_ptype` (including signed zero constant squares with `floor = 0.0`).
  - Exact row-outer precipitation floor wet/missing decision preservation (`precipitation_floor_decision_matches_row_outer_reference_across_all_paths`) across contiguous and strided global (`Cached` and `OnTheFly`), regional, and boundary-extrapolated paths.
  - Bounded global column stencils and scratch fallback parity (`bounded_global_column_stencils_and_scratch_fallbacks_preserve_exact_outputs`), process-wide `8 MiB` optional-memory exhaustion and fallible output-allocation OOM handling (`optional_memory_budget_exhaustion_falls_back_cleanly_with_identical_outputs`, `fallible_output_allocation_returns_oom_without_aborting`), and `0`-ULP bit-exact `f32` scalar equivalence (including cancellation, `f32` rounding midpoints, and signed-zero `tx = ty = 0.0` stencils in `scalar_cancellation_and_rounding_midpoint_stencils_match_row_outer_reference`) plus exact NaN footprints against the 16-term row-outer reference across interior, boundary, and antimeridian-wrapped cells.
