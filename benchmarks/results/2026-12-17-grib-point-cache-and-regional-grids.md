# Benchmark Results — GRIB Point Cache, Record Assembly, and Regional Grids (Wave S)

- **Date:** 2026-12-17
- **Branch:** `perf/grib-point-cache-and-regional-grids`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic inputs using `std::hint::black_box`, comparing `e898e956` reference logic against the optimized Wave S implementations. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired timing functions stripped cleanly prior to committing (`running -- <harness>` on the committed branch executes `0` tests).

## Results Summary (Descending Speedup)

| Benchmark | Workload | Base Median | Opt Median | Speedup | Pair Wins |
| --- | --- | ---: | ---: | ---: | ---: |
| `grefs_grid::prefilter_40_grib2` | Scan 40 real GRIB2 records for a non-matching `parameterNumber` via ecCodes multi-handle vs GRIB2 Section 4 prefilter | `16.3401 ms` | `0.0013 ms` | `12569.31x` | `7/7` |
| `grid_points::lru_cache_15000_ops` | 15,000 mixed LRU `get`/`insert` lookups across a 256-entry `GridPointCache` | `7.4118 ms` | `0.5478 ms` | `13.53x` | `7/7` |
| `grib::classify_fields_4000` | 4,000 GRIB short-name / level-type / surface classifications (`400 × 10` field patterns) | `0.5774 ms` | `0.1993 ms` | `2.90x` | `7/7` |
| `grib::e2e_assembler_100_columns` | Insert + assemble 100 columns × 45 pressure levels × 6 fields without vorticity | `0.5682 ms` | `0.3413 ms` | `1.66x` | `7/7` |

> Notes:
> - Candidate optimizations measuring `< 1.05x` during initial paired `--release` benchmarking (`EccodesApi::with_string_slice` at `0.99x` over FFI and `ProbabilityGrid::reproject` at `1.04x` dominated by `reproject::regional`) were reverted to `e898e956` before writing this report.
> - In `grib::e2e_assembler_100_columns`, the baseline reference only constructs missing-field diagnostics and scans vorticity across inserted levels, whereas the optimized path runs full `RecordAssembler::assemble` (building the full `COLUMN_COUNT × 45` matrix in addition to `.last()` fast hit, `reserve(64)`, stack missing-field checks, and `!self.saw_vorticity` short-circuit) and still wins `7/7` pairs at `1.66x`.

## Raw 7-Sample Timings (ms)

- `grefs_grid::prefilter_40_grib2`:
  - `base`: `[17.1067, 16.2042, 15.4169, 15.9371, 16.3401, 16.3899, 16.4741]`
  - `opt`: `[0.0014, 0.0006, 0.0019, 0.0006, 0.0013, 0.0006, 0.0013]`
- `grid_points::lru_cache_15000_ops`:
  - `base`: `[7.3305, 7.4118, 7.1014, 7.2524, 7.6507, 8.0702, 8.0084]`
  - `opt`: `[0.5478, 0.5328, 0.5157, 0.5454, 0.5735, 0.5593, 0.5806]`
- `grib::classify_fields_4000`:
  - `base`: `[0.5748, 0.5780, 0.5656, 0.5774, 0.5761, 0.5787, 0.5830]`
  - `opt`: `[0.2006, 0.1993, 0.1988, 0.2019, 0.1982, 0.1990, 0.2076]`
- `grib::e2e_assembler_100_columns`:
  - `base`: `[0.5750, 0.5707, 0.5659, 0.5633, 0.5658, 0.5682, 0.5684]`
  - `opt`: `[0.3458, 0.3411, 0.3437, 0.3380, 0.3413, 0.3441, 0.3409]`

## Memory & Allocation Tradeoffs

- `grib/grid_points.rs`: Replaces `VecDeque` `O(n)` removal + linear scan with an `O(1)` 256-slot intrusive doubly-linked LRU (`Vec<LruNode>`, `u16` links, compile-time `GRID_POINT_CACHE_MAX < NONE as usize` guard, `~12 KB` bounded node vector) and `HashMap<PointKey, u16>`, plus branchless `hex_nibble` MD5 decoding.
- `grib/grefs_grid.rs`: `grefs_message_lacks_parameter` validates full WMO GRIB2 section ordering (`0->1->[2]->3->4->5->6->7`, `7->2|3|4`) and minimum section lengths before skipping ecCodes handle decoding (`0` heap allocations); any unexpected template, target outside `0..=254`, or malformed structure falls back conservatively to ecCodes. `ALL_GRID_INDEXES` (`OnceLock<Box<[c_int]>>`) retains `95 KB` once on first GREFS decode to eliminate per-record index and value buffer reallocations via `get_elements_into`.
- `grib.rs`, `grib/messages.rs`, and `grib/area/columns.rs`: Reuses stacked `[u8; 32]` scratch buffers in `lower_ascii_token` (`classify_field`, `pressure_hpa`, `classify_surface_field`), caches `(Vec<GridPoint>, Vec<c_int>)` per `grid_key`, reuses `values: Vec<f64>` across `get_elements_into` calls, short-circuits `surface_relative_vorticity` / column vorticity loops when `!saw_vorticity`, avoids linear `.position()` scans via `.last()` checks on grouped pressure levels, pre-reserves `64` level slots once, and replaces `Vec<&'static str>` error collection with a stack `[&str; 5]`.
