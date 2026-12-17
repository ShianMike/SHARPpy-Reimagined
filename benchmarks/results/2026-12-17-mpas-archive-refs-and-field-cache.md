# Benchmark Results — MPAS Archive, REFS Products, Field Cache, and GRIB Streaming (Wave O)

- **Date:** 2026-12-17
- **Branch:** `perf/mpas-archive-refs-and-field-cache`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs (using the local pinned ecCodes shared library for GRIB2 handle inspection/decoding) with `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no ignored or extra benchmark targets remain in crate sources.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `nssl_mpas_grid::prefilter_240_grib2_messages` | `240`-message MPAS GRIB2 Section-4 pre-filter vs ecCodes `address()` FFI | `84.1300 ms` | `0.2990 ms` | `281.37x` |
| `refs::wildcard_and_index_match` | `4 × 600`-row `(var, level) -> forecasts` index lookup vs `FieldSpec.matches` | `2.4577 ms` | `0.2168 ms` | `11.34x` |
| `model_field_cache::arena_lru_and_promotion` | `40 × 64` 256-entry LRU cache hits, promotions, and evictions | `1.5577 ms` | `0.6473 ms` | `2.41x` |
| `nssl_mpas_archive::archive_url_and_dataset_scan` | 1-year `<dataset ` `memmem` scan + `8 × 1,000` direct `archive_url()` formats | `3.6417 ms` | `2.1244 ms` | `1.71x` |
| `grib_streaming::untruncated_message_framing` | `192 ×` alternating `8 KiB` / `1.5 MiB` GRIB2 stream framing (~145 MiB) | `13.8689 ms` | `10.1994 ms` | `1.36x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `refs::e2e_available_products_600_rows` | `10 ×` full REFS catalogue filtering against `600`-row parsed inventory | `7.2978 ms` | `0.5502 ms` | `13.26x` |
| `nssl_mpas_grid::e2e_decode_240_msg_member` | Full `240`-message ecCodes MPAS `decode()` + `1.91M`-pt `Array2<f32>` assembly | `82.5520 ms` | `7.5689 ms` | `10.91x` |
| `model_field_cache::e2e_request_stream` | `1,800`-request LRU dedup, transient/persistent flights, and byte eviction | `1.7152 ms` | `0.4323 ms` | `3.97x` |
| `nssl_mpas_archive::e2e_year_catalog_xml` | `8 ×` full 1-year THREDDS `catalog.xml` (~2,190 datasets) parse & validation | `10.7190 ms` | `3.6862 ms` | `2.91x` |
| `grib_streaming::e2e_chunked_sha256_verify` | `80 ×` `16 KiB`-chunked stream framing + `40.5 MiB` SHA-256 verification | `46.5174 ms` | `47.3355 ms` | `0.98x` |

> Note: In `grib_streaming::e2e_chunked_sha256_verify`, incremental SHA-256 digesting across `~40.5 MiB` of GRIB payload dominates wall time (`~47 ms`), keeping the second finalization savings within `~2%` run variance (`0.98x`), while the isolated `grib_streaming::untruncated_message_framing` path wins `7/7` pairs at `1.36x`.

## Raw 7-Sample Timings (ms)

- `model_field_cache::arena_lru_and_promotion`:
  - `base`: `[1.4898, 1.5577, 1.5007, 1.5896, 1.4714, 1.8023, 1.5903]`
  - `opt`: `[0.6473, 0.6466, 0.6393, 0.6181, 0.7892, 1.3592, 0.7302]`
- `model_field_cache::e2e_request_stream`:
  - `base`: `[1.7152, 2.3254, 2.3747, 1.6937, 1.8856, 1.6774, 1.6658]`
  - `opt`: `[0.4338, 0.4289, 0.4713, 0.4422, 0.4323, 0.4145, 0.4293]`
- `refs::wildcard_and_index_match`:
  - `base`: `[2.7662, 2.4558, 2.4342, 2.4577, 2.4518, 2.4649, 2.6286]`
  - `opt`: `[0.2263, 0.2168, 0.2144, 0.2159, 0.2190, 0.2159, 0.2213]`
- `refs::e2e_available_products_600_rows`:
  - `base`: `[6.9668, 8.8511, 6.5866, 8.1148, 7.1923, 7.2978, 8.0209]`
  - `opt`: `[0.5397, 0.5389, 0.5583, 0.5284, 0.5791, 0.5502, 0.6491]`
- `nssl_mpas_archive::archive_url_and_dataset_scan`:
  - `base`: `[3.6885, 3.6134, 3.6417, 3.7563, 3.8068, 3.4404, 3.5387]`
  - `opt`: `[2.0961, 2.2187, 2.1374, 2.1549, 2.1244, 1.9897, 2.0751]`
- `nssl_mpas_archive::e2e_year_catalog_xml`:
  - `base`: `[10.5620, 10.7190, 10.9491, 11.1335, 10.5036, 10.4346, 10.9296]`
  - `opt`: `[3.7078, 3.6565, 3.6862, 3.5917, 3.9123, 3.6097, 3.6899]`
- `nssl_mpas_grid::prefilter_240_grib2_messages`:
  - `base`: `[84.9086, 83.7256, 87.1726, 84.1051, 85.5144, 80.2275, 84.1300]`
  - `opt`: `[0.2912, 0.2882, 0.2990, 0.2897, 0.3169, 0.3689, 0.3452]`
- `nssl_mpas_grid::e2e_decode_240_msg_member`:
  - `base`: `[83.6864, 80.0803, 80.3812, 83.8290, 79.1130, 83.9851, 82.5520]`
  - `opt`: `[7.3747, 7.5523, 8.6092, 6.4900, 7.5689, 7.9676, 8.0803]`
- `grib_streaming::untruncated_message_framing`:
  - `base`: `[13.6091, 14.3356, 14.2013, 13.6242, 13.9728, 13.2351, 13.8689]`
  - `opt`: `[10.3124, 10.1786, 10.4663, 10.0572, 10.1994, 10.7229, 10.0110]`
- `grib_streaming::e2e_chunked_sha256_verify`:
  - `base`: `[49.1477, 46.4966, 46.5174, 48.1963, 49.5980, 45.6259, 46.4242]`
  - `opt`: `[48.0700, 47.2223, 46.3458, 47.3355, 47.9805, 47.3370, 46.4607]`

## Memory & Allocation Tradeoffs

- `model_field_cache.rs`: replaces `VecDeque<K>::retain` (`O(N)` string comparisons) and repeated `K::clone()` heap allocations with an intrusive doubly-linked slot arena (`O(1)` promotion and eviction), `Arc<K>` shared key lookup via `Borrow<K>`, `AtomicBool` lock-free readiness checks during eviction and `Drop`, and overflow-safe `u128` budget accounting.
- `model_map_fields/refs.rs`: lazily indexes `(variable, level) -> unique forecasts` in Rust for exact `InventoryRow`/`FieldSpec` instances with interned attributes and pure-Rust glob matching (`*`/substring/instantaneous), eliminating `O(P × F × R)` Python `locate` calls and `HrrrFieldUnavailable` exception churn while falling back to `fnmatch.fnmatchcase` for `?`/`[` globs on exact `FieldSpec` instances and to `locate` for custom subclasses or non-`str` attributes.
- `nssl_mpas_archive.rs`: uses `memchr::memmem::Finder` for `<catalog ` / `<dataset ` scanning, validates `FRDD/NSSL-MPAS/{year}` and two-digit year tags directly from byte slices without allocating per-entry `Run::stamp` or `archive_path` `String`s, pre-sizes catalogue vectors, and formats `Run::archive_url` in one allocation.
- `grib/nssl_mpas_grid.rs`: caches the `codes_get_double_array` symbol lookup, applies a pure-Rust WMO GRIB2 Section-4 structural pre-filter (`message_may_match_requests`) to skip unrequested messages before entering ecCodes handle construction, defers allocating the `14.54 MiB` (`15.24 MB`) `f64` decode buffer until a requested message matches, filters unrequested messages early in `address_for_requests`, and reuses decoded `Array2<f32>` grids across aliased requests.
- `grib/streaming.rs`: maintains a high-water record buffer (`read_message_untruncated`) so smaller records avoid re-zeroing `buffer` via `resize(..., 0)` between multi-megabyte GRIB messages, coalesces the 8-byte GRIB indicator read into one syscall on buffered streams, and finishes SHA-256 once when `mapping.len() == self.bytes`.
