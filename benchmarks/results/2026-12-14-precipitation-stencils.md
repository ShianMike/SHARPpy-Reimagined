# Reuse neighbouring precipitation samples

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
The primary measurements below compare this patch directly against main.

For a 2,048 × 1,024 frame, decoding the 1,440 × 721 input once took
about 1.1 ms on the previous performance series. Dense reprojection took
about 36 ms. A single pixel could decode 16 rates even though adjacent
pixels repeatedly request the same four source columns.

Reuse keeps four decoded columns per row on the stack and refreshes only
the entering column for an adjacent stencil. After missing data it reloads
as necessary. The interpolation arithmetic, tie order, polar boundary and
downsampling paths stay unchanged. Final additionally resolves a constant
inner square directly because all four categories match and the clamped
rate has a single possible value.

| Case | Base ms | Reuse ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| dense-720 | 64.583 | 40.654 | 44.280 | -31.4% |
| sparse-720 | 17.376 | 10.428 | 10.690 | -38.5% |
| dry-720 | 6.078 | 3.466 | 4.159 | -31.6% |
| zero-720 | 12.875 | 12.993 | 6.249 | -51.5% |
| low-720 | 16.386 | 16.469 | 12.890 | -21.3% |
| mixed-720 | 71.880 | 39.010 | 46.826 | -34.9% |
| dense-1440 | 69.336 | 48.237 | 49.861 | -28.1% |
| sparse-1440 | 20.249 | 13.735 | 14.318 | -29.3% |
| dry-1440 | 7.404 | 4.037 | 4.864 | -34.3% |
| zero-1440 | 15.637 | 14.807 | 7.904 | -49.5% |
| low-1440 | 19.008 | 18.264 | 13.687 | -28.0% |
| mixed-1440 | 76.152 | 48.178 | 50.581 | -33.6% |

Inputs are labelled by source width. Sparse covers roughly 20% of the grid.
Dry is all missing, zero is finite zero, low is a nonzero band below the
display floor, and mixed alternates categories. The constant check helps
zero and low fields most, and costs some time compared with reuse alone on
varied fields. The final variant improved on the base for all measured cases.

A separate comparison with the preceding local performance series showed
13.7–45.9% less time across these cases. Comparing with main at 1, 4 and 8
workers matched all 4,398,680 output cells per run bit for bit across 336
frames, including reversed inputs, wraparound, gaps, extreme values, custom
scales and polar boundaries. Nine module tests passed.

## Reproduction

One process rotated the starting version every iteration with `RAYON_NUM_THREADS=4`,
three warmups and 15 timed calls per case. The table gives medians for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.
For the intermediate result omit the constant inner square shortcut only.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_pglobalmain -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/map_raster/reproject.rs
#[test]
#[ignore]
fn measure_pglobalmain() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..17 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let (height, width) = (1024, 2048);
    let dims = (width, height);
    let bounds = (-180., 180., -85.05112878, 85.05112878);
    for (rows, cols) in [(361, 720), (721, 1440)] {
        let storm = Array2::from_shape_fn((rows, cols), |(y, x)| {
            ((x / 31 + y / 23) % 4) as f32 * 100.0
                + ((x * 5 + y * 3) % 80) as f32
                + ((x * y) % 113) as f32 * 0.043
        });
        let rain = Array2::from_shape_fn((rows, cols), |(y, x)| {
            if (x / 41 + y / 41) % 5 == 0 {
                storm[[y, x]]
            } else {
                f32::NAN
            }
        });
        let dry = Array2::<f32>::from_elem((rows, cols), f32::NAN);
        let blank = Array2::<f32>::zeros((rows, cols));
        let below = Array2::<f32>::from_elem((rows, cols), 101.);
        let mixed = Array2::from_shape_fn((rows, cols), |(y, x)| {
            ((x * 13 + y * 11) % 4) as f32 * 100. + ((x * 5 + y * 3) % 80) as f32
        });
        let scale = PtypeScale {
            stride: 100.,
            floor: 5.,
            clamp: 80.,
        };
        for (label, input) in [
            ("dense", &storm),
            ("sparse", &rain),
            ("dry", &dry),
            ("zero", &blank),
            ("low", &below),
            ("mixed", &mixed),
        ] {
            time(&format!("{label}-{cols}"), || {
                regular_global_ptype(black_box(input.view()), dims, bounds, scale).unwrap()
            });
        }
    }
}
```

## Samples in milliseconds

```text
base dense-720 63.977 79.251 70.403 77.348 71.279 64.026 61.520 68.006 62.718 66.050 63.798 61.755 63.216 64.583 66.862
reuse dense-720 40.905 38.966 42.391 40.654 42.600 39.245 37.628 40.860 38.294 41.643 44.602 40.123 35.779 34.476 44.482
final dense-720 44.179 47.366 50.160 49.347 44.703 43.162 44.478 41.517 46.724 44.280 50.931 37.312 37.086 36.114 39.142
base sparse-720 19.260 19.774 19.073 18.531 17.393 24.160 18.087 15.730 17.376 15.396 15.848 16.039 15.779 15.192 14.780
reuse sparse-720 12.321 13.675 12.693 11.921 12.760 11.239 10.775 9.713 10.137 9.612 10.428 9.530 9.319 9.567 8.887
final sparse-720 13.243 14.082 13.663 12.554 12.933 13.791 10.305 10.488 10.415 10.354 10.495 10.690 12.313 10.231 10.555
base dry-720 5.227 5.283 5.121 5.513 8.165 6.910 6.599 6.670 5.563 7.163 10.221 7.047 5.786 6.078 6.016
reuse dry-720 2.788 2.851 2.815 2.871 2.894 3.404 3.821 3.466 3.732 4.110 3.875 4.066 3.715 3.171 3.491
final dry-720 4.091 3.376 4.463 3.565 3.548 5.300 4.522 4.159 3.942 5.405 4.761 5.050 4.263 3.953 3.988
base zero-720 10.997 11.566 10.826 13.308 13.083 13.629 12.875 13.075 12.103 11.701 12.838 12.615 15.996 15.477 16.790
reuse zero-720 10.829 11.606 11.003 12.993 14.966 14.323 13.230 12.655 11.745 12.086 11.375 13.994 17.332 14.344 16.454
final zero-720 5.969 5.314 5.141 7.046 8.260 6.117 6.311 6.249 5.579 5.432 5.153 6.449 7.001 7.338 7.889
base low-720 13.971 16.608 16.899 17.094 16.386 17.668 15.975 16.804 16.332 13.306 16.788 17.680 15.664 15.843 13.107
reuse low-720 14.508 17.272 17.526 16.857 16.865 17.323 16.469 16.058 14.054 14.917 16.469 17.179 15.811 18.414 14.877
final low-720 12.263 12.926 13.510 12.620 12.660 13.929 13.193 12.347 12.890 13.001 12.640 12.450 12.466 13.220 12.965
base mixed-720 74.934 66.246 66.578 61.919 73.910 66.813 70.034 75.005 74.847 70.265 73.705 71.469 71.880 73.810 75.296
reuse mixed-720 42.009 40.597 35.817 36.109 36.936 39.624 41.000 42.739 39.010 36.755 35.545 38.353 39.320 36.123 45.552
final mixed-720 52.724 42.625 37.779 46.315 46.588 46.826 45.794 45.707 49.813 51.052 47.069 50.242 53.224 46.060 59.385
base dense-1440 80.599 69.270 72.873 64.154 64.998 74.749 64.020 72.009 74.597 67.289 70.188 69.336 77.965 67.470 67.908
reuse dense-1440 55.508 52.614 48.077 43.990 48.593 48.237 55.805 48.006 43.717 49.636 47.118 48.014 49.454 46.534 52.937
final dense-1440 51.407 55.196 51.992 49.840 47.426 49.209 56.270 57.945 45.068 56.226 49.861 49.666 54.501 48.026 46.231
base sparse-1440 24.982 19.425 18.346 23.566 20.674 19.921 20.249 21.654 21.327 21.618 19.222 19.500 21.028 17.278 19.263
reuse sparse-1440 14.164 13.735 13.829 14.090 13.132 12.535 12.391 14.047 13.917 15.604 13.949 12.514 13.070 13.084 13.365
final sparse-1440 15.341 13.701 11.948 14.161 14.318 14.053 13.976 16.921 15.674 15.987 15.384 12.490 16.380 14.983 13.116
base dry-1440 7.093 7.124 6.702 7.123 7.691 8.051 9.221 7.799 8.000 7.900 7.404 6.437 6.010 7.467 7.204
reuse dry-1440 4.256 3.767 3.420 4.027 4.037 4.233 4.354 4.993 4.078 4.096 4.451 3.438 3.997 3.792 3.699
final dry-1440 4.782 4.696 4.167 4.760 4.938 5.432 5.934 5.094 5.789 5.967 5.915 4.232 4.864 4.582 4.720
base zero-1440 14.348 16.212 15.670 17.091 15.796 14.898 15.382 14.254 16.096 15.637 14.020 14.335 14.258 17.722 19.628
reuse zero-1440 14.807 14.102 14.965 12.172 13.733 15.518 15.407 16.085 15.673 14.538 14.104 12.893 14.715 17.150 18.413
final zero-1440 7.662 8.017 8.136 7.696 7.870 7.904 9.103 7.626 8.155 6.858 6.644 7.201 7.971 8.798 9.952
base low-1440 16.480 19.032 19.455 17.990 18.570 19.629 16.156 18.756 19.023 32.620 39.960 19.008 19.858 16.918 17.632
reuse low-1440 16.642 18.868 17.587 18.264 18.641 19.170 16.597 17.949 19.305 25.162 28.418 18.175 20.044 17.352 17.485
final low-1440 13.345 13.840 13.367 13.687 13.662 13.192 13.431 13.719 14.712 31.882 17.327 15.215 14.151 13.295 12.745
base mixed-1440 74.467 76.225 77.501 74.505 73.479 72.953 87.687 73.570 74.707 76.152 78.089 77.996 83.190 75.661 79.640
reuse mixed-1440 50.804 53.074 45.016 50.524 40.088 60.927 56.158 48.602 47.093 48.110 43.638 48.178 53.423 45.722 45.800
final mixed-1440 50.581 48.230 50.466 53.578 52.961 49.549 52.360 51.373 52.099 49.229 50.282 51.979 50.214 50.450 55.562
```
