# ERA5 distance and nearest-cell calculations

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

For the 721 × 1440 grid the original profile measured 27.76 ms for
great-circle distances, 1.03 ms for the minimum of an existing distance
vector and 4.70 ms copying two coordinate arrays. The new code shares
an indexed parallel iterator between the distance and search routines.
Search compares full distances, breaking ties by flattened index and
keeping the first NaN. Row-major inputs can now be borrowed. For a
standard global grid this avoids three full f64 buffers (23.76 MiB).

The table measures the 2-D NumPy entry point from Rust, including
layout handling, nearest-cell selection and the result tuple. Local
is 41 × 61, regional 281 × 481 and global 721 × 1440. The labels
refer to array sizes. The synthetic grids use perturbations on both
axes. Transposed arrays require a logical-order copy. These timings
exclude file handling and the separate one-dimensional search.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| binding-local | 0.054 | 0.049 | -8.3% |
| binding-regional | 3.485 | 1.291 | -63.0% |
| transpose-regional | 4.073 | 2.005 | -50.8% |
| binding-global | 27.229 | 8.128 | -70.1% |
| transpose-global | 29.863 | 15.566 | -47.9% |

A separate native comparison measured nearest-cell search on contiguous
slices. On the global fixture the original took 21.624 ms, a parallel
distance vector with serial selection took 9.780 ms and direct reduction
took 8.093 ms. Constructing the full vector when requested fell from
20.857 to 7.752 ms. Both local core variants were effectively unchanged
at 0.049 ms for search and 0.046 ms for distances. These comparisons
used nine samples after two warmups in final, vector, base, base, vector,
final, base, vector, final, final, vector, base order.

All 21 focused tests passed including first-NaN selection, cross-chunk
ties and mixed layouts. With 1, 4 and 8 workers, 13,845,489 distances
and 420 searches (both indices and returned coordinates) matched by
bits. The entry point fixture below requires NumPy.

## Reproduction

Run order was base, final, final, base, final, base, base, final. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 9 timed calls per case. Medians pool four processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_eraentry -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/era5_math.rs
#[test]
#[ignore]
fn measure_eraentry() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..11 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    use numpy::{ndarray::Array2, IntoPyArray, PyArrayMethods};
    Python::initialize();
    Python::attach(|py| {
        for (h, w, case) in [
            (41, 61, "local"),
            (281, 481, "regional"),
            (721, 1440, "global"),
        ] {
            let lats: Vec<_> = (0..w * h)
                .map(|i| {
                    89. - 178. * (i / w) as f64 / (h - 1) as f64
                        + 0.23 * ((i % w) as f64 / 57.).sin()
                })
                .collect();
            let lons: Vec<_> = (0..w * h)
                .map(|i| {
                    -180. + 360. * (i % w) as f64 / w as f64 + 0.41 * ((i / w) as f64 / 65.).cos()
                })
                .collect();

            let a = Array2::from_shape_vec((h, w), lats)
                .unwrap()
                .into_pyarray(py);
            let b = Array2::from_shape_vec((h, w), lons)
                .unwrap()
                .into_pyarray(py);
            time(&format!("binding-{case}"), || {
                era5_select_nearest_grid_point_2d(a.readonly(), b.readonly(), 35.2, -97.4).unwrap()
            });
            if case != "local" {
                let v = a.readonly().as_array().t().to_owned().into_pyarray(py);
                let u = b.readonly().as_array().t().to_owned().into_pyarray(py);
                time(&format!("transpose-{case}"), || {
                    era5_select_nearest_grid_point_2d(v.readonly(), u.readonly(), 35.2, -97.4)
                        .unwrap()
                });
            }
        }
    });
}
```

## Samples in milliseconds

```text
era-bd-old binding-local 0.0542 0.0537 0.0542 0.0545 0.0538 0.0537 0.0538 0.0538 0.0536
era-bd-old binding-regional 6.0774 3.7126 3.4444 3.4187 4.7603 3.8239 3.5578 3.6684 4.6452
era-bd-old transpose-regional 4.0470 5.3149 4.0335 4.1323 4.5260 4.4130 4.2797 4.2073 4.1861
era-bd-old binding-global 30.3382 30.3733 30.9393 26.2842 26.5208 25.5845 25.4415 28.6448 27.2286
era-bd-old transpose-global 28.5781 29.7289 29.8541 28.1854 30.3222 29.6631 30.8665 28.8839 31.1958
era-bd-par binding-local 0.0578 0.0532 0.0494 0.0491 0.0491 0.0499 0.0519 0.0564 0.0508
era-bd-par binding-regional 2.0128 1.5736 1.6295 1.5521 1.5121 1.4572 1.3873 1.3279 1.4631
era-bd-par transpose-regional 2.5285 2.2779 2.5494 2.4516 2.9265 3.0485 2.4033 2.4330 2.5612
era-bd-par binding-global 12.8139 10.7182 10.3489 11.8362 10.9928 11.8822 12.6731 14.8398 13.1805
era-bd-par transpose-global 16.2844 17.0381 16.0508 16.3109 17.6071 17.7541 17.2645 18.5635 18.5221
era-bd-par binding-local 0.0534 0.0523 0.0496 0.0520 0.0503 0.0492 0.0492 0.0491 0.0491
era-bd-par binding-regional 1.7757 1.5200 1.5547 1.1144 1.0262 1.1819 1.0416 1.1355 1.0559
era-bd-par transpose-regional 2.9587 2.0045 2.0062 1.6640 1.7468 1.6117 1.6001 1.7642 2.1242
era-bd-par binding-global 8.1486 8.0558 7.5829 8.0638 7.4488 8.0312 7.6556 8.5053 8.1512
era-bd-par transpose-global 15.9062 16.1910 15.2313 15.8795 15.7037 16.4034 16.1031 16.2057 18.8870
era-bd-old binding-local 0.0539 0.0537 0.0536 0.0536 0.0536 0.0537 0.0537 0.0534 0.0536
era-bd-old binding-regional 3.4528 3.4041 3.4345 3.7868 4.0039 3.1935 3.2425 3.2210 3.4603
era-bd-old transpose-regional 3.8307 3.5089 4.3613 4.0465 4.6196 4.0308 4.3223 3.8542 4.1037
era-bd-old binding-global 26.1487 28.6794 27.9015 28.6175 28.5562 26.6543 26.1085 29.2893 28.1724
era-bd-old transpose-global 30.7186 29.4050 29.8316 29.3052 29.7018 29.4412 30.0824 30.2833 32.6068
era-bd-par binding-local 0.0744 0.0502 0.0493 0.0492 0.0486 0.0487 0.0492 0.0492 0.0459
era-bd-par binding-regional 1.2926 1.4081 1.3910 1.4750 1.2897 1.0721 0.9908 0.9708 0.9796
era-bd-par transpose-regional 2.1706 1.9527 1.9484 1.8822 2.4362 2.0595 2.0362 1.9760 2.8646
era-bd-par binding-global 7.2225 8.4090 7.5250 8.0044 7.2309 8.1372 7.8301 7.5498 8.1185
era-bd-par transpose-global 15.2861 16.0887 15.3059 15.1706 14.9488 15.1554 15.2126 15.1070 15.2149
era-bd-old binding-local 0.0542 0.0539 0.0537 0.0538 0.0538 0.0537 0.0536 0.0535 0.0536
era-bd-old binding-regional 3.4876 3.7509 5.4082 3.5865 3.6011 3.4383 3.9273 3.4332 3.4679
era-bd-old transpose-regional 4.5955 4.0044 4.2618 3.9141 3.9555 3.5695 3.6255 3.8143 4.0804
era-bd-old binding-global 26.7783 27.5004 27.2292 27.6712 27.3310 26.2093 28.1307 27.2115 27.4250
era-bd-old transpose-global 29.6065 30.5876 30.2104 28.9720 28.2317 29.5372 30.0922 33.0778 30.9114
era-bd-old binding-local 0.0540 0.0538 0.0538 0.0538 0.0537 0.0538 0.0538 0.0536 0.0536
era-bd-old binding-regional 3.4361 3.4693 3.3942 3.8584 3.4754 3.4830 3.3438 3.5282 3.7646
era-bd-old transpose-regional 4.2555 4.0651 4.5542 3.8525 3.9724 4.2657 4.1546 3.9356 3.7362
era-bd-old binding-global 27.8004 25.8068 26.9724 26.6431 26.7175 26.7565 26.6078 29.4754 25.9349
era-bd-old transpose-global 31.2512 30.8711 29.8727 28.9957 27.6294 32.3752 32.2468 32.2519 29.7309
era-bd-par binding-local 0.0495 0.0492 0.0492 0.0493 0.0493 0.0492 0.0492 0.0491 0.0491
era-bd-par binding-regional 1.4863 1.1145 1.3007 1.1672 0.9860 0.9854 0.9831 1.0061 1.1512
era-bd-par transpose-regional 1.9920 1.9727 1.6316 1.6305 1.5606 1.7000 1.7542 2.1319 1.9308
era-bd-par binding-global 7.2841 10.2476 7.6511 8.4910 9.1050 8.8125 7.7936 7.6337 7.2767
era-bd-par transpose-global 15.2567 15.4274 14.7214 15.1122 15.0772 15.0873 15.4215 15.2508 15.1246
```
