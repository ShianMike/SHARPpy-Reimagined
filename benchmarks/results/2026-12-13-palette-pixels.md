# Native palette colorization

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

A 2048 × 1024 frame with a 24-stop palette took 6–10 ms in profiling.
Cells reads the lookup table and writes the output as fixed four-byte
pixels. Final copies whole RGBA entries and clears alpha only for hidden
cells. The stepped lookup, source precision and threshold rules are
unchanged. Measurements include construction of the 1,024-entry table
for continuous palettes.

| Case | Base ms | Cells ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| palette_f32_true | 8.964 | 6.561 | 6.565 | -26.8% |
| palette_f32_false | 7.804 | 3.870 | 4.305 | -44.8% |
| palette_f64_true | 10.123 | 7.494 | 7.052 | -30.3% |
| palette_f64_false | 6.566 | 4.351 | 4.064 | -38.1% |

True means stepped colors and false means continuous colors. The f64
fixture has gaps. Timings varied between runs. A separate nine-sample
comparison showed 32–34% less time for continuous palettes and only
5–8% less for stepped ones. The continuous improvement was more consistent.
A separate reference comparison matched 56,646,144 RGBA bytes, including
non-finite inputs, broadcast buffers and transparent colors.

## Reproduction

Run order was base, cells, final, final, cells, base. Each process used four Rayon workers,
two warmups and 13 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_palette -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/map_raster.rs
#[test]
#[ignore]
fn measure_palette() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..15 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let n = 2048 * 1024;
    let values: Vec<_> = (0..n).map(|i| ((i*7%1234) as f32-400.)*0.13).collect();
    let gaps = Buffer::Double(values.iter().enumerate().map(|(i,&v)| {
        if i%13==0 { f64::NAN } else { f64::from(v) }
    }).collect());
    let single = Buffer::Single(values);
    for (label,input) in [("f32",&single),("f64",&gaps)] {
        for stepped in [true, false] {
            let stops = (0..24).map(|i| ((i as f64-5.)*6., format!("#ab{:02x}55",i*10))).collect();
            let pal = Palette::new(stops, stepped, None, None).unwrap();
            time(&format!("palette_{label}_{stepped}"), || {
                pal.colorize(black_box(input), n, 1024).unwrap()
            });
        }
    }
}
```

## Samples in milliseconds

```text
frame-base palette_f32_true 6.5932 8.8109 7.8225 8.3901 7.6646 8.6475 7.7046 6.7979 6.9652 9.3125 12.2274 9.2327 10.2121
frame-base palette_f32_false 7.8246 7.8742 7.8817 7.7850 8.5044 8.5545 7.9600 7.9506 8.0229 7.8029 7.8049 7.8272 8.0277
frame-base palette_f64_true 8.0857 11.2598 9.6240 9.1628 9.9406 9.4739 8.8187 10.3665 8.8060 9.5358 8.9892 10.4248 8.6995
frame-base palette_f64_false 6.3257 6.4542 6.5539 5.1985 6.5890 5.7154 6.0602 5.9131 5.8519 6.1392 5.9123 5.9398 5.8136
palette-cells palette_f32_true 8.0371 7.0423 5.8600 5.8966 7.4107 6.6533 7.5403 5.9606 7.0544 7.1315 6.2666 7.1880 5.5764
palette-cells palette_f32_false 3.8924 3.8497 4.5655 3.3710 3.4123 3.6123 4.2723 4.3075 3.3992 3.6389 4.0221 3.8876 3.4615
palette-cells palette_f64_true 5.4555 7.1704 5.8254 6.7834 5.7055 5.4583 7.1882 6.7064 6.9674 5.4802 5.8465 7.2381 5.8840
palette-cells palette_f64_false 3.3333 3.2681 3.5155 3.5845 3.4066 3.8450 3.0859 4.1810 3.9133 3.6283 3.6187 3.5765 3.5663
pal-final palette_f32_true 6.5665 5.4842 7.5555 5.9026 6.4940 5.4773 5.6415 7.6022 6.0739 5.9345 5.6825 5.8411 6.7541
pal-final palette_f32_false 3.7095 3.5452 3.5174 4.5164 5.6088 4.2183 4.5078 4.2663 3.9269 5.0258 5.8464 4.5148 4.0465
pal-final palette_f64_true 7.6400 7.1639 6.9399 8.9164 8.0418 6.6315 8.0179 9.3486 7.2451 7.2701 7.4755 9.0533 7.2931
pal-final palette_f64_false 4.4232 4.3352 3.9032 4.4535 4.7834 4.4252 4.1805 4.4814 4.6169 3.7458 4.3244 4.0461 3.5731
pal-final palette_f32_true 7.5831 7.2529 7.4390 7.0928 6.6417 6.4051 9.5979 7.0954 6.3995 6.3591 7.3695 6.9353 6.5631
pal-final palette_f32_false 4.6317 4.3894 5.5118 4.0092 4.3436 4.0821 4.1829 5.0177 4.5000 3.8650 4.4152 3.9649 3.3274
pal-final palette_f64_true 5.3572 6.9327 5.8691 5.6125 7.4912 5.4510 6.6014 7.4743 5.9059 6.9335 5.3920 6.8163 6.8377
pal-final palette_f64_false 3.4608 3.2768 3.4396 4.7838 3.9766 3.7298 4.0826 3.7914 3.3904 3.1339 3.4497 4.4878 5.2533
palette-cells palette_f32_true 7.3868 7.4163 7.2123 6.0201 6.8321 6.0082 5.7993 6.4696 5.9114 6.3825 5.7058 5.5449 7.8322
palette-cells palette_f32_false 4.6553 4.2220 3.9349 4.0344 4.0759 3.6627 3.5470 3.6910 4.1551 3.7852 3.7583 3.8523 3.9226
palette-cells palette_f64_true 8.2401 7.7498 8.8346 8.0445 9.1858 7.8829 7.7951 9.5993 8.0211 9.5063 8.4158 8.9017 8.8962
palette-cells palette_f64_false 4.5211 4.5730 5.4557 5.8823 4.9519 5.0363 4.8664 5.0940 5.1006 5.8438 5.3561 4.7283 4.7884
frame-base palette_f32_true 8.1469 9.5191 7.0922 9.2803 7.8137 9.9276 9.0221 9.5752 9.9383 8.9057 10.4148 9.6922 9.5383
frame-base palette_f32_false 7.3468 7.2323 6.9602 6.8875 7.1937 7.5490 7.0512 7.3031 7.0568 8.1293 7.9622 7.6691 7.7588
frame-base palette_f64_true 10.1784 10.5733 11.1314 10.4098 10.5691 10.0898 10.0227 10.1701 10.5020 10.5455 10.0976 10.9930 10.1479
frame-base palette_f64_false 7.2543 7.1382 7.0532 7.4032 7.2697 7.0659 6.5782 7.4840 7.0379 6.8153 6.4849 6.6344 6.5792
```
