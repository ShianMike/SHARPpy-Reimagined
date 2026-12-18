# Benchmark Results — Weather-Core Radar Directory, Site Resolution, Spotter Snapshots, and Transfer Policy (Wave J)

- **Date:** 2026-12-17
- **Branch:** `perf/weather-core-radar-wms-and-spotters`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/weather-core/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no `bench_` or ignored benchmark targets remain in crate sources (running `-- <harness>` against the committed branch runs `0` tests).

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `radar_provider::resolve` | `15 × 64` WGS84 coordinate lookups | `139.8088 ms` | `0.3395 ms` | `411.81x` |
| `transfer_policy::Policy` lookups | `1,000 × 4` `range_gap` + `workers` + `seconds` calls | `9.0981 ms` | `1.4601 ms` | `6.23x` |
| `spotter_network::Cache::snapshot` | `80 × (1500 + 400)` position merges & RFC3339 format | `50.0820 ms` | `20.8390 ms` | `2.40x` |
| `radar::scans` | `200 × 251`-entry NOAA Level III HTML listings | `14.5155 ms` | `6.1317 ms` | `2.37x` |
| `radar_provider::merge_sites` | `250 × 11` MRRL vs `240` OPERA candidate checks | `48.8829 ms` | `23.0014 ms` | `2.13x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `radar_provider` fetch pre-I/O dispatch | `15 × 72` mixed coord + `site_id` resolutions (single-resolve, no clone) | `272.2276 ms` | `0.3410 ms` | `798.32x` |
| `transfer_policy` session lifecycle | `60 × 32`-host multi-bucket transfer/coalesce sessions | `24.9662 ms` | `6.0556 ms` | `4.12x` |
| `radar` 7-tilt availability window | `60 × 7`-tilt HTML parse + time-window scan checks | `32.0294 ms` | `14.0990 ms` | `2.27x` |
| `spotter_network` poll + snapshots | `10 × (parse_feed + 12 snapshot)` polling cycles | `75.7601 ms` | `36.3834 ms` | `2.08x` |
| `radar_provider` full catalogue merge | `150 × 255` bundled + `240` OPERA catalogue merges | `40.1396 ms` | `23.7348 ms` | `1.69x` |

## Raw 7-Sample Timings (ms)

- `radar::scans`:
  - `base`: `[12.8696, 13.4609, 14.2138, 14.5155, 16.1245, 15.2974, 14.5867]`
  - `opt`: `[5.3485, 5.6728, 5.9382, 6.4389, 6.1317, 6.3110, 8.9428]`
- `radar::e2e_7tilt_availability`:
  - `base`: `[30.8344, 30.3205, 32.8423, 34.1699, 35.8792, 31.9057, 32.0294]`
  - `opt`: `[11.7490, 12.8243, 14.1705, 14.2804, 14.0990, 12.6781, 14.8393]`
- `radar_provider::resolve`:
  - `base`: `[138.0328, 140.9452, 142.2176, 141.4799, 139.8088, 134.6011, 131.1664]`
  - `opt`: `[0.3395, 0.3326, 0.3204, 0.3321, 0.3460, 0.3432, 0.6388]`
- `radar_provider::e2e_fetch_resolve`:
  - `base`: `[268.1104, 265.8310, 278.5493, 290.1241, 277.9398, 272.2276, 264.4384]`
  - `opt`: `[0.3181, 0.3125, 0.3404, 0.3410, 0.3487, 0.3437, 0.3472]`
- `radar_provider::merge_sites`:
  - `base`: `[56.8116, 49.0940, 52.1128, 48.8829, 47.4556, 42.7549, 44.5440]`
  - `opt`: `[28.5059, 29.5163, 23.6267, 23.0014, 19.3675, 20.4579, 18.2635]`
- `radar_provider::e2e_catalog_merge`:
  - `base`: `[40.1670, 39.5783, 36.5792, 43.2457, 41.8825, 40.1396, 37.0760]`
  - `opt`: `[22.2827, 24.6549, 24.9790, 23.3515, 23.7348, 23.8309, 23.7260]`
- `spotter_network::snapshot`:
  - `base`: `[50.6655, 52.0549, 50.0820, 49.7282, 49.3508, 49.2125, 50.4260]`
  - `opt`: `[21.1414, 22.5274, 19.9387, 19.5327, 20.8233, 20.8390, 21.2891]`
- `spotter_network::e2e_poll_and_snapshots`:
  - `base`: `[82.4381, 75.0507, 76.9855, 74.0242, 76.9392, 73.1692, 75.7601]`
  - `opt`: `[35.5477, 34.8951, 36.2336, 38.2544, 37.1766, 36.3834, 38.3618]`
- `transfer_policy::lookups`:
  - `base`: `[8.7173, 8.8503, 9.0981, 9.7416, 10.3788, 9.8319, 9.0041]`
  - `opt`: `[1.4601, 1.4258, 1.7343, 1.6995, 1.4579, 1.4497, 1.6318]`
- `transfer_policy::e2e_session`:
  - `base`: `[26.3195, 24.4931, 24.1707, 24.7339, 24.9662, 25.7289, 25.1043]`
  - `opt`: `[5.4596, 6.7208, 5.6465, 5.7977, 6.4204, 6.1160, 6.0556]`

## Memory & Allocation Tradeoffs

- `radar_provider::SiteIndex` (`OnceLock`): allocates one static SoA unit-sphere table (`sx`, `sy`, `sz`: `3 × 8 bytes × N_sites` ≈ `6 KiB` for ~255 bundled sites) and sorted `[([u8; 4], usize)]` ID table (`16 bytes × N_sites` ≈ `4 KiB`), eliminating hundreds of Karney WGS84 `Geodesic::inverse` evaluations per lookup and removing duplicate `resolve` + `Request::clone()` in `fetch`.
- `radar_provider::merge_sites`: short-circuits with `bundled.to_vec()` when `opera` is empty, filters distant pairs with a proven WGS84 500 m coordinate envelope (`0.01°` lat / `0.3°` wrapped lon within `[-89°, 89°]`), and uses zero-allocation `eq_ignore_ascii_case` when both station names are ASCII.
- `radar::scans`: decodes unsigned 4-digit year timestamps in `parse_noaa_stamp` directly without parsing `BorrowedFormatItem` descriptors or allocating 251 per-row `String` filenames when callers only need `OffsetDateTime` stamps.
- `spotter_network::Cache::snapshot`: merges already strictly ordered `general` + `video` feeds in a single `min(general + video, 2048)` allocation instead of cloning + sorting, and formats UTC timestamps into a stack `[u8; 20]` keyed by `(Date, hour, minute, second)`.
- `transfer_policy::Policy`: stores fixed `[History; 3]` (`[Sample; 8]`) inline arrays per host in `by_host` (~`432 B` per host for up to 192 entries) and normalizes fast-path `http`/`https` host keys in a `[u8; 256]` stack buffer (`Url::parse` fallback for non-trivial authorities).
