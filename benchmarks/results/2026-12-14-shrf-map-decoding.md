# Desktop SHRF frame decoding

A profile of a 2,803,785-byte radar image found 0.611 ms converting metadata and 1.696 ms assembling the binary response. The latter decodes base64 into a reserved buffer. Keep the same buffer and use the strict vectorized decoder on valid bodies. Malformed inputs can be decoded twice to preserve the original error text.

## Paired measurements against main

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| radar-site-479 | 81 | 0.003 | 0.002 | -11.5% |
| radar-site-1048576 | 81 | 0.686 | 0.278 | -59.4% |
| field-65536 | 81 | 0.027 | 0.008 | -70.7% |
| field-4194304 | 81 | 2.664 | 1.095 | -58.9% |
| radar-479 | 81 | 0.001 | 0.001 | -18.2% |
| radar-1048576 | 81 | 0.650 | 0.265 | -59.3% |
| satellite-479 | 81 | 0.001 | 0.001 | -18.2% |
| satellite-1048576 | 81 | 0.659 | 0.264 | -59.9% |

The suffix is the decoded body length in bytes. The radar-site and field rows exercise the shared decoder used by desktop requests. Radar mosaic and satellite fixtures serve as transport controls. Small cases are sensitive to timer resolution.

### Reproduction

Use the public SHRF fixtures in `src-tauri/contracts/public/map`. The input construction follows `src-tauri/tests/shrf_performance.rs`. Use rustc 1.99.1 on Windows x64 with opt-level 3, one codegen unit, no LTO and the locked dependencies. The paired run compiled the function from `src-tauri/src/backend/convert.rs` at main `ae4c1ab3` and the changed version in separate modules in the same optimized binary.

1. Read the little-endian header length at offset 8 and parse the JSON starting at offset 12 as a serde_json Value. Retain the remaining bytes as the fixture body.
2. Use the original body and a second input cycling its bytes to 1 MiB for image routes or 4 MiB for the field. For the synthetic field set width 2048 and height 1024. Pre-encode each body with base64 0.22.1 STANDARD.
3. Assert identical complete output vectors and body offsets, and check the decoded bytes against the input. Measure both calls to `shrf_frame` with `Instant` in alternating order, with three warmup pairs and 81 measured pairs per case. Use `black_box` on inputs and outputs and drop results after timing. Report medians.
4. Run the repository's transport test with `cargo test --locked --release --manifest-path src-tauri/Cargo.toml --test shrf_performance -- --ignored --nocapture --test-threads=1`. Its historical reference at 0b505e64 also includes an extra body copy. Use the main function from step 1 for the paired comparison above.

### Site response including metadata

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| fixture-desktop | 41 | 0.010 | 0.009 | -3.1% |
| 1024-real-desktop | 41 | 0.041 | 0.034 | -18.2% |
| 1024-128-desktop | 41 | 0.492 | 0.345 | -29.7% |
| 1024-1001-desktop | 41 | 1.300 | 0.828 | -36.3% |
| 1536-1001-desktop | 41 | 2.615 | 1.639 | -37.3% |
| 6MiB-desktop | 41 | 5.955 | 3.695 | -38.0% |

For the second series, include conversion of the native site result through serde_json Value to RadarSiteResult, header extraction and SHRF assembly. Use 41 measured pairs. Start from the KTLX metadata in `src-tauri/contracts/bridge/map/radar-site.result.json` and substitute an encoded image and its byte count. The local images were MF94 at 1024 pixels (23,155 bytes) and synthetic radar frames with 128 or 1,001 levels at 1024 or 1536 pixels (414,962, 1,347,763 and 2,803,785 bytes). The 6 MiB transport control repeats byte 77. These timings exclude network, PNG compression, webview display and any upstream encoding.

### Correctness

The focused harness ran the new unit test, the two SHRF alignment and canonical base64 contract tests, both allocation and transport tests and a differential check of 41,537 valid and malformed strings. It covered all pairs of final alphabet symbols for both padding lengths, extended tuples, invalid characters, Unicode and whitespace. The full desktop build was outside the local check. The unchanged decoder handles detailed diagnostics on malformed input.
