# Benchmark Results — Tauri Cached Catalogs, Session Cache Recovery, and Clipboard Cache Cleanup (Wave Q)

- **Date:** 2026-12-17
- **Branch:** `perf/tauri-session-clipboard-and-ops`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path src-tauri/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no ignored or extra benchmark targets remain in crate sources. Notice a candidate `[u64; 17]` bitset / stack-slice refactor in `src-tauri/src/dto/models.rs` measured below `1.05x` (`0.44x` isolated: `0.2737 ms` base vs `0.6259 ms` opt; `0.83x` e2e) because full 385-hour bitset population exceeded the baseline short-circuit checks; `src-tauri/src/dto/models.rs` was therefore reverted cleanly to `e898e956`.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `session_cache::scan_and_verify_tree` | `200`-file nested session directory reparse-point & file verification (`no_reparse_points`) | `4.6182 ms` | `0.3977 ms` | `11.61x` |
| `clipboard_cache::cleanup_64_gifs` | `64` `forecast-gif-v1-*.gif` entries with 4 non-normalized protected paths (`is_protected`) | `24.1043 ms` | `7.1670 ms` | `3.36x` |
| `commands_ipc::shared_json_30k_places` | `30,000`-place `PlaceLabels` IPC JSON serialization (`PlaceLabels::clone` vs `SharedJson<T>`) | `6.2980 ms` | `3.6244 ms` | `1.74x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `session_cache::e2e_recover_mixed_directory` | `250` non-session files `recover_after(ZERO)` + `200`-file nested session tree verification | `4.6989 ms` | `0.5674 ms` | `8.28x` |
| `commands_ipc::e2e_cached_catalogs_ipc` | Combined `PlaceLabels` (30k) + `StationCatalog` (2.5k) + `ModelCatalog` (48) IPC JSON + `cached_hours_valid` | `7.0017 ms` | `3.8148 ms` | `1.84x` |

## Raw 7-Sample Timings (ms)

- `session_cache::scan_and_verify_tree`:
  - `base`: `[4.2846, 4.7873, 4.7154, 4.4750, 6.7839, 4.6182, 4.2806]`
  - `opt`: `[0.3824, 0.4160, 0.4100, 0.3736, 0.4105, 0.3977, 0.3763]`
- `session_cache::e2e_recover_mixed_directory`:
  - `base`: `[7.7831, 5.1371, 4.6989, 4.6375, 5.1940, 4.5881, 4.4199]`
  - `opt`: `[0.5932, 0.5674, 0.6198, 0.5352, 0.5899, 0.5399, 0.5379]`
- `clipboard_cache::cleanup_64_gifs`:
  - `base`: `[23.2225, 24.2523, 24.1043, 30.5013, 21.6515, 22.9499, 24.5657]`
  - `opt`: `[7.1670, 6.1991, 7.0919, 6.2275, 7.6772, 8.5056, 7.6231]`
- `commands_ipc::shared_json_30k_places`:
  - `base`: `[7.1642, 6.8336, 6.2980, 6.5487, 5.4800, 5.6360, 5.2683]`
  - `opt`: `[3.6641, 3.3823, 3.6244, 3.5327, 3.3020, 4.5174, 4.8829]`
- `commands_ipc::e2e_cached_catalogs_ipc`:
  - `base`: `[7.0017, 7.1026, 6.0566, 6.3836, 7.2591, 5.4080, 7.5175]`
  - `opt`: `[3.6208, 3.5912, 4.0286, 6.0322, 3.8148, 3.2570, 3.8739]`

## Memory & Allocation Tradeoffs

- `commands/{mod,map,soundings,stations}.rs`: replaces deep `T::clone(&*arc)` copies of `Arc`-wrapped IPC payloads (`Arc<MapCatalog>`, `Arc<RadarSiteCatalogPublic>`, `Arc<ReportOptions>`, `Arc<PlaceLabels>` up to `50,000` `Place` strings, `Arc<ModelCatalog>`, and `Arc<StationCatalog>`) with `SharedJson<T>(Arc<T>)` zero-clone `serde::Serialize` forwarding across IPC commands, plus a 56-byte stack `[u64; 7]` bitset in `cached_hours_valid` (`O(R + H)` vs `O(R × H)`).
- `python/session_cache.rs`: eliminates `format!` heap allocations in `owner_gone` while reusing `MAGIC`, checks `DirEntry::file_name()` against `PREFIX` before allocating `PathBuf`s or issuing metadata syscalls for unrelated cache entries in `recover_after`, and uses `DirEntry::metadata()` (reusing directory enumeration metadata without following symlinks) inside `dir_no_reparse_points`.
- `commands/clipboard/cache.rs`: uses `DirEntry::metadata()` instead of `fs::symlink_metadata(entry.path())?`, skips non-matching filenames/non-regular entries before allocating `entry.path()`, caches canonicalized `protected` paths once per `cleanup` call in `is_protected`, and short-circuits before calling `fs::canonicalize(path)` when no `protected` entry resolves.
