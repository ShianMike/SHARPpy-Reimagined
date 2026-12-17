# Wave F Paired Release Benchmark Results (`rust/weather-core`)

- **Date:** 2026-12-17
- **Branch:** `perf/map-fields-forecast-and-uwyo-levels`
- **Build Profile:** `cargo test --release --locked --manifest-path rust/weather-core/Cargo.toml --lib -- <target> --ignored --nocapture --test-threads=1`
- **Methodology:** 5 interleaved alternating runs after warmups against the pre-change inline baseline on identical inputs; median reported (`parity verified before timing`).

## Summary Table

| Kernel | Workload | Baseline Median | Optimized Median | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `parse_wgrib_inventory` | 1,800 rows x 200 | 105.419 ms | 79.269 ms | **1.33x** |
| `merge_map_ranges_bounded` | 1,800 sorted ranges x 5,000 | 128.240 ms | 123.661 ms | **1.04x** |
| `highest_risk_states` | CONUS multi-state outlook x 200 | 2076.119 ms | 113.453 ms | **18.30x** |
| `validate_ring` | 220-vertex polygon x 2,000 | 58.306 ms | 10.299 ms | **5.66x** |
| `ordered_indices` (fast path) | 400 monotonic levels x 20,000 | 358.088 ms | 25.798 ms | **13.88x** |
| `ordered_indices` (general path) | 400 reversed levels + duplicates + inversions x 10,000 | 277.152 ms | 106.666 ms | **2.60x** |

## Summary of Changes

- [`rust/weather-core/src/map_fields.rs`](../../rust/weather-core/src/map_fields.rs): Eliminated per-message `HashMap` construction on monotonic wgrib2 inventories (retaining exact fallback for non-monotonic or interleaved duplicate offsets), pre-sized `rows`, parsed ASCII offset bytes in one pass, and skipped intermediate `ordered` allocation + sort in `merge_map_ranges_bounded` when offsets are already non-decreasing.
- [`rust/weather-core/src/spc_outlook/forecast/geometry.rs`](../../rust/weather-core/src/spc_outlook/forecast/geometry.rs), [`rust/weather-core/src/spc_outlook/forecast.rs`](../../rust/weather-core/src/spc_outlook/forecast.rs), and [`rust/weather-core/src/spc_outlook/forecast/editable.rs`](../../rust/weather-core/src/spc_outlook/forecast/editable.rs): Fused world-unwrap and bounds passes in `validate_ring` with exact pre-allocation, replaced quadratic all-pairs intersection checks above 16 vertices with stack-allocated X-sorted sweep-and-prune while preserving exact error precedence, skipped cloning unclipped losing candidate shapes in `editable::points`, and moved final-rung `world_parts` buffers in `add_source_coverage`.
- [`rust/weather-core/src/spc_outlook/affected_areas.rs`](../../rust/weather-core/src/spc_outlook/affected_areas.rs): Added a zero-allocation strict interior even-odd point-in-polygon certificate (`CERT_MARGIN_SQ = 1e-5`) across five overlap bounding-box probe points before falling back to full `i_overlay` polygon clipping.
- [`rust/weather-core/src/uwyo/levels.rs`](../../rust/weather-core/src/uwyo/levels.rs): Added an `O(n)` zero-sort fast path when pressures are strictly decreasing and reported heights strictly increasing, and eliminated per-tie `completeness` hashing, stable merge scratch allocations, and `Option<usize>` backpointer overhead on the general path.
