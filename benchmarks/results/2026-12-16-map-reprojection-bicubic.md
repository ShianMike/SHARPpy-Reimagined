# Bicubic Map Reprojection Optimization (`2026-12-16`)

## Summary

Optimized all four native-to-map Catmull-Rom bicubic reprojection paths in `rust/sharpmod-rs/src/map_raster/reproject.rs` (`regular_global`, `regional`, `regular_global_ptype`, `regional_ptype`):

1. **Precomputed column mapping (`GlobalColumn`) & hoisted row weights**:
   - Precomputes wrapped 4-column indices `[x0, left, right, x3]`, Catmull-Rom `wx` weights, and `near_x` once per output column instead of recomputing two `% columns` divisions and `catmull_rom_weights(tx)` per output pixel.
   - Hoists `wy = catmull_rom_weights(ty)` once per output row.

2. **Separable vertical collapse for `regular_global` (bounded scratch)**:
   - Evaluates bicubic sums in consistent column-outer / row-inner order (`sum_ux (sum_uy s(ux, uy) * wy[uy]) * wx[ux]`), preserving exact non-finite propagation even at zero weights and keeping `regular_global`, `regional`, `regular_global_ptype`, and `regional_ptype` bit-for-bit mutually consistent.
   - For contiguous global grids (`columns <= 65_536` and `touched_count < 3 * width`), collapses only the touched column runs once per output row into a per-worker reusable `col_y` buffer (`<= 512 KiB`), reducing each output pixel from 16 2-D `ndarray` lookups + 32 multiplies to 4 L1-resident loads + 4 FMAs.

3. **Collapsed 4-column sliding cache for `regular_global_ptype`**:
   - Replaces the `[[f64; 4]; 4]` stencil + 16× per-pixel branch check inside the inner closure with a single `[f64; 4]` vertically collapsed rate window updated at most once per wet non-constant pixel, using contiguous row slices and extending the constant-inner-square shortcut to boundary rows.

4. **Contiguous slice fast paths, constant-square shortcuts, and `alloc_zeroed` outputs**:
   - Uses contiguous `&[f32]` / `&[f64]` chunked slices (`par_chunks_mut(4096)`) for `regional` and `regional_ptype`, reading 4×4 stencils directly from four 4-element row slices (and reusing the 4 decoded inner rates in `regional_ptype` plus the constant-inner-square fast path).
   - Replaces serial `vec![f32::NAN; cells]` page-fault initialization with `vec![0.0_f32; cells]` (`alloc_zeroed`, parallel lazy faulting) with explicit `f32::NAN` writes for out-of-domain, dry, or missing pixels.

## Paired Release Benchmark Results

Measured in paired alternating runs (`9` iterations, median reported, `cargo test --release --locked`) on realistic `1920 × 1080` map frames:

| Workload | Baseline | Optimized | Change | Speedup | Max `f32` ULP diff |
| --- | ---: | ---: | ---: | ---: | ---: |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` global | 8.18 ms | 4.14 ms | **-49.4%** | 1.98× | 1 |
| `regular_global` — GFS `721 × 1440` → `1920 × 1080` CONUS | 7.03 ms | 3.90 ms | **-44.6%** | 1.80× | 1 |
| `regional` — HRRR `1059 × 1799` → `1920 × 1080` | 12.69 ms | 8.91 ms | **-29.8%** | 1.42× | 0 (bit-exact) |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` global | 6.11 ms | 4.30 ms | **-29.6%** | 1.42× | 1 |
| `regular_global_ptype` — GFS `721 × 1440` → `1920 × 1080` CONUS | 6.61 ms | 3.84 ms | **-41.9%** | 1.72× | 1 |
| `regional_ptype` — HRRR `1059 × 1799` → `1920 × 1080` | 11.46 ms | 6.48 ms | **-43.4%** | 1.77× | 0 (bit-exact) |

## Correctness & Verification

- Extracted unit tests into `rust/sharpmod-rs/src/map_raster/reproject/tests.rs` and added `contiguous_and_strided_fast_paths_match_bit_for_bit_across_all_modes` verifying:
  - Exact `f32::to_bits()` parity between contiguous C-order fast paths and Fortran-ordered (`as_slice() == None`) fallback paths across `regular_global` (separable global, separable zoomed, and downsampled direct), `regional`, `regular_global_ptype`, and `regional_ptype` (including signed zero constant squares with `floor = 0.0`).
  - `<= 1` ULP `f32` equivalence and exact NaN footprints against the original 16-term `sample * wx * wy` reference across interior, boundary, and antimeridian-wrapped cells.
