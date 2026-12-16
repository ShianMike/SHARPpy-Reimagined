# Bicubic Map Reprojection Optimization (`2026-12-16`)

## Summary

Optimized all four native-to-map Catmull-Rom bicubic reprojection paths in `rust/sharpmod-rs/src/map_raster/reproject.rs` (`regular_global`, `regional`, `regular_global_ptype`, `regional_ptype`):

1. **Bounded, fallible column mapping (`GlobalColumns`) & hoisted row weights**:
   - For multi-row frames (`height >= 4` and `width <= 4_096`), fallibly reserves (`try_reserve_exact`, `<= 320 KiB`) wrapped 4-column indices `[x0, left, right, x3]`, Catmull-Rom `wx` weights, and `near_x` once per output column after the output buffer is allocated. Single-row, wider, or memory-constrained calls fall back automatically to zero-allocation `OnTheFly` per-column evaluation.
   - Hoists `wy = catmull_rom_weights(ty)` once per output row.

2. **Separable vertical collapse for scalar `regular_global` (bounded fallible scratch)**:
   - Evaluates scalar bicubic sums in column-outer / row-inner order (`sum_ux (sum_uy s(ux, uy) * wy[uy]) * wx[ux]`), preserving exact non-finite propagation even at zero weights and keeping `regular_global` and `regional` bit-for-bit consistent between contiguous and strided layouts (`<= 1` ULP vs row-outer reference).
   - For contiguous global grids (`columns <= 16_384`, `columns <= cells`, and `touched_count < 3 * width`), fallibly reserves (`try_reserve_exact`) touched column runs and a per-worker reusable `col_y` buffer (`<= 128 KiB`), falling back to zero-scratch direct row evaluation if reservation fails.

3. **Decoded 4-column sliding stencil cache with exact row-outer accumulation for `regular_global_ptype` and `regional_ptype`**:
   - Preserves the baseline row-outer 16-term accumulation order (`cubic += rate * wx[ux] * wy[uy]`) across all global, regional, contiguous, strided, and boundary-extrapolated precipitation-type paths so outputs are bit-exact (`0` ULP) with the baseline and wet/missing decisions at `scale.floor` never flip to `NoData`.
   - Eliminates the 16× per-pixel closure branch in `regular_global_ptype` by maintaining the `[[f64; 4]; 4]` decoded rate window outside the inner loop over contiguous row slices, reusing already-decoded inner corners on fresh reloads, and extending the constant-inner-square shortcut to boundary rows and `regional_ptype`.

4. **Contiguous slice fast paths, constant-square shortcuts, and `alloc_zeroed` outputs**:
   - Uses contiguous `&[f32]` / `&[f64]` chunked slices (`par_chunks_mut(4096)`) for `regional` and `regional_ptype`, reading 4×4 stencils directly from four 4-element row slices and reusing the 4 decoded inner rates in `regional_ptype`.
   - Replaces serial `vec![f32::NAN; cells]` page-fault initialization with `vec![0.0_f32; cells]` (`alloc_zeroed`, parallel lazy faulting) with explicit `f32::NAN` writes for out-of-domain, dry, or missing pixels.

## Paired Release Benchmark Results

Measured in paired alternating runs (`9` iterations after warmup, median reported, `cargo test --release --locked`) on realistic `1920 × 1080` map frames:

| Workload | Baseline | Optimized | Change | Speedup | Max `f32` ULP diff |
| --- | ---: | ---: | ---: | ---: | ---: |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` global | 8.62 ms | 5.68 ms | **-34.2%** | 1.52× | 1 |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` CONUS | 7.81 ms | 4.89 ms | **-37.4%** | 1.60× | 0 (`<= 1`) |
| `regional` — HRRR `1059 × 1799` → `1920 × 1080` | 12.66 ms | 10.11 ms | **-20.1%** | 1.25× | 1 |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` global | 7.06 ms | 5.38 ms | **-23.7%** | 1.31× | 0 (bit-exact) |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` CONUS | 6.18 ms | 4.48 ms | **-27.6%** | 1.38× | 0 (bit-exact) |
| `regional_ptype` — HRRR `1059 × 1799` → `1920 × 1080` | 15.21 ms | 9.87 ms | **-35.1%** | 1.54× | 0 (bit-exact) |

## Correctness & Verification

- Extracted unit tests into `rust/sharpmod-rs/src/map_raster/reproject/tests.rs` and verified:
  - Exact `f32::to_bits()` parity between contiguous C-order fast paths and Fortran-ordered (`as_slice() == None`) fallback paths across `regular_global` (separable global, separable zoomed, downsampled direct, and `OnTheFly` wide frames), `regional` (multi-chunk `> 4_096` cells covering interior, boundary, and out-of-domain pixels), `regular_global_ptype`, and `regional_ptype` (including signed zero constant squares with `floor = 0.0`).
  - Exact row-outer precipitation floor wet/missing decision preservation (`precipitation_floor_decision_matches_row_outer_reference_across_all_paths`) across contiguous and strided global (`Cached` and `OnTheFly`), regional, and boundary-extrapolated paths.
  - Bounded global column stencils and scratch fallback parity (`bounded_global_column_stencils_and_scratch_fallbacks_preserve_exact_outputs`), plus `<= 1` ULP `f32` scalar equivalence and exact NaN footprints against the 16-term row-outer reference across interior, boundary, and antimeridian-wrapped cells.
