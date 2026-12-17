# Benchmark Results — Tauri Radar SHRF Framing and DTO Validators (Wave L)

- **Date:** 2026-12-17
- **Branch:** `perf/tauri-caches-gif-and-dtos`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path src-tauri/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no `bench_` or ignored benchmark targets remain in crate sources (running `-- <harness>` against the committed branch runs `0` tests). Notice the candidate slice-cursor/GCE refactor in `src-tauri/src/commands/clipboard/gif.rs` measured below `1.05x` on its micro-kernel (`1.01x`: `3.9665 ms` base vs `3.9324 ms` opt on `64 × 16,000` sub-blocks; `5.1231 ms` base [min `4.1421 ms`] vs `4.2070 ms` opt [min `4.1657 ms`] on 8 MiB 120-frame validation) because dependent sub-block length pointer-chasing was already saturated in `e898e956`; `gif.rs` was therefore reverted to `e898e956`.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `dto_radar::validate_catalog_and_tilts` | `32 × (900-site catalog + 7-cut tilts)` | `1.8171 ms` | `0.3677 ms` | `4.94x` |
| `surface::validate_latest` | `12,000` worldwide METAR station plots | `4.4368 ms` | `1.6287 ms` | `2.72x` |
| `overlays::outlook_validate` | `8 × 64,000`-vertex SPC outlooks + discussion | `0.5163 ms` | `0.2193 ms` | `2.35x` |
| `radar_ops::shrf_framing` | `32 × 384 KiB` single-site SHRF payloads | `6.3858 ms` | `4.7343 ms` | `1.35x` |
| `gif::skip_blocks` *(reverted)* | `64 × 16,000` LZW sub-blocks (~4 MiB) | `3.9665 ms` | `3.9324 ms` | `1.01x` *(reverted)* |

> Note: `radar_ops::shrf_framing` exhibits bimodal hybrid P/E-core scheduling spread on the i5-1235U (`4/7` pair wins, `1.35x` median, `1.10x` mean, min `3.4703 ms` opt vs `2.5089 ms` base); `radar_ops::e2e_radar_dispatch` provides the stable end-to-end signal (`7/7` pair wins, `3.33x` median, `5.01x` min).

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `radar_ops::e2e_radar_dispatch` | Site catalog move conversion + 12-frame SHRF loop | `4.3290 ms` | `1.2998 ms` | `3.33x` |
| `overlays::e2e_validate_all` | Outlook + 30k place labels + 1.2k `into_report` | `0.2881 ms` | `0.1386 ms` | `2.08x` |
| `dto_radar::e2e_sites_and_catalog_json` | Validate + convert `~255` sites + public JSON | `1.9764 ms` | `1.0009 ms` | `1.97x` |
| `surface::e2e_ipc_validate_and_serialize` | `12,000` plots `validate_latest` + camelCase JSON | `11.3535 ms` | `8.2399 ms` | `1.38x` |
| `gif::e2e_8mib_120frame_validate` *(reverted)* | `32 × 8 MiB` 120-frame container validations | `5.1231 ms` | `4.2070 ms` | `1.22x` *(reverted)* |

## Raw 7-Sample Timings (ms)

- `radar_ops::shrf_framing`:
  - `base`: `[8.4430, 2.7970, 2.5089, 3.7083, 7.2890, 6.3858, 8.5763]`
  - `opt`: `[4.7609, 7.4315, 4.7343, 7.4870, 4.6792, 3.6240, 3.4703]`
- `radar_ops::e2e_radar_dispatch`:
  - `base`: `[3.6770, 5.7984, 4.3168, 3.8726, 5.5556, 4.3835, 4.3290]`
  - `opt`: `[1.2844, 1.2998, 0.7341, 1.0307, 1.3266, 1.4048, 1.6454]`
- `surface::validate_latest`:
  - `base`: `[3.3598, 7.4023, 4.9147, 4.4368, 2.9348, 2.6673, 4.5962]`
  - `opt`: `[1.6287, 2.0331, 1.7416, 3.7572, 0.7368, 0.6537, 1.3457]`
- `surface::e2e_ipc_validate_and_serialize`:
  - `base`: `[10.6085, 10.2183, 11.5697, 11.3535, 10.2183, 11.4921, 11.6914]`
  - `opt`: `[7.9445, 8.2399, 7.8910, 9.3992, 9.6099, 7.7093, 8.5509]`
- `overlays::outlook_validate`:
  - `base`: `[0.7206, 0.5162, 0.5209, 0.5114, 0.4999, 0.5163, 0.5252]`
  - `opt`: `[0.2440, 0.2576, 0.2101, 0.2193, 0.2265, 0.1908, 0.1909]`
- `overlays::e2e_validate_all`:
  - `base`: `[0.2975, 0.2804, 0.2881, 0.3048, 0.2691, 0.2694, 0.3012]`
  - `opt`: `[0.1386, 0.1598, 0.1392, 0.1301, 0.1438, 0.1374, 0.1309]`
- `dto_radar::validate_catalog_and_tilts`:
  - `base`: `[2.5042, 2.1243, 1.6132, 1.6601, 1.6504, 1.8171, 1.9680]`
  - `opt`: `[1.1011, 0.5263, 0.3280, 0.3113, 0.3635, 0.3677, 0.3971]`
- `dto_radar::e2e_sites_and_catalog_json`:
  - `base`: `[2.5481, 1.7866, 1.7026, 1.6951, 1.9764, 2.4661, 6.2020]`
  - `opt`: `[1.0009, 0.9944, 0.9865, 0.8747, 1.0322, 1.1536, 1.7839]`
- `gif::skip_blocks` *(reverted)*:
  - `base`: `[3.4402, 3.4271, 8.2632, 4.3672, 3.8766, 5.6788, 3.9665]`
  - `opt`: `[3.2389, 3.0866, 3.9653, 3.9995, 3.9324, 4.1067, 3.8816]`
- `gif::e2e_8mib_120frame_validate` *(reverted)*:
  - `base`: `[7.0610, 7.0483, 4.5844, 5.1231, 4.2646, 5.1744, 4.1421]`
  - `opt`: `[4.2070, 4.2036, 4.2291, 4.4957, 4.2060, 4.9549, 4.1657]`

## Memory & Allocation Tradeoffs

- `radar_ops.rs` (`BorrowedRadarSiteHeader`, `build_site_request`, `radar_sites`): removes `serde_json::to_value(frame.as_ref())` cloning of `~1 MiB` `png_base64`, `from_value` + `RadarSiteResult::header()` cloning of `legend_png_base64`/`Palette`, and ~2,000 `String`/`Vec` clones per `radar_sites` catalogue response, using borrowed fields directly in `shrf_frame`.
- `dto/surface.rs`, `dto/overlays.rs`, `dto/radar.rs`: replace `BTreeSet`/`HashSet` per-site heap allocations with `u8` bitmasks in `RadarTilts`/`RadarSiteCatalog`, fuse the 5 duplicate/tally scans into 1 `HashSet::with_capacity` pass in `SurfacePlots::validate_with` (reducing 6 total scans to 2 while preserving count-before-plot error precedence), validate `[f64; 2]` rings without `Option<f64>`/`String` errors, retain `AvailabilityResult::listed_ids` in-place, and skip UTF-8 `.chars().count()` scans on length-bounded ASCII text (`value.is_ascii()`). Keep `fn text_ok` file-local rather than modifying `src-tauri/src/dto/checks.rs` to preserve zero overlap with `origin/perf/bridge-protocol-zero-dom`.
