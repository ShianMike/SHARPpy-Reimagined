# Wind grid cell packing

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The bridge samples winds at half the 2048 × 1024 frame dimensions.
The original 1024 × 512 packing pass took about 6–7 ms with full coverage
in the initial profile. Wrap replaces the floating remainders with one
bounded turn adjustment and a post-round north check. Final also fills
disjoint groups of 4,096 output cells directly. A separate trial writing
one cell per fallible Rayon item showed no consistent gain and was dropped.

| Case | Base ms | Wrap ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| wind_flat_full | 7.419 | 5.822 | 4.647 | -37.4% |
| wind_lambert_full | 10.654 | 9.473 | 8.666 | -18.7% |
| wind_flat_partial | 4.750 | 3.622 | 2.686 | -43.4% |
| wind_lambert_partial | 6.119 | 5.515 | 4.630 | -24.3% |

Flat cases use geographic directions. Lambert cases include the original
grid convergence calculation. The partial frame masks the center columns.
The measurements exclude NumPy sample gathering and transport.
A separate differential run matched 7,274,244 packed cells, covering masked
and non-finite data, signed zeros, small values and varied grid geometry.
The f32 radians and degrees steps and the f64 convergence are unchanged.
For unrotated values in [360, 450], subtracting 360 is exact in either
precision. Both paths round only after wrapping.

## Reproduction

Run order was base, wrap, final, final, wrap, base. Each process used four Rayon workers,
two warmups and 15 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_wind -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/wind_grid.rs
#[test]
#[ignore]
fn measure_wind() {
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
    let (w,h) = (1024usize,512usize);
    let n = w*h;
    let u: Vec<_> = (0..n).map(|i| (i%43) as f32-18.).collect();
    let v: Vec<_> = (0..n).map(|i| (i%71) as f32-35.).collect();
    let ids: Vec<_> = (0..n).collect();
    let inside = vec![true;n];
    let mask: Vec<_> = (0..n).map(|i| i%w < 260 || i%w >= 780).collect();
    for (name, area) in [("full", &inside), ("partial", &mask)] {
        time(&format!("wind_flat_{name}"), || pack(black_box(&u), &v, &ids, area, None).unwrap());
        time(&format!("wind_lambert_{name}"), || pack(black_box(&u), &v, &ids, area, Some(LambertGrid {
            width: w, x0: -2500000., y0: -1100000., spacing: 3000., rho0: 7400000.,
        })).unwrap());
    }
}
```

## Samples in milliseconds

```text
wind-base wind_flat_full 7.0227 6.4293 6.8003 7.9765 6.4411 7.5414 5.4233 6.1633 6.3959 5.9450 7.1158 5.7467 5.6179 6.9891 6.8928
wind-base wind_lambert_full 7.9847 6.7273 8.0301 9.0605 7.3880 6.8733 8.7752 10.8386 10.7848 7.3585 9.6778 9.2773 9.1574 8.9743 10.8264
wind-base wind_flat_partial 4.5947 4.6263 5.4184 4.6513 4.6759 5.4065 3.6845 3.2055 3.8165 5.0202 4.5934 4.0276 4.4269 5.0019 3.6161
wind-base wind_lambert_partial 5.1510 5.0960 5.5538 5.1534 4.5873 6.0190 6.4564 5.6726 5.8349 5.3551 5.8518 6.3534 6.1522 5.2424 6.6424
wind-wrap wind_flat_full 5.8200 4.9138 5.0482 4.6888 5.3257 5.0212 6.2949 5.6477 5.2774 6.2018 5.2040 5.8234 6.1711 5.5999 6.2295
wind-wrap wind_lambert_full 9.4505 8.2949 8.2644 9.4952 8.6040 9.2070 10.1321 9.3696 8.7066 8.5248 9.8599 9.9768 10.2862 10.7375 10.6017
wind-wrap wind_flat_partial 3.3886 3.6586 3.6025 4.4247 3.7177 3.6244 3.7635 3.6562 3.5873 3.5042 3.6186 3.9586 4.5627 3.3579 3.4142
wind-wrap wind_lambert_partial 5.9295 5.4852 5.5444 5.3459 6.0040 5.4122 5.2965 6.2547 5.6714 5.9058 5.1711 5.6119 6.6017 6.3506 4.6463
wind-block wind_flat_full 5.0174 5.8119 4.4194 5.7512 4.4768 4.4832 5.6893 5.0194 3.9995 5.0945 5.6857 4.6853 5.0623 6.7594 5.1486
wind-block wind_lambert_full 9.3796 8.6065 9.1829 7.9734 10.6925 8.6962 8.8418 9.7433 9.4427 8.0877 9.2794 8.5630 7.4537 9.2099 7.2390
wind-block wind_flat_partial 3.0242 2.4230 2.6022 2.5142 2.5953 2.7299 2.6912 2.7619 2.5909 2.3727 3.1655 2.9786 2.9477 3.1245 2.7460
wind-block wind_lambert_partial 4.2544 4.1103 4.2100 4.8886 4.6723 4.5872 5.0810 5.3256 5.0170 3.4908 3.5951 4.8541 4.9791 5.1061 5.2261
wind-block wind_flat_full 4.7212 4.0842 4.6089 3.6770 3.5511 4.3661 5.6006 3.7251 4.4098 5.1167 4.2196 4.2260 4.2344 5.8505 4.4479
wind-block wind_lambert_full 7.9186 7.5505 8.5184 8.6350 8.8266 8.2561 9.0908 8.6983 7.5410 8.6262 8.7156 9.3674 8.8434 8.2128 7.8738
wind-block wind_flat_partial 1.9954 2.2952 2.6813 2.5901 2.3382 2.2573 2.7816 2.4640 2.8353 2.4336 2.9931 2.7680 2.0972 2.8925 3.0325
wind-block wind_lambert_partial 4.3020 4.2335 5.4670 3.9029 4.8393 4.5304 3.8260 4.7029 3.9080 4.7615 5.2007 4.5278 4.7908 4.5134 3.4489
wind-wrap wind_flat_full 5.9843 7.0931 5.3646 5.8528 6.2238 5.9044 6.6717 5.2349 6.1242 5.4825 5.9433 6.5468 6.2067 5.0279 5.1133
wind-wrap wind_lambert_full 7.3486 9.7976 8.9628 9.2232 9.8561 9.6774 9.8032 9.1218 7.4440 9.6823 11.0597 8.4193 9.8154 7.9311 9.9023
wind-wrap wind_flat_partial 4.0676 3.0650 3.3345 2.8828 3.2889 3.2207 3.7380 3.3974 4.7435 3.9580 3.7747 4.1625 3.5900 4.0438 3.5414
wind-wrap wind_lambert_partial 5.6296 5.3002 5.8421 5.0960 5.4371 5.2010 6.6317 5.0175 5.6652 4.6663 5.1111 5.4619 6.3329 5.4127 6.6940
wind-base wind_flat_full 8.5083 6.0642 8.4652 8.4743 8.6082 7.2963 9.4850 9.3074 9.1150 9.6836 8.4944 8.3328 8.8149 9.2589 9.0363
wind-base wind_lambert_full 10.5230 12.7994 11.6223 11.1041 9.5752 11.9723 10.9148 11.3103 11.4246 9.1110 11.3522 11.4188 11.6948 12.7650 11.3407
wind-base wind_flat_partial 5.6018 5.2423 4.1953 5.3639 4.5739 4.4842 5.1260 6.0055 4.9146 4.8242 4.9011 4.6231 4.9635 6.6610 4.9521
wind-base wind_lambert_partial 5.4549 6.3139 7.4394 6.7390 6.0851 6.6232 6.4134 7.0952 6.3564 6.2163 5.9009 5.6944 6.3547 6.3134 6.4744
```
