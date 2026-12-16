# Polar radar rendering, slant-range sampling, and wide base64 encoding

Windows x64, Intel Core i5-1235U, Rust 1.99.1 (`--release`), base `e898e95`.

Profiling `polar_radar::render_with_options` on the bundled NEXRAD Level II
`MF94` sweep (`720` radials × `256` gates) plus slant-range (OPERA/DWD) and
wide 16-bit (>254 levels) variants showed:
- Cold WGS84 `build_projection` was capped at 4 worker threads (1.48 s at
  4096×4096).
- Warm rendering allocated one `Vec<(u8, u16)>` per radial even for 8-bit
  sweeps, chased three indirections per pixel (`offsets -> starts -> radials ->
  codes`), ran `partition_point` on 0–2 element azimuth buckets, evaluated
  `arc.sin()` and `(el + arc).cos()` on every pixel in slant-range mode, and
  used scalar `base64` plus a duplicate JSON copy for wide `zTXt` payloads.
- Indexed PNG encoding used `Filter::Adaptive`, running all five PNG row
  filters per scanline and emitting mixed Paeth/Average/Sub/Up rows.

This change:
- Flattens radial gate codes into contiguous buffers in sorted azimuth order
  (1 byte/gate for `<= 254` levels), precomputes the wide visual LUT once per
  sweep, and stores compact `RadialMeta` structs directly in sorted order.
- Uses linear bucket scan in `AzimuthIndex::lookup_sorted` plus a register-
  cached row-coherent radial fast path (`bearing >= start && bearing <
  next_start`) and early `[min_range_m, max_range_m]` rejection.
- Precomputes exact closed-form `SlantGateTable` ground-distance gate edges per
  unique `(elevation, first_gate_m, gate_spacing_m, len)`, falling back to
  exact `sin`/`cos` within `1e-3` m of a gate boundary.
- Streams `base64_simd::STANDARD.encode_append` directly into the `zTXt` JSON
  buffer in wide mode, sets PNG `Filter::Up`, and raises thread caps from 4 to
  8 (sampling) / 12 (large cold projections).

## Results

Paired alternating release runs (`15` pairs after `2` warmups, independent
medians). Decoded PNG pixel indices and `sharppy-radar` metadata JSON matched
bit-for-bit on every case.

| Case | Base ms | Opt ms | Time change | PNG bytes |
| --- | ---: | ---: | ---: | --- |
| mf94-1024 (warm) | 8.00 | 4.05 | -49.4% | 21,755 -> 22,384 (+2.9%) |
| mf94-2048 (warm) | 27.24 | 9.78 | -64.1% | 60,523 -> 62,919 (+4.0%) |
| mf94-4096 (warm) | 99.11 | 30.84 | -68.9% | 182,674 -> 189,046 (+3.5%) |
| slant-2048 (warm) | 38.31 | 11.75 | -69.3% | 60,472 -> 62,883 (+4.0%) |
| slant-4096 (warm) | 141.08 | 36.94 | -73.8% | 182,610 -> 189,035 (+3.5%) |
| wide-2048 (warm) | 47.91 | 19.38 | -59.5% | 247,565 -> 253,324 (+2.3%) |
| mf94-1024 (cold) | 100.09 | 47.28 | -52.8% | — |
| mf94-2048 (cold) | 365.44 | 196.42 | -46.3% | — |
| mf94-4096 (cold) | 1475.79 | 798.85 | -45.9% | — |

## Reproduction

Decode `rust/weather-core/resources/mrrl_mf94_20261111_100933.ar2v` for site
`MF94`, take reflectivity cut `a`, and render with `render_with_options` at
1024, 2048, and 4096 pixels (`slant-*` sets `elevation_angle = Some(0.5)`,
`wide-2048` perturbs finite gates with `((ri * 7 + gi * 3) % 16) * 0.03125`).
Run regression tests:

```text
cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib polar_radar
```
