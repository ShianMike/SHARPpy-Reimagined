# Terrain-relative height interpolation

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The binding passes 131,072 cells at a time. High or out-of-range
targets can require a scan of nearly every input level. Each column
is independent, so the indexed target iterator now distributes those
scans across the existing Rayon pool. A minimum split length of 4,096
keeps small batches together. The search and rounding inside each
column are unchanged.

| Case | Base ms | Patch ms | Time change |
| --- | ---: | ---: | ---: |
| height_low | 0.835 | 0.555 | -33.5% |
| height_high | 12.358 | 5.725 | -53.7% |
| height_outside | 12.055 | 5.245 | -56.5% |

These are 25-level synthetic batches with targets near the bottom,
near the top or outside all levels. The timing excludes input preparation,
transport and the NumPy copy. A separate differential run matched
6,502,960 binary f64 results across all eight precision configurations,
including missing candidates and non-monotonic columns. Trials reusing
each upper height as the next lower height or filling explicit blocks
did not produce consistent extra savings.

## Reproduction

Run order was base, patch, patch, base, patch, base, base, patch. Each process used four Rayon workers,
two warmups and 17 timed calls per case. Medians pool four processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_heightfield -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/height_grid.rs
#[test]
#[ignore]
fn measure_heightfield() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..19 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let (n, levels) = (512usize * 256, 25);
    let heights: Vec<_> = (0..n*levels).map(|i| (i/n) as f64*250. + (i%17) as f64).collect();
    let values: Vec<_> = (0..n*levels).map(|i| (i%83) as f64*0.625).collect();
    let precision = Precision { heights_f32:true, values_f32:true, target_f32:true };
    for (label, base) in [("low",120.),("high",5300.),("outside",6400.)] {
        let target:Vec<_>=(0..n).map(|i| base + (i%517) as f64).collect();
        time(&format!("height_{label}"), || {
            interpolate(black_box(&heights), &values, &target, levels, precision, -9999.)
        });
    }
}
```

## Samples in milliseconds

```text
base3 height_low 0.7590 0.8540 1.2866 0.8222 0.6644 0.6537 0.6507 0.6392 0.6408 0.6440 0.6305 0.6980 0.6737 0.6110 0.6116 0.6836 1.2280
base3 height_high 14.6435 21.3073 14.3335 13.3769 11.6572 20.3941 11.0541 13.5378 12.4591 9.9619 12.4182 10.4014 10.5142 12.5458 11.7072 11.6597 15.8905
base3 height_outside 11.3793 13.5616 14.6941 9.5061 16.2643 11.0122 10.8654 11.0922 11.3837 10.9192 11.2547 9.8255 10.8057 13.6879 10.2619 13.6837 16.5192
height-final height_low 0.4973 0.4747 0.3988 0.4926 0.4859 0.4958 0.4435 0.5303 0.6382 0.4716 0.5571 0.4945 0.5151 0.6922 0.5548 0.4525 0.6199
height-final height_high 6.0842 5.1515 6.3561 6.7492 7.0678 5.7796 5.3052 4.1759 4.4780 5.7703 6.7087 5.7872 4.8814 3.5644 3.8533 5.5210 5.7511
height-final height_outside 5.0488 3.4250 3.6216 4.4567 6.2930 3.4104 4.3766 4.1058 5.2446 3.5940 4.4640 4.9739 3.8118 3.4931 5.5281 5.8932 3.8620
height-final height_low 0.6845 0.5565 0.5108 0.5462 0.4517 0.4586 0.4592 0.5674 0.4090 0.7621 0.8111 0.6874 0.6624 0.8780 0.8704 0.8356 0.9787
height-final height_high 4.4347 4.4628 3.4783 7.0876 5.8761 3.7393 4.2388 6.8476 3.7038 5.4387 6.1871 4.1350 4.6439 5.2297 4.1078 3.6773 5.2640
height-final height_outside 4.3260 5.5042 7.3212 4.7998 4.7092 5.0918 3.4923 6.1669 7.0152 3.6135 5.9566 4.3129 3.4643 4.0860 6.4350 4.4994 3.6208
base3 height_low 1.3076 0.9766 1.0750 0.7271 0.5811 0.5469 0.5260 0.5366 0.5247 0.5257 0.5910 0.5277 0.5691 0.5465 1.1012 0.7195 0.9735
base3 height_high 10.0793 9.6407 13.2921 11.6119 10.6019 12.8009 14.1898 10.5818 12.5209 11.0573 13.6453 11.9550 14.2923 11.9633 12.2553 10.6073 12.2982
base3 height_outside 12.0042 10.5275 12.3860 15.7322 9.8292 11.9426 11.5027 13.2223 16.6046 9.3886 14.7550 11.7171 8.8608 12.5226 11.2875 8.8642 13.0898
height-final height_low 0.4929 0.3946 0.3877 0.3544 0.5872 0.7022 0.6482 0.5995 0.9211 0.9539 0.9408 0.8005 0.4856 0.5690 0.6753 0.8109 0.5559
height-final height_high 6.3446 4.0142 4.8601 6.6820 5.4058 6.1687 5.0174 4.9797 6.5029 6.8775 6.5534 8.0333 4.2323 7.6751 8.0102 5.2612 6.7116
height-final height_outside 6.8765 4.5378 6.1737 5.2457 6.1791 7.1992 5.2889 6.2803 6.5611 5.0941 7.9270 6.8660 6.5081 4.3015 3.9708 4.6765 6.7592
base3 height_low 0.9726 0.9810 0.9663 1.1182 1.0780 1.3292 0.9614 1.1020 0.8730 0.8365 1.1074 1.1635 1.1724 2.2354 1.5223 1.2850 0.8419
base3 height_high 13.6674 9.9565 10.7454 13.0317 11.2273 11.9160 12.5439 9.8860 15.3503 11.5885 10.2258 14.0204 12.1559 11.3329 11.4431 12.0046 11.3903
base3 height_outside 12.1133 10.6859 9.8176 13.0745 13.1567 9.6643 12.7379 11.7558 8.7520 12.9754 11.5896 8.7639 12.5122 12.7977 12.1377 11.8524 11.6540
base3 height_low 0.9380 0.8327 0.8021 0.7513 0.8483 0.8674 1.0472 0.8369 0.7929 0.8672 1.0219 2.6099 1.2478 0.8199 0.5498 0.5327 0.5743
base3 height_high 15.0816 18.1673 14.4469 14.9162 11.7886 11.3483 13.8764 12.7560 15.0884 11.6784 10.4484 15.7822 15.9379 15.7838 14.8303 13.5803 13.1955
base3 height_outside 13.8825 12.6729 13.0779 10.5788 16.0227 13.1386 13.7416 12.8824 9.5890 13.6915 12.1905 10.9822 13.2847 12.1061 13.7816 12.3782 10.7877
height-final height_low 0.7003 0.6698 0.7196 0.7548 0.7344 0.5524 0.5914 0.5043 0.5750 0.4702 0.4798 0.4410 0.4105 0.4786 0.4859 0.4477 0.4139
height-final height_high 4.8742 5.9227 5.3581 3.5458 5.5694 8.9567 6.7456 7.8066 5.6100 6.3883 8.6286 7.1677 6.5987 6.3762 6.4120 5.6998 6.7070
height-final height_outside 5.3916 5.8989 9.8552 4.8762 7.8785 6.7019 5.2386 7.8267 6.3611 7.1660 6.1990 6.5349 7.4959 5.1060 5.3192 5.2460 3.7018
```
