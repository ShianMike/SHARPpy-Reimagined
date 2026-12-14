# Numeric map field encoding

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

For 2,097,152 cells, profiling the original finite-range scan in isolation
took about 5 ms of the roughly 8 ms needed for encoding. Parallel reduces
finite minima and maxima with Rayon. Empty also returns the sentinel array
directly for fields with no finite samples. Final also writes through fixed
two-byte cells. The division, ties-to-even rounding and byte order are unchanged.

| Case | Base ms | Parallel ms | Empty ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| quant_f32 | 8.992 | 4.617 | 4.941 | 3.864 | -57.0% |
| quant_f64 | 9.392 | 5.978 | 5.121 | 3.933 | -58.1% |
| quant_constant | 9.353 | 5.744 | 4.323 | 3.906 | -58.2% |
| quant_missing | 3.772 | 2.545 | 1.825 | 1.618 | -57.1% |

The f64 case has one missing sample in thirteen. A differential run matched
all bytes, scale and bounds by bits across 37,290,736 cells, including zeros
of both signs, broadcast buffers, extreme ranges and non-finite values.

An initial short single-worker run varied from 3% to 13% slower. A longer
repeat with one worker, ten calls per process and order ABBA BAAB, produced
the following medians (A is base, B is final). Small differences were noisy.
The four-worker improvement depends on available CPU capacity.

| One worker | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| quant_f32 | 13.136 | 12.626 | -3.9% |
| quant_f64 | 14.701 | 12.861 | -12.5% |
| quant_constant | 15.117 | 12.890 | -14.7% |
| quant_missing | 5.909 | 3.067 | -48.1% |

The profiling harness also timed an independent serial limits scan after
each case on both revisions. The snippet below isolates the encoder.

## Reproduction

Run order was base, parallel, empty, final, final, empty, parallel, base. Each process used four Rayon workers,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_quant -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/map_quantization.rs
#[test]
#[ignore]
fn measure_quant() {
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
    let n = 2048 * 1024;
    let values: Vec<_> = (0..n).map(|i| ((i*7%1234) as f32-400.)*0.13).collect();
    let gaps = Buffer::Double(values.iter().enumerate().map(|(i,&v)| {
        if i%13==0 { f64::NAN } else { f64::from(v) }
    }).collect());
    let single = Buffer::Single(values);
    let constant = Buffer::Single(vec![28.;n]);
    let missing = Buffer::Double(vec![f64::NAN;n]);
    for (label,input) in [("f32",&single),("f64",&gaps),("constant",&constant),("missing",&missing)] {
        time(&format!("quant_{label}"), || quantize(black_box(input), n));
    }
}
```

## Samples in milliseconds

```text
quant-base quant_f32 11.7598 9.9481 10.0455 9.5583 9.8741 9.1249 9.8658 17.6320 16.6821
quant-base quant_f64 14.0044 12.7663 12.3121 10.6500 10.2135 9.6703 8.9001 9.6307 8.4487
quant-base quant_constant 9.5906 7.9970 9.7551 10.2258 9.3697 9.4199 8.2740 9.7737 7.7727
quant-base quant_missing 3.5463 5.8846 5.3644 4.7147 4.8888 3.1979 3.6576 4.0553 3.4426
quant-par quant_f32 4.2427 4.1784 4.6439 4.8704 4.6870 4.8629 5.8202 4.3322 4.2576
quant-par quant_f64 8.9560 7.2162 7.7557 6.5275 7.5546 7.1202 7.3960 6.5070 6.6341
quant-par quant_constant 6.0163 6.8151 6.8843 6.8528 6.5293 6.1404 6.2160 5.0359 6.8168
quant-par quant_missing 4.7176 1.9481 2.6544 2.8162 3.3487 1.8963 1.8496 3.2455 6.7489
quant-empty quant_f32 5.1812 5.7270 5.6535 6.7580 6.7795 5.7724 5.0920 5.4341 4.9644
quant-empty quant_f64 6.2125 6.1114 5.2222 6.0067 5.3561 5.1331 5.8384 5.2354 5.2401
quant-empty quant_constant 5.1065 5.6613 4.3278 4.2912 4.8047 4.2587 4.6696 5.2478 4.8026
quant-empty quant_missing 2.5986 2.1890 2.5672 2.1456 1.9520 1.5022 1.8934 1.7782 2.1021
quant-cells quant_f32 4.9180 3.8185 3.6163 4.7240 4.1249 3.6405 3.6860 5.1567 3.6802
quant-cells quant_f64 3.6569 3.7205 4.8866 3.6990 3.8026 3.8900 4.4420 3.8320 3.7424
quant-cells quant_constant 3.9100 4.1737 5.4716 3.9031 3.9093 3.7568 4.9564 3.8341 3.6559
quant-cells quant_missing 1.5785 1.9535 1.8672 1.8910 1.6571 1.4851 1.7620 1.7548 1.5463
quant-cells quant_f32 4.3653 3.9094 3.7004 3.6710 4.3104 4.1715 3.6788 3.6680 4.4820
quant-cells quant_f64 3.7873 3.9978 4.1528 5.6616 4.1854 4.1337 4.1943 3.9755 3.7327
quant-cells quant_constant 4.7370 3.8361 3.8710 4.0448 3.6125 3.7889 3.6937 4.1235 4.0330
quant-cells quant_missing 1.5632 1.5346 1.4406 1.9871 1.7751 1.6811 1.5121 1.5537 1.4401
quant-empty quant_f32 4.6061 4.4974 4.3144 4.7715 4.6782 3.9567 4.3123 4.9181 4.7330
quant-empty quant_f64 4.4041 4.4291 5.1093 4.6382 4.3205 4.6868 5.0000 4.3207 4.3983
quant-empty quant_constant 4.1343 4.0325 4.4509 4.1381 4.3175 4.0483 4.8601 4.1914 4.0063
quant-empty quant_missing 2.3495 1.6484 1.4513 1.5596 1.4854 1.5888 1.6168 1.6545 1.8713
quant-par quant_f32 4.2883 4.8168 4.5907 4.2084 5.0324 4.0142 4.2758 4.8699 5.1208
quant-par quant_f64 5.4499 4.2695 4.2710 5.0130 4.5520 4.2257 5.1976 4.3253 4.4609
quant-par quant_constant 5.7037 5.1390 5.0466 4.7243 5.0287 5.6512 4.6568 4.6935 5.7846
quant-par quant_missing 2.1813 2.4361 2.9348 2.9696 1.9610 2.1452 2.2436 2.3286 2.9854
quant-base quant_f32 7.2183 8.1740 7.2229 8.6623 7.2640 8.4665 7.3773 8.8588 7.3923
quant-base quant_f64 7.2896 7.9417 8.7866 9.1528 11.6607 11.5283 9.0789 8.6523 9.1140
quant-base quant_constant 11.4812 9.2340 7.8838 8.7497 8.9778 9.3562 8.3541 11.2369 9.3507
quant-base quant_missing 3.7767 4.0351 5.0781 3.7666 3.2423 5.0967 3.4563 3.2269 3.2771
```
