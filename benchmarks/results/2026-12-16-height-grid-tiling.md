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
  interpolation at the first matching block, compacts remaining unresolved cell
  indices into a stack `active: [u16; TILE_CELLS]` list after partial resolution
  so later levels never re-scan already-resolved cells, exits early once all
  cells in the tile resolve, and defers missing-value fills until after the
  level loop so resolved tiles write output once.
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

### Sparse-unresolved follow-up (active-index compaction)

Paired release runs on the same machine (`RAYON_NUM_THREADS=4`, `25` levels,
bitwise `f64` equality verified before timing; `21` timed iterations after `4`
warmups for kernels at `131,072` cells, `15` timed iterations after `3` warmups
for `interpolate_height_grid` bindings at `131,072` and `262,144` cells)
comparing base (`e898e95`), the initial `[bool; 2048]` resolved-flag scan
(`b54c644`), and the compacted `[u16; 2048]` active-index list:

Kernel (`131,072` cells × `25` levels, ms):

| Case | Base (`f64`) | Flag scan (`f64`) | Active list (`f64`) | Flag scan (`f32`) | Active list (`f32`) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `all_early` | 0.584 | 0.305 | 0.226 | 0.263 | 0.196 |
| `sparse_1_unres` (1/2048 unresolved) | 0.661 | 1.269 | 0.276 | 1.194 | 0.216 |
| `sparse_8_unres` (8/2048 unresolved) | 0.820 | 1.311 | 0.380 | 1.295 | 0.294 |
| `height_high` | 5.765 | 1.435 | 1.359 | 0.867 | 0.754 |
| `height_outside` | 6.156 | 1.290 | 1.216 | 0.660 | 0.594 |

End-to-end binding (`interpolate_height_grid`, `25` levels, ms):

| Cells & dtype | Case | Base | Flag scan | Active list |
| --- | --- | ---: | ---: | ---: |
| `131,072` `f64` | `all_early` | 17.099 | 16.653 | 16.456 |
| `131,072` `f64` | `sparse_1_unres` | 16.726 | 16.896 | 16.601 |
| `131,072` `f64` | `sparse_8_unres` | 18.812 | 18.626 | 17.765 |
| `131,072` `f32` | `all_early` | 14.328 | 7.915 | 9.172 |
| `131,072` `f32` | `sparse_1_unres` | 14.015 | 9.302 | 8.013 |
| `131,072` `f32` | `sparse_8_unres` | 15.208 | 10.047 | 7.534 |
| `262,144` `f64` | `all_early` | 46.297 | 33.932 | 32.437 |
| `262,144` `f64` | `sparse_1_unres` | 34.320 | 25.433 | 25.036 |
| `262,144` `f64` | `sparse_8_unres` | 31.609 | 23.117 | 21.060 |
| `262,144` `f32` | `all_early` | 32.528 | 15.513 | 14.653 |
| `262,144` `f32` | `sparse_1_unres` | 31.096 | 15.195 | 13.374 |
| `262,144` `f32` | `sparse_8_unres` | 28.788 | 12.293 | 10.741 |

## Verification

Bit-exact `f64` equivalence verified across all 8 `Precision` combinations,
NaNs, infinities, flat layers, non-monotonic inversions, and multi-chunk Python
binding reuse via:

```text
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib height_grid
```
