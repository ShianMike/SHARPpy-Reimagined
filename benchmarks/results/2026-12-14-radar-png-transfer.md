# Radar PNG encoding

On a 2,803,785-byte high-precision radar PNG the baseline profile spent 1.67 ms encoding, followed by 2.36 ms serializing a web response or 2.55 ms converting and assembling the desktop frame. These microbenchmarks use already rendered PNGs. Cached requests that already have the encoded image avoid this step.

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| fixture-encode | 61 | 0.0002 | 0.0001 | -50.0% |
| fixture-json | 33 | 0.003 | 0.003 | -3.1% |
| fixture-desktop | 33 | 0.011 | 0.011 | -1.8% |
| 1024-real-encode | 61 | 0.008 | 0.002 | -73.1% |
| 1024-real-json | 33 | 0.051 | 0.043 | -16.0% |
| 1024-real-desktop | 33 | 0.063 | 0.055 | -12.7% |
| 1024-128-encode | 61 | 0.163 | 0.034 | -79.4% |
| 1024-128-json | 33 | 0.393 | 0.280 | -28.7% |
| 1024-128-desktop | 33 | 0.485 | 0.371 | -23.5% |
| 1024-1001-encode | 61 | 0.699 | 0.353 | -49.5% |
| 1024-1001-json | 33 | 1.815 | 1.490 | -17.9% |
| 1024-1001-desktop | 33 | 2.220 | 1.895 | -14.7% |
| 1536-1001-encode | 61 | 1.538 | 0.753 | -51.0% |
| 1536-1001-json | 33 | 4.273 | 3.660 | -14.4% |
| 1536-1001-desktop | 33 | 4.211 | 3.793 | -9.9% |
| 1MiB-encode | 61 | 0.552 | 0.283 | -48.8% |
| 1MiB-json | 33 | 1.530 | 1.298 | -15.1% |
| 1MiB-desktop | 33 | 1.805 | 1.681 | -6.9% |
| 4MiB-encode | 61 | 2.264 | 1.163 | -48.6% |
| 4MiB-json | 33 | 6.101 | 5.108 | -16.3% |
| 4MiB-desktop | 33 | 6.482 | 5.214 | -19.6% |

## Reproduction

Compare main at `ae4c1ab3` with this change. The measured functions were compiled together for Windows x64 using rustc 1.99.1, optimization level 3, one codegen unit and LTO off. Use base64 0.22.1 STANDARD and the shared helper using the locked base64-simd 0.8.0 with its default features.

1. Deserialize the KTLX metadata and image in `src-tauri/contracts/bridge/map/radar-site.result.json`. Decode the 479-byte image once using the standard alphabet. For the two transport stress cases, cycle these bytes to exactly 1 MiB and 4 MiB. These repeated buffers only measure transport.
2. Additional local inputs used a rendered MF94 scan at 1024 pixels (23,155 bytes) and synthetic PNGs with 128 or 1,001 levels (414,962, 1,347,763 and 2,803,785 bytes). The encoder accepts arbitrary bytes. The fixture and repeated inputs require no rendering.
3. For encode, time `base64_encode(&body)` on each implementation. For json, also put the result in a fresh radar provider frame with the same metadata and the corresponding byte length, then call `serde_json::to_string`. For desktop, instead follow `radar_site_frame` on main, converting the provider frame through serde_json Value to RadarSiteResult and calling `shrf_frame` on the resulting header and base64 body. The latter two rows include a copy of the small metadata template. The test uses isolated Rust functions without a running Tauri application.
4. Assert equality of the strings, JSON, complete desktop frames and offsets before timing. Check decoded bodies against the original bytes. Use three warmup pairs, then 61 pairs for encoding and 33 pairs for each longer path. Alternate order in each pair. Use `Instant` and `black_box`, dropping results after timing. Report medians. The smallest encoding measurements approach the timer resolution.

The implementation adds runtime instruction-set detection through the new dependency. Speedups will vary by CPU. Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib`. The focused differential check also used lengths 0 through 4,096 at starting offsets equal to length modulo 32 on a repeating 0..255 byte sequence.
