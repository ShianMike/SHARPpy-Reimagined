# Archive II radar decoders, palette caching, and SIMD base64 transfers

Windows x64, Intel Core i5-1235U, Rust 1.99.1 (`--release`), base `e898e95`.

Profiling `nexrad_level2::decode_volume`, `australian_radar::decode`,
`radar_level3::palette_for`, `radar_mosaic::MosaicFrame::to_json`, and
`animation::encode_png` identified five concrete inefficiencies:
- `nexrad_level2::decode_volume` eagerly allocated and calibrated `Vec<f32>`
  for every radial on every elevation cut—including discarded high-elevation
  tilts and superseded split cuts—rebuilt the 256-entry calibration LUT on
  every radial, converted timestamps to `OffsetDateTime` per radial, allocated
  a heap `Vec<usize>` of block pointers (`count <= 10`) per radial, and
  capped parallel BZip2 decompression at 4 workers.
- `australian_radar::decode` performed per-gate floating-point divisions for
  8-bit moments, allocated per-radial block pointer `Vec`s, converted every
  radial timestamp to `OffsetDateTime` instead of comparing `(day, millis)`,
  and capped parallel BZip2 decompression at 4 workers.
- `radar_level3::palette_for` re-parsed bundled JSON palettes with
  `serde_json::from_str` on every call.
- `radar_mosaic::MosaicFrame::to_json` and `animation::encode_png` used scalar
  `base64::STANDARD` on multi-megabyte PNG/WebP frames instead of
  `base64_simd::STANDARD`, and `animation::encode_bytes` eagerly allocated and
  immediately discarded an RGBA buffer up to 64 MiB for `ColorType::Rgba` PNGs.

This change:
- Borrows raw moment gate slices in `nexrad_level2::decode_volume`, validates
  calibration in O(1) via monotone endpoints, calibrates only winning cuts in
  parallel with one 256-entry LUT per cut, uses stack `[usize; 10]` pointer
  arrays, defers `OffsetDateTime` conversion to sweep level, and raises BZip2
  unpack worker caps from 4 to 8.
- Adds `ByteCalibrationCache` (cached 256-entry LUT per `(scale, offset)`),
  stack `[usize; 10]` pointers, `(day, millis)` cut-time tracking, and 8-worker
  BZip2 unpack in `australian_radar::decode`.
- Caches bundled Level III palettes with `OnceLock`.
- Switches `radar_mosaic::MosaicFrame::to_json` and `animation::encode_png` to
  `base64_simd::STANDARD` and avoids allocating an unused RGBA buffer in
  `animation::encode_bytes`.

## Results

Release medians (`11–15` runs per case, identical decoded cut values, timestamps,
and JSON/WebP payloads verified):

| Case | Base ms | Opt ms | Time change |
| --- | ---: | ---: | ---: |
| `nexrad_dense_14cut` (23.2 MB VCP, 14 tilts, REF+RHO) | 48.36 | 21.05 | -56.5% |
| `nexrad_mf94_compressed` (`mrrl_mf94_20261111_100933.ar2v`) | 14.82 | 10.92 | -26.3% |
| `aus_dense_6cut` (6 cuts × 720 radials × 1832 gates) | 3.51 | 2.54 | -27.6% |
| `aus_mf94_compressed` (`mrrl_mf94_20261111_100933.ar2v`) | 12.23 | 9.80 | -19.9% |
| `radar_level3::palette_for` (×1,000) | 2.263 | 0.932 | -58.8% |
| `radar_mosaic::MosaicFrame::to_json` (4 MiB PNG + 32 KiB legend) | 2.47 | 1.29 | -47.8% |

`animation::encode_bytes` also removes a wasted `width * height * 4` byte
allocation (8.3 MiB at 1080p, up to 64 MiB at 16 MP) for RGBA PNG inputs.

## Verification

```text
cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
```
