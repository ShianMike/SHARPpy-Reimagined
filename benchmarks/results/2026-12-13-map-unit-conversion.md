# Converting pressure and contour height fields

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

An initial profile spent 18.5–23.6 ms copying a contiguous grid
before applying its unit conversion. The middle version copies from
a contiguous slice when available. The final implementation converts
each input straight into the f32 output, visiting logical rows for
nonstandard strides. This eliminates a temporary 31.7 MiB f64 vector
on a 2880 × 1441 field.

The original binding held the interpreter lock while copying inputs
and released it for arithmetic on the owned vector. The new binding
keeps the input borrowed during the single pass. The complete pass
took less time here than the original copy alone. The timings cover
native conversion from an ndarray view through output construction.
They exclude binding overhead and do not measure interpreter contention.

| Case | Base ms | Slice copy ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| pressure | 26.923 | 15.703 | 9.080 | -66.3% |
| height | 24.569 | 13.720 | 5.821 | -76.3% |
| transpose | 95.589 | 93.324 | 18.515 | -80.6% |

All shapes and 29,206,058 f32 results matched the original by bits
in a separate comparison covering missing cells, infinities, overflow,
signed zero, tiny inputs, stepped slices and negative strides. The
Rust regression includes a scalar and an empty grid.

The fixture below uses the final implementation. For the base replace
its local `run` function with the following original conversion.

```rust
fn run(values:ArrayViewD<'_,f64>,pressure:bool)->ArrayD<f32>{
    let shape=values.shape().to_vec();
    let values: Vec<f64> = values.iter().copied().collect();
    let output=if pressure {values.into_iter().map(pressure_hpa).collect()}else{values.into_iter().map(|value| {
                let converted = (value * 0.1) as f32;
                if value.is_finite() && converted.is_finite() {
                    converted
                } else {
                    f32::NAN
                }
            }).collect()};
    ArrayD::from_shape_vec(shape,output).unwrap()
}
```

## Reproduction

Run order was base, dense, final, final, dense, base. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_units -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/map_products.rs
#[test]
#[ignore]
fn measure_units() {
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
    use numpy::ndarray::{ArrayViewD,IxDyn};
    fn run(values:ArrayViewD<'_,f64>,pressure:bool)->ArrayD<f32>{
        if pressure {convert_field(values,pressure_hpa)}else{convert_field(values,|value| {
                    let converted = (value * 0.1) as f32;
                    if value.is_finite() && converted.is_finite() {
                        converted
                    } else {
                        f32::NAN
                    }
                })}
    }
    let (w,h)=(2880usize,1441usize);
    let data:Vec<_>=(0..w*h).map(|i|if i%53==0{f64::NAN}else{97000.+(i%6100)as f64}).collect();
    let pressure=ArrayViewD::from_shape(IxDyn(&[h,w]),&data).unwrap();
    let metres:Vec<_>=data.iter().map(|v|v*0.056).collect();
    let height=ArrayViewD::from_shape(IxDyn(&[h,w]),&metres).unwrap();
    time("pressure",||run(black_box(pressure.view()),true));
    time("height",||run(black_box(height.view()),false));
    time("transpose",||run(black_box(pressure.t()),true));
}
```

## Samples in milliseconds

```text
units-base pressure 31.1525 30.9777 29.1420 25.9362 30.2369 27.2892 28.4232
units-base height 23.9699 27.4821 24.1005 24.7243 23.2508 26.5408 39.3592
units-base transpose 107.2978 101.5570 90.6211 92.8201 94.7686 95.1666 94.5666
units-dense pressure 16.8862 15.6914 15.4928 16.0590 15.4588 15.8663 15.7924
units-dense height 13.3007 14.0401 14.2652 15.0664 14.2246 14.0804 14.6571
units-dense transpose 95.0992 96.7826 90.5220 95.9470 93.5120 93.6944 93.1355
units-final pressure 9.0843 8.9716 9.2127 8.6614 9.2972 8.7492 8.9727
units-final height 5.5665 6.5248 5.3635 5.3168 6.1961 5.7109 5.7452
units-final transpose 19.0985 18.5366 17.8445 19.9384 22.7462 19.0280 18.7930
units-final pressure 9.0796 8.5983 9.0798 8.7493 9.9019 9.1215 9.1333
units-final height 6.5727 5.8975 5.4176 5.6362 6.4545 7.4019 7.9569
units-final transpose 18.4204 20.7019 18.4106 17.6860 17.9606 18.4932 17.5014
units-dense pressure 15.7071 15.5875 15.8677 15.6239 15.2710 15.6979 17.7337
units-dense height 13.4007 13.3832 13.3178 12.6676 12.8798 14.0926 13.2417
units-dense transpose 92.1229 91.7928 90.3937 97.6155 91.8080 92.6627 95.6947
units-base pressure 24.2553 26.4839 26.4664 26.5574 28.9226 26.2437 25.6605
units-base height 24.1830 25.2285 24.3502 24.3042 25.4632 24.4134 27.2254
units-base transpose 100.4745 105.6102 111.1253 97.6760 92.6559 90.0161 96.0108
```
