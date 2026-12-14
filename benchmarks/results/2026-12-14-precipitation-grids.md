# Native precipitation type grids

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Each product starts with the same synthetic 721 × 1440 fields in a
NumPy dictionary. Timing includes field extraction, shape checks, all
native computations and construction of the result array. It excludes
network, decoding and rendering. GFS spent 29.41 ms reading five inputs
out of 38.00 ms for the product in an initial five-call profile.

The middle version copies standard fields from a contiguous slice
and walks strided fields by logical row. The final version also uses
independent cells to fill the output in parallel. It keeps the same
f64 operations and converts once per cell, eliminating the intermediate
f64 grid (7.92 MiB for this fixture). The output remains an owned
f32 array in the original shape.

| Case | Base ms | Slice ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| gfs | 34.186 | 19.191 | 8.979 | -73.7% |
| ifs | 21.142 | 15.329 | 6.051 | -71.4% |
| refs | 34.020 | 18.108 | 9.422 | -72.3% |
| hrrr | 30.338 | 12.768 | 8.577 | -71.7% |
| gdps | 44.596 | 32.505 | 12.911 | -71.0% |

All 11 module tests passed. The new test mixes standard and transposed
inputs, checks the exact result and rejects a mismatched shape.
The original and updated functions returned identical shapes and bits
for 14,018,445 values at each of 1, 4 and 8 Rayon workers. That check
covers all five products on standard, transposed and reversed stepped
inputs, empty axes, missing values, infinities and extreme values.

The two endpoint revisions reproduce the first and last timing columns.
For the middle column apply only the change to `grid` on the base.

## Reproduction

Run order was base, slice, final, final, slice, base. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. A local NumPy installation is required.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_ptype5 -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/map_products/ptype.rs
#[test]
#[ignore]
fn measure_ptype5() {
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
    use numpy::ndarray::Array2;
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let fields = PyDict::new(py);
        let (h, w) = (721, 1440);
        for (j, name) in [
            "prate", "crain", "csnow", "cfrzr", "cicep", "ptype", "apcp", "refd1km", "rain6h",
            "snow6h", "frzr6h", "sleet6h",
        ]
        .into_iter()
        .enumerate()
        {
            let a = Array2::from_shape_fn((h, w), |(y, x)| {
                let i = y * w + x;
                if (i + 11 * j) % 61 == 0 {
                    return f32::NAN;
                }
                let s = ((i * 31 + j * 71) % 137) as f32;
                match j {
                    0 => s / 60000.,
                    1..=4 => {
                        if (i / 97) % 5 == j {
                            1.
                        } else {
                            0.
                        }
                    }
                    5 => s % 13.,
                    6 => s / 10.,
                    7 => s - 15.,
                    _ => {
                        if i % 7 == 0 {
                            0.
                        } else {
                            s / 2.
                        }
                    }
                }
            });
            fields.set_item(name, a.into_pyarray(py))?;
        }
        macro_rules! check {
            ($key:literal,$derive:ident) => {
                time($key, || $derive(py, black_box(&fields)).unwrap());
            };
        }
        check!("gfs", derive_gfs_prate_ptype);
        check!("ifs", derive_ecmwf_prate_ptype);
        check!("refs", derive_refs_member_qpf_ptype);
        check!("hrrr", derive_hrrr_refd_ptype);
        check!("gdps", derive_gdps_prate_ptype);

        Ok(())
    })
    .unwrap();
}
```

## Samples in milliseconds

```text
ptype-base gfs 35.9851 33.5626 34.1000 34.2720 33.0967 33.5349 33.9001
ptype-base ifs 20.9043 20.5557 20.1702 22.1871 20.5298 22.1167 22.4084
ptype-base refs 32.8586 32.4739 34.0851 32.8308 32.5353 36.8616 33.9550
ptype-base hrrr 30.3771 30.2991 29.1104 29.4141 30.4771 29.5986 36.5950
ptype-base gdps 42.3835 42.8053 46.8079 44.5958 44.9732 45.3858 43.2578
ptype-slice gfs 21.6811 20.3569 17.9737 18.5628 21.0359 18.1717 18.7298
ptype-slice ifs 14.2718 14.6875 14.7046 13.3179 14.5012 14.2966 14.6102
ptype-slice refs 18.2126 17.4430 17.3673 18.5938 17.9118 18.4124 18.2502
ptype-slice hrrr 13.1115 13.1382 12.2994 13.9447 13.1717 12.4089 12.2927
ptype-slice gdps 31.1624 31.9773 30.6638 32.4072 32.7093 30.9485 29.9899
ptype-direct gfs 9.2583 8.4699 8.4664 8.8257 8.8894 9.0333 8.8781
ptype-direct ifs 5.9118 7.6243 4.9900 5.7518 6.0850 5.5336 5.6309
ptype-direct refs 8.5025 8.9100 8.8666 9.7699 8.5674 8.3556 8.6444
ptype-direct hrrr 8.3853 7.8212 7.5532 7.9180 7.5465 7.7317 7.8161
ptype-direct gdps 12.0300 11.5854 10.1123 12.3570 10.6025 11.9674 11.9880
ptype-direct gfs 8.9881 8.9769 10.0843 8.8184 9.6367 9.3693 8.9814
ptype-direct ifs 6.8862 6.8463 6.0161 6.6091 6.1110 5.7730 6.6176
ptype-direct refs 9.6213 10.9265 11.1379 9.9310 9.2221 11.4144 15.6182
ptype-direct hrrr 9.0140 10.6547 8.7686 9.7257 10.3971 9.6823 11.0787
ptype-direct gdps 15.7416 18.4420 17.5370 17.2523 13.4646 15.2974 16.3132
ptype-slice gfs 17.1470 19.1312 26.9827 19.7246 19.2507 17.5477 19.5878
ptype-slice ifs 18.7205 21.8677 17.3555 22.1730 18.3492 17.6067 15.9539
ptype-slice refs 18.0572 17.2176 18.1593 17.3881 19.4430 18.2280 17.6693
ptype-slice hrrr 13.1132 12.3285 12.2716 12.3958 12.6374 12.8984 13.3582
ptype-slice gdps 32.6032 34.8676 33.8808 33.6290 33.7365 32.9020 31.8769
ptype-base gfs 35.0631 34.8511 35.3625 33.6774 35.1253 33.7151 35.0731
ptype-base ifs 20.8422 21.0267 22.1090 21.2582 21.6419 21.5083 20.3846
ptype-base refs 31.7172 34.1969 35.3912 34.7230 34.8049 34.2188 32.2553
ptype-base hrrr 30.7498 31.2473 30.5843 30.6149 29.7162 29.9430 28.9212
ptype-base gdps 42.1635 45.2692 44.9106 44.5957 44.4105 45.5563 44.1122
```
