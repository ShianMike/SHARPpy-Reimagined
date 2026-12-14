# Scalar map reprojection

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

A 2048 × 1024 regional field took about 50 ms in the initial profile.
The finite-sum variant checks the f64 cubic result once and computes the
bilinear fallback only when needed. The direct variant also reads interior
stencils without extrapolation checks. The final variant reuses the integer
parts of clamped nonnegative regional coordinates to compute fractions.

| Case | Base ms | Finite ms | Direct ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| global_dense | 22.747 | 13.347 | 13.360 | 10.904 | -52.1% |
| regional_dense | 46.327 | 40.345 | 26.565 | 21.637 | -53.3% |
| global_gaps | 21.103 | 14.480 | 12.181 | 11.146 | -47.2% |
| regional_gaps | 47.468 | 39.651 | 25.443 | 22.057 | -53.5% |

Gaps omit every eleventh diagonal. A separate comparison across 360 grids
matched 926,419 outputs by non-NaN bits and NaN position, including reversed
axes, half cells, extreme values and non-finite inputs. The final coordinate
change applies only to regional sampling. Differences on global inputs
between direct and final reflect run and code generation variability.

## Reproduction

Run order was base, finite, direct, final, final, direct, finite, base. Each process used four Rayon workers,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_scalar -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/map_raster/reproject.rs
#[test]
#[ignore]
fn measure_scalar() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..9 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    use numpy::ndarray::Array1;
    let (w, h) = (2048, 1024);
    let (cols, rows) = (720, 361);
    let field = Array2::from_shape_fn((rows, cols), |(y, x)| {
        ((x * 5 + y * 3) % 80) as f32 + ((x * y) % 113) as f32 * 0.043
    });
    let gaps = Array2::from_shape_fn((rows, cols), |(y, x)| {
        if (x + 2*y) % 11 == 0 { f32::NAN } else { field[[y, x]] }
    });
    let x = Array1::from_shape_fn(w*h, |i| (i%w) as f64*cols as f64/w as f64 + (i/w) as f64*0.013);
    let y = Array1::from_shape_fn(w*h, |i| (i/w) as f64*rows as f64/h as f64 + (i%w) as f64*0.009);
    for (label, input) in [("dense", &field), ("gaps", &gaps)] {
        time(&format!("global_{label}"), || regular_global(
            black_box(input.view()), (w,h), (-180.,180.,-90.,90.)).unwrap());
        time(&format!("regional_{label}"), || regional(
            black_box(input.view()), x.view(), y.view(), (w,h)).unwrap());
    }
}
```

## Samples in milliseconds

```text
frame-base global_dense 21.2193 21.8440 23.9026 25.4253 22.9763 22.4207 25.9472
frame-base regional_dense 46.1197 45.2372 43.3991 42.9227 44.3064 46.5820 45.2477
frame-base global_gaps 19.4558 18.5578 19.0062 18.7707 19.0947 20.7864 19.2117
frame-base regional_gaps 40.7728 42.1280 48.1919 43.5171 44.4198 43.3108 42.8912
scalar-finite global_dense 12.2008 12.2382 14.4740 13.2954 13.3813 13.6874 12.6811
scalar-finite regional_dense 39.2192 36.8427 38.4447 41.9081 37.6788 40.1211 40.2635
scalar-finite global_gaps 14.6753 14.8706 17.9489 15.0878 15.8204 13.7401 13.5196
scalar-finite regional_gaps 40.5644 41.0022 40.2406 38.8866 38.0540 38.3685 39.9270
scalar-direct global_dense 12.3770 13.3141 13.6901 13.7339 11.3649 13.4059 12.7881
scalar-direct regional_dense 26.1841 26.8277 26.1680 26.3018 28.4437 28.4645 28.3602
scalar-direct global_gaps 12.3306 14.7141 12.3860 12.2928 12.6727 12.8909 13.1463
scalar-direct regional_gaps 29.0346 29.9491 29.8814 29.5141 30.9946 33.0936 28.0796
scalar-frac global_dense 11.4837 11.3984 10.1712 11.5579 13.2792 12.5258 10.6139
scalar-frac regional_dense 23.4649 22.9113 23.3036 22.4685 21.7883 21.4856 21.1111
scalar-frac global_gaps 11.1625 11.1297 11.6372 11.7879 13.5485 11.3726 12.6769
scalar-frac regional_gaps 22.0606 23.7674 24.7903 22.9385 22.5655 22.0541 22.1987
scalar-frac global_dense 10.1742 10.6810 10.8518 10.2641 11.0361 10.9562 10.0996
scalar-frac regional_dense 20.0128 19.0377 22.3419 21.1640 20.0069 23.6495 20.5811
scalar-frac global_gaps 11.7437 10.4383 10.6871 10.7094 10.2228 10.9134 10.9224
scalar-frac regional_gaps 22.3490 21.1500 21.1001 20.4491 21.9427 21.3140 20.6064
scalar-direct global_dense 11.2726 11.5882 12.3308 13.9819 15.3141 18.1068 16.3842
scalar-direct regional_dense 24.3449 26.1747 26.1449 27.0443 27.8593 24.4864 27.9144
scalar-direct global_gaps 11.6512 11.4167 11.9879 12.0694 11.8780 11.2704 11.8066
scalar-direct regional_gaps 22.8069 22.3100 22.7469 22.7007 22.5487 22.5331 22.2973
scalar-finite global_dense 15.3682 15.3978 16.0283 14.5655 13.3127 13.2610 13.1443
scalar-finite regional_dense 44.1991 42.1708 46.6432 47.1236 41.0008 40.4266 40.2352
scalar-finite global_gaps 14.2295 15.3359 14.7141 13.7628 14.2838 13.2577 13.9099
scalar-finite regional_gaps 39.7337 40.6115 39.5677 40.8554 37.1821 37.0202 38.3657
frame-base global_dense 22.5169 25.0635 21.0092 21.6531 22.1962 23.8163 23.6865
frame-base regional_dense 45.6534 46.5337 47.3782 46.8224 46.6852 48.4386 46.7631
frame-base global_gaps 22.3160 22.4255 21.8894 21.7402 21.4187 22.3705 25.6366
frame-base regional_gaps 50.6514 48.7543 54.1001 49.7963 53.2023 51.0427 46.7431
```
