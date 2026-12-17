# Benchmark Results — Edge Status/Proxy Allocations and HTTP Range Streaming (Wave K)

- **Date:** 2026-12-17
- **Branch:** `perf/edge-status-proxy-and-http-ranges`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:**
  - `cargo test --release --locked --manifest-path rust/sharppy-edge/Cargo.toml --lib -- <bench> --nocapture --test-threads=1`
  - `cargo test --release --locked --manifest-path rust/weather-core/Cargo.toml --lib -- <bench> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. `<bench>` above denotes the temporary paired `AB`/`BA` harness tests executed prior to committing and stripped before committing so no `bench_` or ignored benchmark targets remain in crate sources (running those filter commands against this commit runs `0` tests). Notice `OriginHealth<'a>` (`Cow<'a, str>`) in `rust/sharppy-edge/src/status.rs` measured slower in an earlier candidate (`0.87x`: `4.9336 ms` vs `5.6963 ms`) and was reverted to `e898e956` prior to committing.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `model_http::wait` | `20,000` async polls on ready `8 KiB` chunks | `9.1397 ms` | `0.6002 ms` | `15.23x` |
| `status::parse_model_listing` | `40,000` S3 `ListObjectsV2` XML parses | `75.6929 ms` | `20.9546 ms` | `3.61x` |
| `policy::cacheable_response` | `25,000 × 4` `Cache-Control` directive classifications | `19.8408 ms` | `9.1571 ms` | `2.17x` |
| `model_http` range header & body buffer | `250 × 2 MiB` (`256 × 8 KiB` chunks) assembly + header | `230.4443 ms` | `148.9452 ms` | `1.55x` |
| `proxy` origin check + `rpc_cache_key` | `15,000` RPC origin checks + canonical SHA-256 keys | `33.4800 ms` | `22.1648 ms` | `1.51x` |
| `range_http::RangeClient::get` headers | `50,000` `HeaderMap` extractions (`5` header keys) | `28.3754 ms` | `22.0334 ms` | `1.29x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `model_http::ModelClient::fetch` loopback | `32 × 512 KiB` (`64 × 8 KiB` chunks) ranged GETs (bimodal base; see below) | `329.6838 ms` | `29.1846 ms` | `11.30x` |
| `sharppy-edge` RPC origin + cache + error | `10,000` origin + key + TTL + error envelope passes | `29.3088 ms` | `19.6229 ms` | `1.49x` |

## Raw 7-Sample Timings (ms)

- `model_http::micro_async_ready_chunk_wait`:
  - `base`: `[7.6238, 9.7367, 9.1397, 7.6667, 9.2993, 7.7775, 9.7774]`
  - `opt`: `[0.6589, 0.8916, 0.6493, 0.6001, 0.5999, 0.5992, 0.6002]`
- `status::micro_status_s3_xml_listing`:
  - `base`: `[68.9148, 70.4734, 77.6883, 75.6929, 78.5190, 74.3407, 89.3140]`
  - `opt`: `[20.6876, 20.2240, 21.9237, 23.9070, 21.3591, 20.5887, 20.9546]`
- `policy::micro_cacheable_response`:
  - `base`: `[17.3938, 19.8408, 21.9663, 18.9616, 19.1881, 21.4413, 23.3297]`
  - `opt`: `[8.6661, 8.0789, 8.4368, 10.8658, 9.9651, 9.1571, 11.2614]`
- `model_http::micro_range_header_and_2mib_body_assembly`:
  - `base`: `[230.4443, 227.4855, 216.2351, 231.2213, 233.1588, 250.9178, 219.9175]`
  - `opt`: `[148.3436, 143.7442, 161.2056, 156.2684, 154.0611, 147.2790, 148.9452]`
- `proxy::micro_rpc_origin_and_cache_key`:
  - `base`: `[33.5343, 33.6285, 31.8279, 34.7250, 33.2772, 32.8735, 33.4800]`
  - `opt`: `[21.3736, 22.1170, 21.9284, 22.1648, 23.5147, 22.6064, 30.8339]`
- `range_http::micro_range_response_header_extraction`:
  - `base`: `[28.3760, 28.0341, 28.3754, 28.4675, 27.2159, 29.3218, 28.0548]`
  - `opt`: `[22.4732, 23.2463, 20.9431, 20.7749, 23.9675, 20.6532, 22.0334]`
- `model_http::e2e_loopback_64chunk_512kib_range_transfers`:
  - `base`: `[329.6838, 34.9285, 332.7544, 664.2350, 336.0307, 34.4446, 42.0538]`
  - `opt`: `[28.3500, 36.8398, 29.1846, 28.8742, 41.6136, 37.7678, 24.8513]`
- `sharppy_edge::e2e_edge_rpc_cache_and_status_pipeline`:
  - `base`: `[28.2325, 30.3016, 30.2578, 29.3088, 28.8447, 27.7773, 31.7442]`
  - `opt`: `[18.4199, 19.2859, 23.5036, 19.2288, 19.6229, 19.9069, 19.8334]`

## Allocation & Timer Tradeoffs

- `model_http.rs::wait` & `range_http.rs::cancellable`: avoids registering and tearing down two Tokio timer-wheel entries (`sleep_until` + `sleep(50ms)`) per already-ready chunk; only allocates and reuses a single `Pin<Box<Sleep>>` if `future` returns `Poll::Pending`. Note on `model_http::e2e_loopback_64chunk_512kib_range_transfers`: the recorded `base` distribution is strongly bimodal (`3/7` fast runs at `34.44–42.05 ms` vs `4/7` quantized `~330–664 ms` loopback test-server stall runs, whereas `opt` is unimodal at `24.85–41.61 ms`), so non-stalled steady-state loopback throughput is `~1.20x` while the deterministic CPU timer-wheel savings are captured directly by `model_http::wait` (`9.1397 ms` -> `0.6002 ms`, `15.23x`, `~0.43 µs/poll`).
- `model_http.rs` & `range_http.rs`: caps `capacity_hint` pre-allocation at `16 MiB` (`min(limit, 16 * 1024 * 1024)`) and skips `ETag` `String` cloning unless `capture_identity` is enabled (`ModelClient::identity`), while using `Vec::from(chunk)` for single-chunk/zero-copy `Bytes` handoff.
- `sharppy-edge` (`policy.rs`, `proxy.rs`, `status.rs`): eliminates per-directive `to_ascii_lowercase()` `String` allocations in `cacheable_response`, `url::Origin` heap tuples (`ascii_origin` / `same_http_origin`), intermediate `serde_json::to_vec` buffers (`HashWriter(Sha256)`), `serde_json::json!` maps (`ErrorBody<'a>`), and 10–12 dynamic `format!("<Tag>")` strings per S3 listing in `parse_model_listing`.
