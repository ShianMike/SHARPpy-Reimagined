# Raster contour drawing

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Initial 2048 × 1024 smooth fields took 8–11 ms. For each pixel, the
original pass recalculated the levels at up to three positions and stored
a full edge mask. Rows reused the horizontal level. Bands also reused
vertical levels across 32 rows. Final draws straight into each disjoint
band, including a one-row overlap in the input for thick crossings.

Scratch space is now one row of optional levels per active band, instead
of a full frame of booleans. Extremely wide, shallow rasters may use more
scratch space. Map-sized rasters benefit from the smaller working set.

| Case | Base ms | Rows ms | Bands ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| contour_f32_1 | 8.835 | 5.838 | 4.628 | 3.567 | -59.6% |
| contour_f32_2 | 10.553 | 6.424 | 5.448 | 3.990 | -62.2% |
| contour_f64_1 | 9.659 | 6.315 | 5.313 | 3.776 | -60.9% |
| contour_f64_2 | 11.602 | 7.605 | 5.843 | 4.164 | -64.1% |
| contour_rough_1 | 7.241 | 4.191 | 3.700 | 3.261 | -55.0% |
| contour_rough_2 | 7.085 | 4.950 | 3.939 | 4.075 | -42.5% |

Rows marked f64 contain missing samples. Rough crosses a level at almost
every pixel. Thickness 2 adds the right and lower pixels only. A separate
differential test matched 25,207,920 RGBA bytes for 4,680 rasters including
zero dimensions, band boundaries, scalar broadcasts, non-finite samples
and very small or large positive intervals.

## Reproduction

Run order was base, rows, bands, final, final, bands, rows, base. Each process used four Rayon workers,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Each call includes scratch allocation and excludes RGBA setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_contour -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/map_raster.rs
#[test]
#[ignore]
fn measure_contour() {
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
    let (w, h) = (2048usize, 1024usize);
    let n = w*h;
    let v = |i: usize| 1000.0 + ((i%w) as f64*0.017).sin()*28.0 + (i/w) as f64*0.021;
    let a = Buffer::Single((0..n).map(|i| v(i) as f32).collect());
    let b = Buffer::Double((0..n).map(|i| if i%43==0 {f64::NAN} else {v(i)}).collect());
    let c = Buffer::Single((0..n).map(|i| (i*37%113) as f32).collect());
    for (name, values) in [("f32",&a),("f64",&b),("rough",&c)] {
        for thick in [1., 2.] {
            let mut rgba = vec![33; 4*n];
            time(&format!("contour_{name}_{thick}"), || {
                draw_contours(black_box(&mut rgba), values, h, w, 4., [24, 52, 99], thick);
                black_box(&rgba);
            });
        }
    }
}
```

## Samples in milliseconds

```text
ct-base contour_f32_1 9.6852 9.1370 8.7522 9.3985 8.1916 8.3311 8.7908 10.4263 9.2795
ct-base contour_f32_2 10.0602 10.7154 11.9535 8.9832 11.9263 9.7108 11.0121 11.7610 9.3534
ct-base contour_f64_1 9.0698 9.2618 9.6661 9.6562 12.8477 13.0110 10.5205 12.5931 12.9422
ct-base contour_f64_2 11.9383 12.3875 12.2769 13.0940 11.4297 12.9446 12.8627 11.1415 12.4239
ct-base contour_rough_1 8.6727 8.1750 8.5272 6.3162 7.4638 8.3221 8.9464 8.1876 8.4886
ct-base contour_rough_2 8.3910 8.0067 8.1791 8.6958 6.8848 7.0598 6.1152 8.9502 9.5965
ct-rows contour_f32_1 5.3266 5.8158 6.1053 5.7361 5.8713 6.3156 5.6029 6.3306 5.7533
ct-rows contour_f32_2 7.9715 7.4802 5.8503 6.6140 6.5756 6.1954 6.8892 5.8863 6.3938
ct-rows contour_f64_1 5.4220 6.1526 5.4645 6.9789 5.8541 5.6786 6.3978 5.6090 6.2318
ct-rows contour_f64_2 6.2116 7.6944 10.4113 8.8787 7.5513 9.1288 9.3440 8.2434 8.8518
ct-rows contour_rough_1 6.1695 5.0740 4.8283 5.3370 4.3955 4.3455 4.6230 7.0885 5.6388
ct-rows contour_rough_2 5.0434 5.6166 5.1765 6.9566 5.0541 6.4472 5.2665 5.8197 6.6394
ct-bands contour_f32_1 5.1996 5.0691 5.5884 5.1563 4.5052 4.9097 5.7178 4.0186 4.4913
ct-bands contour_f32_2 6.1107 5.4021 5.0329 5.6821 5.4940 5.1932 5.6086 6.1941 5.5177
ct-bands contour_f64_1 4.5518 6.4109 5.5871 4.8518 5.7937 4.7649 5.7899 6.7581 5.6960
ct-bands contour_f64_2 4.8838 5.9985 6.2065 5.3028 6.8129 5.7393 5.9063 6.9110 5.2807
ct-bands contour_rough_1 3.0727 2.8600 3.1566 3.8483 3.5943 4.3105 3.3310 3.0692 3.6147
ct-bands contour_rough_2 3.9375 4.2675 5.1591 3.1149 3.9415 5.8953 3.7802 3.2542 3.7620
ct-final contour_f32_1 3.4615 3.5330 3.5596 3.1338 3.6840 3.6930 3.3567 3.6085 3.0650
ct-final contour_f32_2 3.6513 3.2038 3.5576 3.6867 3.6433 3.6124 4.0665 4.1239 3.3891
ct-final contour_f64_1 4.2290 4.3064 3.5591 3.5783 4.5904 3.7179 3.5455 3.5840 3.9176
ct-final contour_f64_2 3.9012 4.5580 3.8859 3.3254 4.9732 4.6521 5.1684 4.4065 3.9978
ct-final contour_rough_1 2.6403 2.6559 3.3997 3.2528 3.8962 3.2912 3.7713 3.5393 4.0801
ct-final contour_rough_2 4.1681 4.5264 4.3565 4.4079 3.8980 3.3131 4.0883 4.4233 5.3630
ct-final contour_f32_1 3.7044 4.0235 3.9610 3.5746 2.9761 4.4187 4.0119 2.9802 3.0130
ct-final contour_f32_2 4.1740 3.7132 3.9137 4.3452 4.1752 4.1410 4.5268 4.7127 4.6238
ct-final contour_f64_1 3.8264 3.4825 3.9264 4.4365 4.1445 3.5588 3.7254 4.4293 3.6850
ct-final contour_f64_2 4.4050 4.1652 3.5218 4.1631 4.5674 3.7650 3.6066 4.0623 4.5691
ct-final contour_rough_1 3.0775 3.3385 2.7706 3.2685 3.2330 2.8748 3.2928 3.2428 2.7484
ct-final contour_rough_2 4.4499 3.7984 3.2244 4.0617 3.8821 3.3393 3.2056 3.1799 4.4928
ct-bands contour_f32_1 3.7931 3.8780 4.1012 5.7543 4.3131 3.8706 4.8229 4.7511 3.9940
ct-bands contour_f32_2 4.9156 4.7715 5.7231 5.1431 4.9254 5.6347 4.9571 4.6231 5.6297
ct-bands contour_f64_1 4.6351 4.8048 4.8786 6.2642 6.5351 4.8262 5.5299 4.7062 5.0951
ct-bands contour_f64_2 6.2225 6.0368 5.5585 5.8938 5.7912 4.9932 6.1063 5.7702 5.7330
ct-bands contour_rough_1 4.1580 3.7860 4.1366 3.2183 3.5666 3.9827 3.9028 4.9036 3.8682
ct-bands contour_rough_2 3.7342 3.3370 3.6833 4.8177 5.1256 4.6710 3.4801 5.6202 4.9859
ct-rows contour_f32_1 5.6518 5.0002 6.9182 5.5534 6.5394 7.1888 5.8599 6.6703 5.5051
ct-rows contour_f32_2 5.8820 6.4997 6.4534 6.2187 5.8156 5.9184 6.0133 6.6887 6.9647
ct-rows contour_f64_1 6.0094 7.0269 6.1895 7.2136 6.6063 6.9427 6.9540 7.0179 7.5978
ct-rows contour_f64_2 6.4561 7.3680 6.1152 6.5817 7.6584 7.3181 6.9175 6.0750 7.9360
ct-rows contour_rough_1 3.1904 3.4896 2.6682 3.3018 2.6162 2.9322 3.4216 4.0361 3.4225
ct-rows contour_rough_2 3.1849 3.4524 3.2572 3.6855 4.4083 4.8565 4.4293 3.3802 4.6375
ct-base contour_f32_1 7.8004 7.8440 7.4868 9.6882 8.8789 8.4127 8.0549 10.1842 9.4661
ct-base contour_f32_2 12.0162 10.8199 10.2524 9.1166 9.7138 10.3903 10.2088 12.1501 12.0165
ct-base contour_f64_1 7.4098 9.6628 10.4058 9.1456 9.3768 7.7546 9.3150 11.2781 9.3763
ct-base contour_f64_2 10.5435 10.5842 11.7738 10.4720 8.8000 9.7806 10.0338 11.8497 10.4254
ct-base contour_rough_1 5.3661 6.8994 6.3297 6.1873 5.6547 5.3816 7.0163 7.2918 7.1900
ct-base contour_rough_2 8.5634 7.3460 6.3331 5.9138 6.8356 7.1102 5.9425 6.4495 5.8343
```
