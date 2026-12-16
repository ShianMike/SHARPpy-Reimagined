# Benchmark Report: GeoMet Capabilities XML, Rotated Outlines, and Contour Bindings

**Date:** 2026-12-16
**Branch:** `perf/geomet-xml-and-contour-bindings`
**Crate:** `sharpmod-rs` (`rust/sharpmod-rs`)
**Profile:** `cargo test --locked --release --lib -- --test-threads=1` (7 paired alternating rounds, median reported)

## Summary of Results

| Kernel / Workload | Fixture Size | Baseline Median | Optimized Median | Wall-Time Delta | Speedup |
| --- | --- | ---: | ---: | ---: | ---: |
| `contour::label_anchors` | 40,000 contour segment midpoints (saturating 256 cells) | 553.00 µs | 138.51 µs | **-75.0%** | **3.99×** |
| `geomet_grid::parse_dimension_defaults_core` | ~230 KB WMS `GetCapabilities` XML (250 `Layer` elements) | 835.24 µs | 425.21 µs | **-49.1%** | **1.96×** |
| `geomet_grid::rotated_outline_core` | 128 samples/edge (513 perimeter `(lon, lat)` points) | 18.86 µs | 13.81 µs | **-26.8%** | **1.37×** |
| `contour::pressure_label_anchors` | 120 smoothed isobar paths × 40 vertices | 496.86 µs | 380.70 µs | **-23.4%** | **1.31×** |
| `map_contour_frame` `f64 -> f32` pressure cast | 1,000 × 1,500 MSLP grid (1,500,000 cells) | 1.67 ms | 1.42 ms | **-14.9%** | **1.17×** |

## Root Causes & Optimizations

1. **Stack Bitset Occupancy Grid in `label_anchors` (`-75.0%` / `3.99×`)**:
   - Replaced per-candidate `HashSet<(i32, i32)>` hashing over bounded `(0..=24) × (0..=12)` cells with a 6-word `[u64; 6]` stack bitset (`384 >= 25 × 13 = 325` bits), lazily allocating `HashSet` only when a coordinate falls outside those bounds.

2. **Zero-Allocation Attribute Skipping & SIMD Delimiter Scanning in `geomet_grid::parse_dimension_defaults_core` (`-49.1%` / `1.96×`)**:
   - Replaced byte-by-byte loops and per-attribute `Vec<u8>`/`String` heap allocations across non-`Dimension` elements (`OnlineResource`, `BoundingBox`, `Style`, `LegendURL`) with `memchr::memchr` / `memchr::memchr3` SIMD scanning (`skip_char_data`, `skip_quoted`, `skip_attribute_value`), reused a single `seen_attrs: Vec<&str>` scratch buffer across tags (with fallible `try_reserve`), decoded references directly as `char`, and avoided copying plain unescaped `Dimension` `name`/`default` attribute values via intermediate `Vec<u8>`.

3. **Hoisted Pole Trigonometry & Direct Output Sizing in `geomet_grid::rotated_outline_core` (`-26.8%` / `1.37×`)**:
   - Computed `north_pole_lat.to_radians().sin()` / `.cos()` once per outline instead of on all `4 * count + 1` points, and projected directly into a single pre-sized `Vec<(f64, f64)>` (with overflow-safe capped initial capacity) rather than building and transforming an intermediate `rotated` vector. Also reused trig terms (`sin_phi`, `cos_phi`, `sin_dlon`, `cos_dlon`) in `to_rotated_core`.

4. **Compact Per-Tile Level Lists in `pressure_label_anchors` (`-23.4%` / `1.31×`)**:
   - Replaced allocating 648 `HashMap<u64, ...>` tables per isobar frame with small `Vec<(u64, f64, [f64; 2])>` buckets that update the trailing matching isobar value in place before falling back to linear scan, then emit low/mid/high anchors directly without an intermediate `Vec<Label>` copy.

5. **Parallel Chunked `f64 -> f32` Pressure-Center Cast (`-14.9%` / `1.17×`)**:
   - Parallelized the `>= 65,536`-cell `f64 -> f32` conversion for `pressure_centers::detect` across 4,096-element `par_chunks_mut` slices inside `py.detach`. (`thickness_dam` was also profiled and left unchanged because `Array2::from_shape_fn` already completes in a single 6 MB allocation vs. `to_vec()` + output overhead.)

## Verification

- Verified bit-exact (`f64::to_bits()`) output equivalence across `rotated_outline_core` (`count` in `[-3, 2, 64]`), `label_anchors` (including negative exterior, exact east/north bounds `bounds.1`/`bounds.3`, and `>24`/`>12` cells), `pressure_label_anchors`, and `map_contour_frame` serial vs. 2-worker execution on `(256, 256)` and partial-chunk `(257, 257)` grids, plus XML well-formedness & entity validation against raw `<`, invalid entities, duplicate attributes, and unterminated `DOCTYPE` subsets.
