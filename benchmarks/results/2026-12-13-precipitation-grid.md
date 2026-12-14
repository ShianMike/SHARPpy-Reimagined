# Precipitation-type map reprojection

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The initial 2048 × 1024 regional profile took 104 ms on a dense precipitation
grid and 50 ms for a scalar field. Every wet output sampled up to 20 encoded
values. The first experiment replaced division with comparisons against the
three exact band edges for strides 10 and 100. The first patch also returns
the rate directly and reads interior samples without repeated extrapolation
checks. It retains the original path for borders and the original division
rule for custom band widths.

| Case | Base ms | Edges ms | First ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| global_storm | 60.971 | 39.386 | 29.148 | -52.2% |
| regional_storm | 101.549 | 80.383 | 35.590 | -65.0% |
| global_rain | 17.235 | 13.456 | 11.407 | -33.8% |
| regional_rain | 32.610 | 27.780 | 17.524 | -46.3% |

Storm covers all source cells. Rain keeps approximately one fifth. A separate
comparison of 360 grids with varied strides, reversed axes, non-finite values
and boundary coordinates matched 926,419 results by non-NaN bits and NaN
position. The four-corner category vote, tie order and clamps are unchanged.

## Reproduction

Run order was base, edges, final, final, edges, base. Each process used four Rayon workers,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_ptype -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/map_raster/reproject.rs
#[test]
#[ignore]
fn measure_ptype() {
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
    let storm = Array2::from_shape_fn((rows, cols), |(y, x)| {
        let amount = ((x * 5 + y * 3) % 80) as f32 + ((x * y) % 113) as f32 * 0.043;
        ((x / 31 + y / 23) % 4) as f32 * 100.0 + amount
    });
    let rain = Array2::from_shape_fn((rows, cols), |(y, x)| {
        if (x / 41 + y / 41) % 5 == 0 { storm[[y, x]] } else { f32::NAN }
    });
    let scale = PtypeScale { stride: 100., floor: 5., clamp: 80. };
    let x = Array1::from_shape_fn(w*h, |i| (i%w) as f64*cols as f64/w as f64 + (i/w) as f64*0.013);
    let y = Array1::from_shape_fn(w*h, |i| (i/w) as f64*rows as f64/h as f64 + (i%w) as f64*0.009);
    for (label, input) in [("storm", &storm), ("rain", &rain)] {
        time(&format!("global_{label}"), || regular_global_ptype(
            black_box(input.view()), (w,h), (-180.,180.,-90.,90.), scale).unwrap());
        time(&format!("regional_{label}"), || regional_ptype(
            black_box(input.view()), x.view(), y.view(), (w,h), scale).unwrap());
    }
}
```

## Samples in milliseconds

```text
frame-base global_storm 75.0989 74.6345 73.0846 60.6792 66.4601 61.2626 63.0684
frame-base regional_storm 110.4909 108.7637 107.8735 101.7288 99.0150 103.0774 106.3589
frame-base global_rain 17.9393 17.4187 16.2926 17.8780 19.6019 18.9952 18.3524
frame-base regional_rain 31.8816 30.8974 31.1326 33.2689 32.7446 33.3850 27.3873
ptype-edges global_storm 38.7267 36.3314 36.6949 36.8316 39.3229 37.0751 38.3353
ptype-edges regional_storm 71.1533 74.2826 76.2322 73.3658 74.7887 72.6041 76.4953
ptype-edges global_rain 12.6796 12.9529 13.3950 13.0719 12.4559 12.1644 12.1704
ptype-edges regional_rain 25.3389 25.0950 24.9849 25.0920 29.0320 26.0563 26.8957
ptype-simple global_storm 29.3579 28.0947 30.2047 28.5932 27.6308 29.5777 33.4474
ptype-simple regional_storm 34.9002 35.3531 36.1486 36.4679 36.4650 34.8084 39.9367
ptype-simple global_rain 11.6755 11.3856 12.7113 11.4301 11.0282 10.7068 11.0244
ptype-simple regional_rain 17.6060 19.3140 16.7604 17.1616 17.1474 19.1718 17.3108
ptype-simple global_storm 28.9385 30.0897 27.6554 28.2582 28.4012 31.8091 31.4734
ptype-simple regional_storm 33.7346 35.2917 34.5120 34.1691 36.8610 35.8268 38.2403
ptype-simple global_rain 11.4173 11.6991 11.4702 11.3960 10.9289 10.9887 12.2270
ptype-simple regional_rain 17.7956 17.3067 17.4614 17.2543 18.3444 17.5869 18.6077
ptype-edges global_storm 39.6557 40.5199 43.3619 42.2461 42.7931 39.4498 39.7617
ptype-edges regional_storm 102.9918 103.1123 92.9061 91.1771 84.2699 88.9995 87.1636
ptype-edges global_rain 19.9978 18.8832 16.5385 14.4514 14.1208 14.1048 13.5173
ptype-edges regional_rain 27.3217 28.2389 28.6556 31.7768 32.2481 32.4673 30.3065
frame-base global_storm 62.1898 55.1104 59.9250 58.6309 55.3463 54.6132 57.6977
frame-base regional_storm 110.1381 101.3701 96.0717 97.7052 93.3027 95.4562 98.1015
frame-base global_rain 15.9245 16.2345 17.0522 20.0037 16.8984 16.1183 15.6288
frame-base regional_rain 29.5051 89.6012 41.9538 34.4616 32.0157 33.5044 32.4759
```

## Follow-up on sparse fields

The first version above is commit `f60ab39`. The patch also skips cells
where no corner can vote, even with a zero rate floor, and derives regional
fractions from the clamped integer positions. In a rotating comparison of
five variants with 20 samples each, this reduced sparse times from 13.716
to 10.573 ms globally and 25.598 to 19.644 ms regionally relative to
`f60ab39`. Dense times were comparable (36.220 to 35.618 ms globally
and 42.541 to 40.880 ms regionally).

The independent branch rerun below used the same fixture and configuration
as the first experiment, in order base, first, patch, patch, first, base.
The last column compares the patch with main.

| Case | Base ms | First ms | Patch ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| global_storm | 73.463 | 36.313 | 36.371 | -50.5% |
| regional_storm | 133.739 | 45.088 | 41.321 | -69.1% |
| global_rain | 22.298 | 14.445 | 11.509 | -48.4% |
| regional_rain | 40.538 | 21.131 | 17.408 | -57.1% |

```text
frame-base global_storm 88.5553 83.7024 78.0750 70.5254 73.9193 78.0109 72.9930
frame-base regional_storm 138.6249 137.1013 137.7352 125.0837 129.2304 116.9669 118.1919
frame-base global_rain 23.5766 22.2245 21.2379 17.1287 18.2784 24.6492 21.5044
frame-base regional_rain 42.3310 46.1436 35.4040 40.6319 36.5314 35.3187 39.1873
ptype-simple global_storm 34.9093 34.3833 43.6495 43.4012 39.7071 33.3595 36.2861
ptype-simple regional_storm 45.5097 38.4684 42.5395 50.8342 47.0915 43.0783 42.0994
ptype-simple global_rain 19.6413 14.4904 14.4005 14.7487 18.5301 14.0937 15.8378
ptype-simple regional_rain 21.0485 20.7206 19.4679 21.2143 18.0035 21.2806 19.8619
ptype-final global_storm 37.7807 37.0180 34.6839 33.8316 38.0987 37.4523 37.6217
ptype-final regional_storm 46.4523 47.9635 45.3087 39.5772 40.9226 40.0189 39.7140
ptype-final global_rain 12.3828 10.7743 9.5748 14.4997 13.3803 10.4132 10.1510
ptype-final regional_rain 18.9164 16.3927 15.7418 19.5534 22.4339 16.2375 16.1123
ptype-final global_storm 38.8040 35.4993 36.7216 36.0196 32.1582 32.5962 35.9262
ptype-final regional_storm 46.5300 36.9576 40.1777 42.1691 41.7189 36.2575 43.6471
ptype-final global_rain 10.7667 11.0122 12.9223 12.5481 12.4572 11.2003 11.8179
ptype-final regional_rain 19.8452 16.8346 15.7142 16.1696 17.9808 18.5545 19.2455
ptype-simple global_storm 43.1466 39.6543 33.6082 34.5288 36.3395 39.6012 32.1594
ptype-simple regional_storm 44.0160 44.6657 47.6795 46.4787 40.5251 46.2337 53.6105
ptype-simple global_rain 12.3748 13.9565 15.1176 10.9897 13.4413 14.7211 13.3976
ptype-simple regional_rain 18.2421 21.5115 22.4210 21.5876 22.0623 22.0729 19.5317
frame-base global_storm 71.5950 69.8700 67.8262 74.5438 74.5874 73.0063 70.3102
frame-base regional_storm 129.2901 134.9953 140.2508 126.3605 134.4854 132.9927 148.5314
frame-base global_rain 22.8215 22.2694 22.3272 23.9538 24.3797 22.9422 21.3482
frame-base regional_rain 45.2565 34.8871 35.9523 45.2551 43.1791 40.4451 43.8079
```
