# GOES satellite fixed-grid rendering, HDF5 I/O, and S3 listing

Windows x64, Intel Core i5-1235U, Rust 1.99.1 (`--release`), base `e898e95`.

A stage profile of `render_goes_frame` on 4M-pixel GOES frames showed roughly
55% of time in fixed-grid reprojection and pixel colour mapping (calling
`atan()`, `asin()`, per-pixel sample unpacking, and `sqrt()` or colour-stop
binary search up to 4 million times), ~20% in sequential single-threaded HDF5
dataset reads plus a redundant full-payload copy on owned buffers, and ~20% in
adaptive five-filter RGBA PNG encoding.

This change:
- Replaces per-pixel `atan()` / `asin()` with exact monotone `tan`/`sin`
  midpoint tables (`AxisLookup` + `AxisCursor`), falling back to exact
  trigonometric evaluation within `1e-11` of any midpoint or endpoint.
- Computes the exact needed source hyperslab for viewports contained inside the
  sector, reads `CMI` and `DQF` concurrently, parallelizes chunk-aligned HDF5
  `read_slice` decoding across threads, and uses `Hdf5File::from_vec_with_options`
  via `render_goes_frame_owned` to avoid copying owned payloads.
- Precomputes exact colour LUTs for packed integer `CMI` and byte `DQF` fast
  checks, encodes visible frames as lossless 2-byte `GrayscaleAlpha` PNGs, and
  uses PNG `Filter::Up` with `Compression::Fast`.
- Eliminates full-document uppercase copies and per-tag string allocations in
  `parse_listing`, and issues the three hourly S3 listing requests concurrently
  with `tokio::try_join!`.

## Results

Paired alternating release runs (`15` pairs after `3` warmups, independent
medians). Decoded RGBA pixels, `coverage_fraction`, and `native_resolution_km`
matched bit-for-bit across every case.

| Case | Base ms | Opt (`&[u8]`) ms | Change | Opt (owned) ms | Change (owned) | PNG bytes |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| visible-260000 | 33.94 | 22.49 | -33.8% | 13.49 | -60.2% | 563,149 -> 233,259 (-58.6%) |
| visible-4000000 | 116.88 | 44.19 | -62.2% | 35.80 | -69.4% | 6,575,434 -> 2,890,465 (-56.0%) |
| visible-zoom-ok | 62.83 | 19.92 | -68.3% | 10.91 | -82.6% | 1,115,695 -> 594,469 (-46.7%) |
| infrared-1200000 | 68.49 | 25.07 | -63.4% | 24.59 | -64.1% | 2,318,163 -> 2,339,704 (+0.9%) |
| infrared-real-4000000 | 164.78 | 63.21 | -61.6% | 60.88 | -63.1% | 5,767,633 -> 5,389,609 (-6.6%) |
| infrared-noaa226-4m | 166.24 | 46.68 | -71.9% | 45.42 | -72.7% | 5,767,633 -> 5,389,609 (-6.6%) |
| infrared-noaa226-zoom | 40.14 | 3.93 | -90.2% | 2.96 | -92.6% | 141,046 -> 140,685 (-0.3%) |

`parse_listing` on a 500-key S3 XML payload (137 KB) improved from `0.298 ms`
to `0.174 ms` (`-41.6%`) while removing two full-document allocations.

## Reproduction

Generate deterministic NetCDF4 inputs matching the existing GOES fixed-grid
conventions (`2026-12-14-goes-packed-imagery.md`):
- `visible-*`: 5,000 × 3,000 contiguous `i2` (`_Unsigned="true"`) CMI + `u1` DQF.
- `infrared-1200000`: 2,500 × 1,500 zlib-1 periodic pattern.
- `infrared-real-4000000` and `infrared-noaa226-*`: 2,500 × 1,500 zlib-1 smooth
  sinusoidal cloud field with deterministic noise, single-chunk and NOAA-style
  `226 × 226` chunking respectively.
- `*-zoom-*`: regional bounds `(-103, -94, 33, 38)`.

Run regression checks:

```text
cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib satellite
```
