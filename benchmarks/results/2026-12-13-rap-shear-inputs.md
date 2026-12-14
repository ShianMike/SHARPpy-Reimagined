# Preparing RAP shallow wind shear fields

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

A profile of the 337 × 451 RAP grid spent 10.47 ms copying the 21
input fields and 1.64 ms on the wind calculation (medians of seven
calls after two warmups). The binding now copies standard row-major
views in bulk. Other views are copied in logical rows. The arrays
remain owned while the interpreter lock is released.

The last three rows time the copies and the wind calculation together.
The first two measure the stages separately. The control uses the
unchanged wind calculation on existing vectors. Its fluctuations
illustrate run-to-run variation. The standard case saved 55.1% in the
first four processes and 53.2% in the reverse order.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| copy | 10.564 | 3.386 | -67.9% |
| shear | 1.787 | 1.626 | control |
| standard | 13.665 | 6.256 | -54.2% |
| flipped | 55.328 | 7.783 | -85.9% |
| transposed | 57.327 | 11.383 | -80.1% |

Both Rust tests passed. The new regression covers signed zero, a NaN
payload, reversed axes, transposition, steps, empty inputs and a scalar.
In an additional full-grid comparison, all 9,575,181 copied f32 values
and all 455,961 shear results across three layouts matched bit for bit.
This measures native work with synthetic fields and excludes Python
calls, field downloads, decoding and map rendering.

On the base revision, insert this local function inside the test to
reproduce the binding's original copy operation.

```rust
fn copy_shear_grid(view: ArrayViewD<'_, f32>) -> Vec<f32> {
    view.iter().copied().collect()
}
```

## Reproduction

Run order was base, final, final, base, final, base, base, final. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 11 timed calls per case. Medians pool four processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_rapall -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/map_products/regional.rs
#[test]
#[ignore]
fn measure_rapall() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..13 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    use numpy::ndarray::{s, ArrayViewD, IxDyn};
    let n = 337 * 451;
    let data: Vec<Vec<f32>> = (0..21usize)
        .map(|k| {
            (0..n)
                .map(|i| {
                    if (i + 11 * k) % 997 == 0 {
                        return f32::NAN;
                    }
                    match k {
                        0 => (i % 3400) as f32,
                        j if j % 3 == 0 => {
                            [720., 1510., 2960., 4170., 5550., 6350.][j / 3 - 1] + (i % 181) as f32
                        }
                        _ => ((i + 17 * k) % 600) as f32 * 0.1 - 30.,
                    }
                })
                .collect()
        })
        .collect();
    let views: Vec<_> = data
        .iter()
        .map(|a| ArrayViewD::from_shape(IxDyn(&[337, 451]), a).unwrap())
        .collect();
    let flipped: Vec<_> = views
        .iter()
        .map(|v| v.slice(s![..;-1,..]).into_dyn())
        .collect();
    let transposed: Vec<_> = views.iter().map(|v| v.t()).collect();
    let copy = |src: &[ArrayViewD<'_, f32>]| {
        let mut out = Vec::new();
        for view in src {
            out.push(copy_shear_grid(view.view()))
        }
        out
    };
    time("copy", || copy(black_box(&views)));
    time("shear", || shallow_shear(black_box(&data)));
    for (name, src) in [
        ("standard", &views),
        ("flipped", &flipped),
        ("transposed", &transposed),
    ] {
        time(name, || shallow_shear(&copy(black_box(src))));
    }
}
```

## Samples in milliseconds

```text
rap-before copy 11.3193 10.1350 10.6637 11.4968 10.3420 10.0886 12.1549 10.6061 10.0568 10.8715 9.9555
rap-before shear 1.5579 1.5864 1.6030 3.4494 2.0648 2.0925 1.4741 1.6875 1.5424 1.5248 1.5190
rap-before standard 15.3451 13.3108 12.6410 12.0447 12.4202 13.3580 13.6209 13.0838 13.6586 12.5873 13.0048
rap-before flipped 53.2715 54.5246 52.3385 54.5266 52.0091 54.3377 55.9563 56.5996 58.2693 52.0734 56.3249
rap-before transposed 60.8155 59.0660 56.7713 58.9752 57.1904 62.2577 56.7197 56.2821 57.5547 56.4736 58.9890
rap-final copy 3.1678 3.5384 3.9039 3.1367 3.3533 3.1889 3.7210 3.1081 3.1557 3.5440 3.7206
rap-final shear 1.5907 1.6111 1.5652 1.7418 2.2337 1.4953 1.4274 1.4784 1.3624 1.4619 1.4713
rap-final standard 6.2031 6.4780 5.9288 5.7547 7.7456 5.9086 6.9722 6.6189 6.1370 7.5608 5.9147
rap-final flipped 7.4881 6.7482 7.1034 8.0268 6.9824 8.3803 7.2162 8.1566 7.0362 7.8395 7.7231
rap-final transposed 11.5055 11.5123 12.6943 10.6900 11.1334 10.9920 10.9855 11.2794 11.6071 10.9329 11.5345
rap-final copy 3.4660 3.2135 3.4400 4.0179 3.0260 3.0751 3.0267 3.9760 3.1630 3.8265 2.9746
rap-final shear 1.7365 1.7319 1.5249 1.7093 1.5100 1.3074 1.4045 2.2773 2.3614 1.7669 1.5941
rap-final standard 6.5854 6.0194 6.2330 5.9837 6.4146 6.1284 5.8454 6.7507 5.7183 5.8390 6.2789
rap-final flipped 6.3152 8.3202 6.9961 6.8965 8.2897 7.1706 9.6701 6.8884 9.2536 7.1747 7.7010
rap-final transposed 10.9121 10.6701 10.9232 12.2773 13.4448 10.1856 10.3951 10.0911 10.8494 10.7752 10.8320
rap-before copy 11.2962 10.5520 9.9548 9.9548 10.6750 9.9171 10.5177 10.6519 15.6377 14.8854 11.9362
rap-before shear 3.4887 3.3357 3.3013 3.1128 3.0570 3.1848 3.4858 3.5042 2.3519 1.7508 1.8815
rap-before standard 13.8462 15.4648 13.8353 12.9837 14.1844 22.2790 18.4225 15.6339 24.2658 15.7547 15.4095
rap-before flipped 60.1557 58.8086 56.0407 60.6843 69.2196 67.1225 60.6205 58.8187 55.0958 51.0609 52.6958
rap-before transposed 56.7123 52.6035 52.0787 57.4629 53.8387 51.5277 53.7665 54.5954 54.0653 54.0521 52.7410
rap-final copy 3.7360 3.2970 3.5789 3.0028 2.9179 3.3892 4.3412 3.6661 3.2856 4.9839 3.3822
rap-final shear 1.5380 1.5903 3.1891 2.3662 2.3384 1.9556 1.6908 1.6998 1.5380 1.5651 2.3833
rap-final standard 6.1973 5.8379 7.2709 6.3320 5.9952 7.2664 5.3427 5.8662 6.7495 7.9695 7.7406
rap-final flipped 7.2549 8.9188 6.5847 6.9429 7.1790 8.7352 10.2144 9.4425 7.3286 8.2003 7.3919
rap-final transposed 12.2109 11.8805 10.3827 11.4862 12.0822 10.2562 10.9052 10.7165 9.8236 10.7666 11.0016
rap-before copy 11.7959 10.3123 10.0613 10.7280 11.3543 10.5754 11.8099 10.2439 11.5781 10.4348 15.4194
rap-before shear 3.4378 2.3175 1.5907 2.2343 1.8600 2.0226 1.5394 1.5190 1.9906 1.6127 1.5885
rap-before standard 14.3066 16.8882 14.1893 18.5290 16.1950 13.3099 13.7262 13.4759 13.2460 14.3953 14.2552
rap-before flipped 56.5512 57.6965 58.5840 57.0947 55.5363 53.6876 55.8064 53.8512 54.4668 64.3639 57.1659
rap-before transposed 66.1450 62.0239 61.3836 60.6281 58.7807 58.9601 57.0081 60.6607 57.1713 54.5301 53.8921
rap-before copy 10.4920 10.1855 10.0404 10.1544 11.2757 9.8573 9.9182 11.2448 11.1448 10.5101 9.9700
rap-before shear 1.7909 1.9097 1.7822 1.8390 1.4721 1.3258 1.3057 1.2998 1.3415 1.3354 1.3196
rap-before standard 13.7997 13.6719 12.8869 14.9843 12.8691 13.0197 12.6823 11.9641 12.2161 12.2423 11.8993
rap-before flipped 51.6058 52.8996 52.5918 55.1190 55.0342 52.8079 58.2455 54.7153 57.0063 53.8963 53.5637
rap-before transposed 61.3899 65.6861 60.3309 56.4325 55.3885 54.5335 58.1995 66.7649 78.5502 64.5445 59.4512
rap-final copy 4.1591 4.0463 3.3123 3.2402 4.7004 3.6237 3.3190 3.5825 4.1446 3.1089 2.9862
rap-final shear 1.9530 1.6962 1.5992 1.8523 1.6412 1.5944 1.6765 3.0453 2.5455 1.5802 1.5034
rap-final standard 6.2888 7.0579 5.9613 6.3762 6.8999 6.0698 6.1947 6.6999 6.2331 9.2895 6.6148
rap-final flipped 7.7270 7.6409 10.4234 9.6267 9.9683 7.9606 8.8370 9.4013 12.9639 13.3663 15.3250
rap-final transposed 14.7511 14.9291 14.7375 16.2456 13.7170 12.6694 14.0122 16.3341 12.1004 17.0694 14.3508
```
