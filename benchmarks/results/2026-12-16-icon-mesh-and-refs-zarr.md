# Benchmark: ICON Global Mesh Remapping & NOAA SPC REFS Zarr Kernels

Date: 2026-12-16
Branch: `perf/icon-mesh-and-refs-zarr`
Base: `main` (`e898e95`)
Profile: `cargo test --locked --release --lib` (Windows x86_64, Rust 1.99.1)

## Bottlenecks Identified

1. **ICON Native Global Mesh Remapping (`rust/sharpmod-rs/src/icon_mesh.rs`)**:
   - `nearest_indices` previously validated coordinates and located polar cells in a single-threaded loop over all `2,949,120` ICON cells, allocated a `94.4 MiB` `Vec<Cell>`, and then inside `fill_dense_rows` performed a second single-threaded pass allocating and regrowing `1,441` separate `Vec<(u16, u32)>` row buckets (`~36 MiB` additional peak memory).
   - During parallel row queries (`2880 × 1441` = `4,150,080` target points), every row allocated two heap `Vec`s (`2,878` allocations), performed random indirect lookups (`&cells[index as usize]`) across the `94.4 MiB` array, and executed `j = x % WIDTH` integer division plus redundant vertical delta math on every candidate column (`~80M` inner-loop checks).
2. **SPC REFS Zarr Decoding & Field Synthesis (`rust/sharpmod-rs/src/model_map_fields/refs_zarr.rs`)**:
   - `decode_cells`, `encode_qpf_ptype`, and `refs_mean_thickness` evaluated `1,059 × 1,799` (`1,905,141`) cells serially per chunk (with 2-D `(row, col)` indexing and single-threaded `NAN` buffer initialization), while holding the Python GIL across `encode_qpf_ptype` and `refs_mean_thickness`.

## Optimizations

- **Unified In-Place CSR Row Bands & SoA Row-Band Search (`icon_mesh.rs`)**:
  - Packed `col: u16` into `Cell`'s existing trailing padding (`size_of::<Cell>() == 32` unchanged) so CSR row bands and the KD-tree fallback share a single `Vec<Cell>` allocation with zero copying and `~30 MiB` lower peak RAM (`~116.6 MiB` build peak / `~111.0 MiB` query peak vs `~147 MiB` on `main`).
  - Parallelized coordinate validation, polar cell selection (preserving lowest-index ties and earliest error reporting), and row histogramming in `65,536`-cell chunks, followed by balanced cell-count 16-strip parallel scattering into `Vec<Cell>`.
  - Replaced per-row heap allocations, indirect `&cells[index]` chases, and `% WIDTH` divisions with 16-row Rayon bands using stack-resident Structure-of-Arrays (`targets_x`, `targets_y`, `best_dist`, `best_idx`), hoisted `dz2 = (sin_lat - cz)^2`, and split wraparound longitude windows into at most two contiguous slices.
- **Parallel Contiguous REFS Zarr Kernels & GIL Release (`refs_zarr.rs`)**:
  - Parallelized `decode_cells` (`<f4`, `<f2`, `|u1`), `encode_qpf_ptype`, and `refs_mean_thickness` across `16,384`-cell Rayon chunks over zero-initialized (`alloc_zeroed`) buffers faulted in parallel across workers, and detached from the Python GIL during `encode_qpf_ptype` and `refs_mean_thickness`.

## Paired Alternating `--release` Benchmarks & Equivalence

All benchmarks verified **100% bit-exact output equivalence** (`Vec<u32>` equality across all `4,150,080` ICON output cells and `f32::to_bits` equality across all `1,905,141` REFS Zarr cells, including `NaN` masks and dateline/polar tie-breaking) before timing alternating baseline/optimized rounds:

| Workload | Grid / Input Size | Baseline Median | Optimized Median | Delta | Speedup | Equivalence |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `icon_mesh::nearest_indices` | `2,949,120` cells → `2880 × 1441` | `217.072 ms` | `109.149 ms` | `-49.7%` | `1.99×` | Bit-exact (`4,150,080` `u32`s) |
| `refs_zarr::refs_mean_thickness` | `1059 × 1799` (`1.91M` cells) | `78.558 ms` | `11.026 ms` | `-86.0%` | `7.13×` | Bit-exact (`f32::to_bits`) |
| `refs_zarr::encode_qpf_ptype` | `1059 × 1799` (`1.91M` cells) | `21.748 ms` | `4.160 ms` | `-80.9%` | `5.23×` | Bit-exact (`f32::to_bits`) |
| `refs_zarr::decode_cells` (`<f2`) | `1059 × 1799` (`3.81 MiB` raw) | `3.770 ms` | `2.260 ms` | `-40.0%` | `1.67×` | Bit-exact (`f32::to_bits`) |
| `refs_zarr::decode_cells` (`<f4`) | `1059 × 1799` (`7.62 MiB` raw) | `3.351 ms` | `2.279 ms` | `-32.0%` | `1.47×` | Bit-exact (`f32::to_bits`) |
