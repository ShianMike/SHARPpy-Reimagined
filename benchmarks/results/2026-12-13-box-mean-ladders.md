# Interpolation in area-averaged soundings

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

On the deep fixture, a separate profile measured 12.6–14.6 ms for
1,350 interpolations, around 1 ms for mixing ratios and about 1 ms
for the six column means. For complete descending columns the middle
version advances a single bracket through the targets. The last version
also computes members in parallel, borrows wind components and collects
in input order before averaging. The irregular and missing-value cases
still use the original sort and finite-pair logic.

| Case | Base ms | Bracket scan ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| small | 0.089 | 0.052 | 0.051 | -42.9% |
| aligned | 1.616 | 1.013 | 0.993 | -38.6% |
| offset | 1.630 | 0.810 | 0.682 | -58.1% |
| deep | 16.514 | 9.577 | 6.715 | -59.3% |

The fixtures use 9 × 60, 100 × 128, 100 × 128 and 225 × 512
members × pressure levels. The last two vary surface pressure by
member. Timing includes the native mean and disposal of its owned
members. It excludes file reads and boundary conversion.

A separate comparison matched 424,327 samples on 5,000 interpolation
cases and 124,106 floating-point outputs plus member counts and metadata
on 160 averaged profiles. Inputs included staggered pressures, reversed
order, duplicate pressures, missing columns, independent wind component
and speed/direction inputs, signed zero and extreme values.

## Reproduction

Run order was orig, cursor, result, result, cursor, orig. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_boxes -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/box_mean.rs
#[test]
#[ignore]
fn measure_boxes() {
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
    let reps=7usize;
    let ladder = |offset:f64,n:usize| (0..n).map(|i|1000.-offset-i as f64*900./n as f64).collect::<Vec<_>>();
    for (name,n,count,step) in [("small",60,9,0.),("aligned",128,100,0.),("offset",128,100,0.3),("deep",512,225,0.1)] {
        let make=|member:usize| {
            let p=ladder((member%7)as f64*step,n);
            let column=|a:f64,b:f64|Some((0..n).map(|i|a+b*i as f64/n as f64).collect::<Vec<_>>());
            MemberInput{pres:p,hght:column(20.,14000.),tmpc:column(25.,-92.),dwpc:column(21.,-92.),
                uwnd:column(3.,40.),vwnd:column(-5.,12.),wspd:None,wdir:None,omeg:column(0.1,-0.2),lat:None,lon:None}
        };
        let mut groups:Vec<_>=(0..reps+2).map(|_|(0..count).map(make).collect::<Vec<_>>()).collect();
        time(name,||run_box_mean(black_box(groups.pop().unwrap()),Some(35.),Some(-95.)).unwrap());
    }
}
```

## Samples in milliseconds

```text
box-orig small 0.0803 0.0768 0.0778 0.1002 0.0903 0.1040 0.1068
box-orig aligned 2.9718 2.0809 1.7123 1.5719 1.4897 1.4735 1.9513
box-orig offset 1.6083 1.9756 1.6393 1.6030 2.0467 2.7158 2.0339
box-orig deep 17.1079 16.7584 16.3927 21.2085 16.1000 16.6347 16.0174
box-cursor small 0.0527 0.0548 0.0459 0.0471 0.0616 0.0569 0.0546
box-cursor aligned 0.7412 0.7663 1.4564 1.8856 0.9654 1.0612 1.0827
box-cursor offset 0.7475 0.7563 0.7727 0.7212 0.7723 1.2044 1.6879
box-cursor deep 9.3221 13.1384 13.3564 13.1237 13.9502 10.1869 11.8583
box-result small 0.0713 0.0578 0.0527 0.0494 0.0427 0.0447 0.0550
box-result aligned 0.9593 1.0310 0.9759 1.4503 1.0149 1.0851 1.0091
box-result offset 0.7378 0.7158 0.9446 0.6674 0.7453 0.7825 0.6970
box-result deep 6.6371 7.9361 8.2374 8.4667 7.8599 6.8939 6.7930
box-result small 0.0549 0.0472 0.0510 0.0575 0.0467 0.0487 0.0512
box-result aligned 0.9156 0.9565 1.1592 1.0446 0.8464 0.8922 0.9219
box-result offset 0.6607 0.5325 0.6253 0.5084 0.7270 0.5716 0.6188
box-result deep 5.2606 6.8623 5.5475 5.2355 5.9318 5.6080 4.9565
box-cursor small 0.0514 0.0497 0.0460 0.0517 0.0514 0.0548 0.0597
box-cursor aligned 0.7523 0.7650 0.8021 1.2067 0.9294 1.1450 1.0827
box-cursor offset 0.7960 0.8242 0.8687 0.7126 1.2146 1.0387 0.8718
box-cursor deep 8.6668 9.8318 8.5914 8.5733 9.2489 8.2200 8.9796
box-orig small 0.0887 0.0852 0.0832 0.0908 0.0885 0.1087 0.0952
box-orig aligned 2.0904 1.6190 1.6975 1.5043 1.5115 1.5327 1.6130
box-orig offset 1.7417 1.4784 1.4390 1.4083 1.3900 1.7838 1.6204
box-orig deep 16.1215 15.8125 16.2978 16.1959 16.8823 17.7657 16.8652
```
