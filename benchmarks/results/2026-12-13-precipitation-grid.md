# Precipitation-type map reprojection

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The initial 2048 × 1024 regional profile took 104 ms on a dense precipitation
grid and 50 ms for a scalar field. Every wet output sampled up to 20 encoded
values. The first experiment replaced division with comparisons against the
three exact band edges for strides 10 and 100. The final version also returns
the rate directly and reads interior samples without repeated extrapolation
checks. It retains the original path for borders and the original division
rule for custom band widths.

| Case | Base ms | Edges ms | Final ms | Time change |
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
