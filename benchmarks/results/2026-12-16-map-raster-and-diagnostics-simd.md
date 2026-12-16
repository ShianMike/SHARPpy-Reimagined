# Map Raster Colorization, Contours, Quantization, and Diagnostics SIMD (`2026-12-16`)

## Summary

Optimized the native map-overlay raster, browser field quantization, and derived map-diagnostic pipelines in `rust/sharpmod-rs`:

1. **Typed NumPy view snapshotting and detached kernel execution (`numeric_grid.rs`, `map_raster_bindings.rs`, `map_diagnostic_bindings.rs`)**:
   - Added `BufferView<'a>`, `broadcast_views`, `GridViews::into_owned`, and `OutputBuffer` / `output_buffer`.
   - `broadcast_views` borrows C-contiguous matching-shape and 1-element scalar NumPy slices while materializing Fortran-ordered, strided, and non-scalar broadcast views in logical row-major order once; `GridViews::into_owned` then moves already-materialized buffers without double-copying, snapshots contiguous `f32` / `f64` slices via typed `slice.to_vec()` (`f32` stays `Vec<f32>` without `f32 -> f64` upcasting), and preserves 1-element broadcast scalars.
   - All four Python bindings (`derive_map_diagnostic`, `colorize_map_field`, `draw_map_contours`, and `quantize_map_field`) drop their borrowed NumPy views after snapshotting typed owned `Grids` (plus `read_rgba` staging in `draw_map_contours`) and run the native kernels unconditionally inside `py.detach`, keeping the GIL released throughout computation so independent bridge liveness and cancellation controls are never blocked.
   - Single-precision diagnostics emit `Vec<f32>` directly (`OutputBuffer::Single`) instead of building a `Vec<f64>` and copying/truncating to `Vec<f32>` (`~15 MiB` saved).

2. **Monotonic LUT construction, slice-specialized colorization, and compact contour scanning (`map_raster.rs`)**:
   - Stored palette stops in SoA `edges: Vec<f64>` + `colors: Vec<[u8; 3]>` and replaced per-entry binary search + 3 channel divisions in `Palette::lut` with a single forward monotonic segment scan caching per-segment slopes.
   - Hoisted `BufferView` (`&[f32]` vs `&[f64]`), `stepped`, `ceiling`, and broadcast-scalar checks outside the `par_chunks_mut(4096)` inner loop in `Palette::colorize_view`.
   - Specialized `draw_contours_view` over contiguous `&[f32]` / `&[f64]` row slices using SIMD-vectorizable forward `floor(v / interval)` passes and compact `NaN`-sentinel row buffers instead of `Vec<Option<f64>>` and per-pixel `enum Buffer` dispatch.

3. **Specialized field quantization (`map_quantization.rs`)**:
   - Specialized `quantize_view` over `&[f32]` / `&[f64]` chunks (preserving exact serial `-0.0` / `+0.0` tie order), added an O(1) broadcast-scalar path, and added a zero-arithmetic `high == low` constant-field path.

4. **Hoisted SIMD map diagnostic kernels (`map_diagnostics.rs`)**:
   - Hoisted `Diagnostic` variant dispatch, precision selection, and full-slice extraction outside `par_chunks_mut(4096)` so each kernel (`Ehi`, `SurfaceLcl`, `Scp`, `Lapse`, `Stp`, `StpSurfaceLcl`, `PrecipitationType`, `ThetaE`) executes without per-cell `enum` matching or `[0.0; 7]` staging arrays.

## Paired Release Benchmark Results

Measured in paired alternating runs (`9` iterations, median reported, `cargo test --release --locked`) with 100% bit-for-bit output equivalence verified before timing:

| Workload | Baseline | Optimized | Change | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `derive_map_diagnostic` — `Ehi` (`1059 × 1799` `f32`) | 9.92 ms | 1.66 ms | **-83.2%** | 5.98× |
| `derive_map_diagnostic` — `StpSurfaceLcl` (`1059 × 1799` `f32`, 7 inputs) | 22.60 ms | 3.89 ms | **-82.8%** | 5.81× |
| `derive_map_diagnostic` — `Scp` (`1059 × 1799` `f32`, 4 inputs) | 15.49 ms | 2.88 ms | **-81.4%** | 5.38× |
| `Palette::lut(65536)` (12-stop continuous) | 0.772 ms | 0.237 ms | **-69.3%** | 3.26× |
| `Palette::colorize_view` (`1920 × 1080` `f32` stepped) | 14.49 ms | 5.81 ms | **-59.9%** | 2.49× |
| `map_quantization::quantize_view` (`1059 × 1799` `f32`) | 4.06 ms | 2.05 ms | **-49.6%** | 1.98× |
| `Palette::colorize_view` (`1920 × 1080` `f32` continuous) | 12.68 ms | 6.68 ms | **-47.3%** | 1.90× |
| `draw_contours_view` (`1059 × 1799` `f32` in-place) | 10.04 ms | 5.32 ms | **-47.0%** | 1.89× |

## Correctness & Verification

- Bit-for-bit output equivalence verified across:
  - `numeric_grid::tests::broadcast_views_borrows_c_contiguous_and_materializes_fortran_or_transposed` (verifying C-contiguous borrowing and typed `into_owned` snapshotting vs single-copy Fortran-ordered row-major materialization).
  - `map_raster::tests::optimized_lut_colorize_and_contours_match_reference_bit_for_bit` (sizes `2..=65536`, stepped & continuous, thin & thick contours, `f32` & `f64`, NaNs, and subnormal interval fallback).
  - `map_quantization::tests::specialized_quantize_matches_reference_bit_for_bit_across_constant_scalar_and_masked`.
  - `map_diagnostics::tests::specialized_evaluate_views_matches_scalar_reference_bit_for_bit` (all 8 `Diagnostic` variants across full `f32`, scalar-broadcast/mixed, and `f64` inputs).
