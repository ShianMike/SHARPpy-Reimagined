# Benchmark Results — Weather-Core Single-Site WMS, OPERA Sites, and GitHub Star Client (Wave R)

- **Date:** 2026-12-17
- **Branch:** `perf/weather-core-wms-sites-and-raster`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/weather-core/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no ignored or extra benchmark targets remain in crate sources. Notice `github_star::e2e_star_repository_loopback` won `6/7` pairs (both baseline and optimized runs execute over Windows loopback TCP, which occasionally adds ~14–16 ms socket scheduling spikes); all other reported rows won `7/7` pairs. A candidate `Vec::with_capacity` change in `rust/weather-core/src/raster_png.rs` (`2.3577 ms` base vs `2.1772 ms` opt across overlapping distributions, `5/7` pairs) was dominated >98% by `fdeflate` compression rather than buffer reallocations and was reverted cleanly to `e898e956`.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `github_star::sanitize_token_12000` | `12,000` token validations across mixed ASCII/control/Unicode inputs (`trim_valid_token`) | `0.4148 ms` | `0.1831 ms` | `2.27x` |
| `radar_sites::opera_site_name_4000` | `4,000` case-insensitive OPERA site lookups (`opera_site_name` stack lowercase + binary search) | `0.2148 ms` | `0.1235 ms` | `1.74x` |
| `radar_site_wms::build_wms_urls_200` | `200` `GetMap` + `GetLegendGraphic` WMS URL pairs (`build_get_map_url` + `build_get_legend_url`) | `0.4456 ms` | `0.3347 ms` | `1.33x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `radar_site_wms::e2e_wms_cached_site_and_legend` | `100` cached site-frame + 32×32 PNG legend lookups (`StackStr` + `legend_base64` cache) | `0.0920 ms` | `0.0540 ms` | `1.70x` |
| `github_star::e2e_star_repository_loopback` | End-to-end `star_repository_against` HTTP `PUT /user/starred/...` on loopback (`6/7` pairs won) | `1.2669 ms` | `1.0257 ms` | `1.24x` |

## Raw 7-Sample Timings (ms)

- `github_star::sanitize_token_12000`:
  - `base`: `[0.4191, 0.4145, 0.4148, 0.4164, 0.4109, 0.4176, 0.4036]`
  - `opt`: `[0.1813, 0.1809, 0.2051, 0.1809, 0.1874, 0.1831, 0.2043]`
- `radar_sites::opera_site_name_4000`:
  - `base`: `[0.2122, 0.2178, 0.2117, 0.2214, 0.2148, 0.2200, 0.2144]`
  - `opt`: `[0.1306, 0.1214, 0.1229, 0.1246, 0.1237, 0.1235, 0.1101]`
- `radar_site_wms::build_wms_urls_200`:
  - `base`: `[0.4456, 0.4591, 0.4667, 0.4529, 0.4159, 0.4181, 0.4148]`
  - `opt`: `[0.3664, 0.3347, 0.3406, 0.3269, 0.3284, 0.3406, 0.3297]`
- `radar_site_wms::e2e_wms_cached_site_and_legend`:
  - `base`: `[0.0838, 0.0927, 0.0927, 0.0989, 0.0918, 0.0843, 0.0920]`
  - `opt`: `[0.0523, 0.0540, 0.0541, 0.0543, 0.0554, 0.0524, 0.0487]`
- `github_star::e2e_star_repository_loopback`:
  - `base`: `[1.2132, 16.0979, 1.4021, 1.2669, 0.8605, 14.4603, 1.0073]`
  - `opt`: `[1.0257, 13.7121, 1.0880, 14.9822, 0.7630, 0.5649, 0.7493]`

## Memory & Allocation Tradeoffs

- `github_star.rs`: replaces per-call `reqwest::Client::builder().build()` and `rustls` provider installation with a lazy `OnceLock<Result<reqwest::Client, String>>` (`star_client`) with per-request `.timeout(timeout)`, uses a zero-copy ASCII byte scan in `trim_valid_token` before falling back to Unicode `.chars()` on non-ASCII inputs, and pre-sizes the request URL and `Bearer {token}` header strings (trading a process-lifetime proxy snapshot and cached init result for cookie-free connection reuse, consistent with other `weather-core` clients).
- `radar_sites.rs`: drops the temporary `nexrad: HashMap<String, String>` immediately after populating `SITES` (`nexrad.remove(&site.id)`) rather than holding ~155 redundant strings in permanent static memory, reserves capacity before extending Australian/German/MRRL catalogs, and stores sorted `(Box<str>, Box<str>)` OPERA names queried with a 32-byte stack lowercase buffer + binary search (`0` heap allocations on lookup), at the negligible one-time cost of deserializing the 4.7 KiB bundled `radar_site_names.json` independently for NEXRAD init and OPERA init.
- `radar_site_wms.rs`: eliminates duplicate `radar_time::stamp(selected)` calls, uses stack lowercasing for `site.id` and `StackStr<96>` for frame cache keys (allocating once on cache miss and moving `cache_key` into `cache_put`), formats WHATWG `application/x-www-form-urlencoded` WMS query strings directly without intermediate `bbox`/`width.to_string()`/`height.to_string()` allocations, and stores pre-encoded `Option<Box<str>>` base64 legends in a bounded 32-entry LRU `VecDeque` (trading ~33% larger cached legend entries — up to ~5.3 MiB vs ~4.0 MiB worst case at 32 × 128 KiB — to avoid cloning raw `Vec<u8>` payloads and re-encoding base64 on every cache hit).
