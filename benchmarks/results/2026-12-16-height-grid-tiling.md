# Cache-tiled height-grid interpolation and native f32 batching

Windows x64, Intel Core i5-1235U, Rust 1.99.1 (`--release`, `RAYON_NUM_THREADS=4`), base `e898e95`.

`height_grid::interpolate` previously walked `cell` outer and `level` inner
across level-major arrays with a 1 MiB stride (`131,072 * 8` bytes per level),
causing repeated cache and TLB misses on high or out-of-range targets. In
addition, `height_grid_bindings::interpolate_height_grid` allocated fresh
`f64` batch buffers on every 131,072-cell chunk, widened `f32` model layers to
`f64` under the Python GIL, and copied each chunk's returned `Vec<f64>` into
the final output.

This change:
- Processes cells in L1-resident tiles (`TILE_CELLS = 2048`) in parallel with
  `level` outer and sequential unit-stride inner loops.
- Uses a 64-cell block bracket scan (`SCAN_BLOCK = 64`) while a tile has no
  resolved cells yet, skips loading `values` on non-bracketing levels, starts
  interpolation at the first matching block, exits early once all cells in the
  tile resolve, and defers missing-value fills until after the level loop so
  resolved tiles write output once.
- Adds `interpolate_f32_into` (with typed `TargetSlice`) and `interpolate_into`
  to operate directly on native `f32` model height/value batches (exact
  bit-identical NumPy rounding) and write directly into `&mut output[first..end]`
  while reusing fallibly reserved batch buffers across chunks in
  `height_grid_bindings.rs` (50% less batch memory, zero `f32 -> f64` widening
  under the GIL, and an early fast path for `levels < 2`).

## Results

Paired alternating release runs (`25` pairs after `3` warmups, `RAYON_NUM_THREADS=4`,
`131,072` cells × `25` levels matching `2026-12-13-height-columns.md`,
bit-exact `f64` outputs verified):

| Case | Base ms | Opt (`f64`) ms | Change (`f64`) | Opt (`f32`) ms | Change (`f32`) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `height_low` | 0.473 | 0.185 | -60.8% | 0.131 | -72.4% |
| `height_high` | 3.810 | 1.092 | -71.3% | 0.610 | -84.0% |
| `height_outside` | 4.007 | 0.968 | -75.8% | 0.557 | -86.1% |

## Verification

Bit-exact `f64` equivalence verified across all 8 `Precision` combinations,
NaNs, infinities, flat layers, non-monotonic inversions, and multi-chunk Python
binding reuse via:

```text
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib height_grid
```
