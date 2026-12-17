# Wave F Paired Release Benchmark Results (`rust/weather-core`)

- **Date:** 2026-12-17
- **Branch:** `perf/map-fields-forecast-and-uwyo-levels`
- **Baseline commit:** `e898e956` (`origin/main`)
- **Toolchain & host:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `12th Gen Intel(R) Core(TM) i5-1235U`, Windows x86_64, `cargo test --release --locked --manifest-path rust/weather-core/Cargo.toml --lib -- <target> --ignored --nocapture --test-threads=1`
- **Methodology:** 7 interleaved alternating pairs (`AB` / `BA`) after warmups with `std::hint::black_box`, comparing pre-change `e898e956` inline logic against the updated implementations on identical synthetic inputs (exact output equality asserted prior to timing). Medians and `[min..max]` ranges are reported.

## Summary Table

| Kernel | Workload | Baseline Median [Min..Max] | Optimized Median [Min..Max] | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `parse_wgrib_inventory` | 1,800 monotonic rows (every 5th split into `.1`/`.2`) x 200 | 172.995 ms [149.068..226.224] | 129.094 ms [123.098..154.355] | **1.34x** |
| `parse_wgrib_inventory` | 1,800 reversed non-monotonic rows (fallback) x 200 | 168.775 ms [160.700..175.946] | 150.097 ms [145.980..157.578] | **1.12x** |
| `merge_map_ranges_bounded` | 1,800 sorted ranges (`slack=65536`, `max=1048576`) x 5,000 | 215.899 ms [195.215..230.582] | 208.826 ms [200.987..216.806] | **1.03x** |
| `merge_map_ranges_bounded` | 1,800 reversed unsorted ranges (`slack=65536`, `max=1048576`) x 2,000 | 147.727 ms [128.075..152.334] | 141.129 ms [131.486..149.209] | **1.05x** |
| `highest_risk_states` | CONUS multi-state outlook (`[-102,-88,31,42]` rank 3, `[-89,-78,29,36]` rank 2) x 200 | 2967.421 ms [2899.136..3148.914] | 172.764 ms [169.936..178.236] | **17.18x** |
| `highest_risk_states` | Gulf coastal/fallback box (`[-89.5,-83.5,27.5,29.0]`, rank 1) x 500 | 1849.175 ms [1796.213..1950.458] | 887.286 ms [874.831..923.090] | **2.08x** |
| `validate_ring` | 12-vertex convex ellipse (small ring path) x 20,000 | 11.041 ms [7.678..12.245] | 8.104 ms [7.647..8.577] | **1.36x** |
| `validate_ring` | 220-vertex convex ellipse (sweep-and-prune path) x 2,000 | 98.408 ms [92.220..110.513] | 16.672 ms [13.696..19.063] | **5.90x** |
| `ordered_indices` | 400 strictly decreasing pressure / increasing height levels x 20,000 | 522.577 ms [518.279..529.786] | 40.138 ms [38.031..41.341] | **13.02x** |
| `ordered_indices` | 400 reversed levels + every-20th duplicate pressure & 120 m inversion x 10,000 | 432.491 ms [422.737..446.758] | 150.152 ms [135.075..156.985] | **2.88x** |

Post-optimization warm throughput on end-to-end 6-level `build_forecast(ForecastProduct::Cat, &[high_source])` (12-vertex rank-5 ring generating 5 editable contours via `add_source_coverage`, `editable::points`, and `world_parts`) measured **50.398 ms [47.138..54.169]** per 100 calls (~0.50 ms per build).

## Summary of Changes

- [`rust/weather-core/src/map_fields.rs`](../../rust/weather-core/src/map_fields.rs): Eliminated per-message `HashMap` construction on monotonic wgrib2 inventories (retaining exact fallback for non-monotonic or interleaved duplicate offsets), pre-sized `rows` (capped at `4,096`), guarded ASCII fast-trim `(0x21..0x7f)` for UTF-8 parity, parsed ASCII offset bytes in one pass via `parse_ascii_u64` / `split_once(':')`, and skipped intermediate `ordered` allocation + sort in `merge_map_ranges_bounded` when offsets are already non-decreasing.
- [`rust/weather-core/src/spc_outlook/forecast/geometry.rs`](../../rust/weather-core/src/spc_outlook/forecast/geometry.rs), [`rust/weather-core/src/spc_outlook/forecast.rs`](../../rust/weather-core/src/spc_outlook/forecast.rs), and [`rust/weather-core/src/spc_outlook/forecast/editable.rs`](../../rust/weather-core/src/spc_outlook/forecast/editable.rs): Fused world-unwrap and bounds passes in `validate_ring` with exact pre-allocation, deferred stack `EdgeBox` sweep allocation exclusively to the `n > 16` sweep-and-prune branch while preserving `consec_err` + earlier-edge intersection precedence, deduplicated `clip_to_window` winner selection without cloning unclipped losing candidates in `editable::points`, and eliminated redundant final-rung clones in `add_source_coverage`.
- [`rust/weather-core/src/spc_outlook/affected_areas.rs`](../../rust/weather-core/src/spc_outlook/affected_areas.rs): Added a zero-allocation strict interior even-odd point-in-polygon certificate (`CERT_MARGIN_SQ = 1.0e-5`, bounded to finite geographic coordinates) across five overlap bounding-box probes before falling back to full `i_overlay` polygon clipping.
- [`rust/weather-core/src/uwyo/levels.rs`](../../rust/weather-core/src/uwyo/levels.rs): Added an `O(n)` zero-sort fast path when pressures are strictly decreasing and reported heights strictly increasing, and eliminated repeated per-comparison `completeness` recomputation on distinct pressures, stable merge scratch allocations, and `Option<usize>` backpointer overhead on the general path.
