# Benchmark Results — Point Providers, Locator Paths, Export Rules, and Sounding Cache (Wave M)

- **Date:** 2026-12-17
- **Branch:** `perf/export-layout-providers-and-locators`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no ignored or `bench_` benchmark targets remain in crate sources (running `-- <harness>` against the committed branch runs `0` tests).

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `geomet::median_and_profile_rows` | `500 × 198`-pt coordinate medians + terrain-filtered row build | `12.6103 ms` | `0.7574 ms` | `16.65x` |
| `openmeteo::lookup_hourly_value` | `4,000 ×` 500 hPa scalar lookups via lazy fallback + exact casts | `1.6475 ms` | `0.2226 ms` | `7.40x` |
| `locator_paths::normalize_label` | `5,000 × 2` ASCII/Unicode labels (140-char cap) | `7.4364 ms` | `2.7487 ms` | `2.71x` |
| `sounding_entries::mru_get_and_retain` | `5,000 ×` 24-entry active MRU `get` + periodic 8-tab `retain` | `0.7110 ms` | `0.4287 ms` | `1.66x` |
| `export_layout_rules::sequence_hours` | `10,000 ×` 385-hour GFS cadence `partition_point` selections | `2.2625 ms` | `1.5548 ms` | `1.46x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `geomet::e2e_pool_and_assemble` | `25 ×` 4-worker shared pool dispatch + parallel profile assembly | `4.8085 ms` | `0.5414 ms` | `8.88x` |
| `openmeteo::e2e_point_extract` | `200 ×` (5 surface + 16×5 pressure level extractions + height + rows) | `7.5108 ms` | `1.3456 ms` | `5.58x` |
| `export_layout_rules::e2e_export_rules` | `5,000 ×` cadence selection + 5 safe tokens + 4 themes + layout compose | `7.7389 ms` | `4.8825 ms` | `1.59x` |
| `locator_paths::e2e_400_polyline_paths` | `25 ×` 400-polyline (2,400-vertex) `QPainterPath` projection passes | `7.3690 ms` | `5.1363 ms` | `1.43x` |
| `sounding_entries::e2e_48_open_lru_cycle` | `80 ×` 48-open LRU eviction + `canonicalize` + `retain` + `Drop` cleanup | `350.0563 ms` | `368.3412 ms` | `0.95x` |

> Note: `sounding_entries::e2e_48_open_lru_cycle` executes real Windows NTFS `fs::canonicalize` + per-eviction `fs::read_dir` cleanup syscalls (`7,680` directory scans across `80` cycles), which saturate >99% of end-to-end wall time (`0.95x`, `3/7` pair wins, syscall jitter); the in-memory MRU `get` + `retain` hot path without directory eviction is isolated in `sounding_entries::mru_get_and_retain` (`7/7` pair wins, `1.66x`). Similarly, `export_layout_rules::e2e_export_rules` shows one `7.2054 ms` opt outlier at pair 2 (`6/7` pair wins, min `4.7512 ms` opt vs `7.0395 ms` base). `geomet::e2e_pool_and_assemble` was re-measured after adding `pool_pid` fork safety (`7/7` pair wins, `8.88x`).

## Raw 7-Sample Timings (ms)

- `openmeteo::lookup_hourly_value`:
  - `base`: `[1.7104, 1.6475, 1.6948, 1.6398, 1.6360, 1.6377, 1.6835]`
  - `opt`: `[0.2661, 0.2555, 0.2152, 0.2131, 0.2275, 0.2114, 0.2226]`
- `openmeteo::e2e_point_extract`:
  - `base`: `[8.3164, 7.6242, 7.5527, 7.5108, 7.2815, 7.2044, 7.0757]`
  - `opt`: `[1.4562, 1.4661, 1.3344, 1.3456, 1.2977, 1.3330, 1.3625]`
- `geomet::median_and_profile_rows`:
  - `base`: `[12.8332, 12.3479, 12.9202, 12.6103, 12.8611, 12.2782, 12.1029]`
  - `opt`: `[1.1391, 0.9068, 0.7392, 0.7574, 0.7254, 0.7656, 0.7412]`
- `geomet::e2e_pool_and_assemble`:
  - `base`: `[5.6555, 4.8085, 4.9943, 4.6353, 4.3758, 4.2866, 5.3034]`
  - `opt`: `[0.6659, 0.6086, 0.5336, 0.5877, 0.5414, 0.4691, 0.5224]`
- `locator_paths::normalize_label`:
  - `base`: `[7.4364, 8.4059, 7.1788, 7.8906, 6.5786, 7.3417, 8.4101]`
  - `opt`: `[2.9615, 2.9792, 2.7195, 2.6941, 2.7487, 3.1627, 2.7328]`
- `locator_paths::e2e_400_polyline_paths`:
  - `base`: `[8.0870, 7.8515, 7.4668, 7.2056, 6.9958, 6.6965, 7.3690]`
  - `opt`: `[5.0499, 5.0361, 5.5461, 4.9482, 5.1363, 5.1678, 6.6789]`
- `export_layout_rules::sequence_hours`:
  - `base`: `[2.3092, 2.2625, 2.2535, 2.2604, 2.2561, 2.8508, 2.2718]`
  - `opt`: `[1.5468, 2.0533, 1.5548, 1.5430, 1.5465, 1.6004, 1.6776]`
- `export_layout_rules::e2e_export_rules`:
  - `base`: `[7.7070, 8.2973, 7.0395, 7.7571, 7.6087, 7.7389, 8.2699]`
  - `opt`: `[4.7512, 4.7982, 7.2054, 4.8825, 4.7575, 5.0014, 5.3037]`
- `sounding_entries::mru_get_and_retain`:
  - `base`: `[0.9880, 0.7075, 0.7455, 0.7060, 0.7110, 0.9007, 0.7006]`
  - `opt`: `[0.4586, 0.4208, 0.4132, 0.4087, 0.4287, 0.4287, 0.4355]`
- `sounding_entries::e2e_48_open_lru_cycle`:
  - `base`: `[368.2480, 338.8100, 362.1447, 349.8632, 361.6920, 350.0563, 346.6606]`
  - `opt`: `[345.3997, 372.2370, 355.8878, 344.2085, 386.6139, 368.3412, 368.8638]`

## Memory & Allocation Tradeoffs

- `point_providers/openmeteo.rs`: replaces eager `Option::or(hourly.get_item(format!()))` fallback and per-level `HashMap` / `Vec<(f64, f64)>` allocations with lazy `lookup_hourly_value` using reused scratch buffers, `cast_exact::<PyFloat>` / `PyInt` extraction, `[f64; 5]` level rows, and `surface_height_at`.
- `point_providers/geomet.rs`: leases idle worker-count-keyed `OnceLock<rayon::ThreadPool>` instances (`2..=8`) tagged with owning process ID (`pool_pid: AtomicU32`) with `Owned` fallback for concurrent requests or post-fork child processes, replaces `HashMap<(String, Option<u16>), f64>` and key cloning with `ValueSlot` indexing (`Surface`, `Level`, `Omega`), replaces cloned full sorts with single-scratch `select_nth_unstable_by` medians, and filters below-terrain levels before transcendental `ln`/`sin`/`cos` math.
- `locator_paths.rs`: caches span deltas in `PreparedProjection`, fast-paths exact 2-element `PyTuple` float coordinate pairs, avoids per-polyline `moveTo`/`lineTo` bound `PyMethod` objects via `pyo3::intern!`, adds a `lines_len` guard for exact `PyTuple` cache lookups, and builds 140-char normalized location labels in one `String` pass.
- `export_layout_rules.rs`: uses zero-allocation `eq_ignore_ascii_case("light")` for theme selection, `is_sorted()` + `partition_point` + `abs_diff` modular checks without redundant sorts/clones in `box_extract_sequence_hours_core`, and single-allocation ASCII/Unicode boundary trimming in `safe_token_core`.
- `sounding_entries.rs`: replaces `Entries::retained: HashSet<String>` with inline `retained: bool` flags + `retained_count`, shares `Arc<CacheDirs>` / `Arc<str>` across cache entries and `SoundingFiles`, coordinates reentrant owner adoption and rollback with `Mutex<OwnerState>` (`in_flight`, `committed`, `abandoned`), eliminates `PyAttributeError` throws on new entries via `getattr_opt`, avoids `VecDeque` element shifting when accessing the MRU tail, and scans directory entries via `as_encoded_bytes()`.
