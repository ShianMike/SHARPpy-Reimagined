# Vector contour level searches

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Initial extraction took 20–33 ms for a 2048 × 1024 field. Equal uses
parallel finite extrema and skips cells with four identical level ranks.
Reuse also tests the exact bracket from the row above before searching.
Final also checks for an all-finite field once when the strict extractor
exceeds its budget. Only in that case can adaptive attempts skip repeated
checks for interior gaps. The strict path still visits cells in order.

| Case | Base ms | Equal ms | Reuse ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| vector_smooth | 28.526 | 14.439 | 10.218 | 10.590 | -62.9% |
| vector_gaps | 22.985 | 15.223 | 12.596 | 13.890 | -39.6% |
| vector_dense | 22.028 | 16.733 | 19.084 | 16.411 | -25.5% |

The gapped fixture omits every 83rd value. Dense forces adaptive tracing.
Timings varied across processes. A separate nine-sample comparison found
55%, 50% and 23% reductions respectively. The adaptive shortcut helps
dense finite inputs. The strict cases use the same logic in Reuse and
Final. Across 720 reference outcomes the results matched, including errors
and 941,644 ordered segments. Five additional dense cases checked both
finite fields and gaps near the final corner.

## Reproduction

Run order was base, equal, reuse, final, final, reuse, equal, base. Each process used four Rayon workers,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_tracing -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/contours.rs
#[test]
#[ignore]
fn measure_tracing() {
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
    let (width, height) = (2048usize, 1024usize);
    let field: Vec<_> = (0..width*height).map(|i| {
        let (x,y) = ((i%width) as f64, (i/width) as f64);
        1000. + 12.*(0.004*x).sin() + 9.*(0.006*y).cos()
    }).collect();
    let gaps: Vec<_> = field.iter().enumerate()
        .map(|(i,&v)| if i%83==0 {f64::NAN} else {v}).collect();
    let rough: Vec<_> = (0..width*height).map(|i| (i%87) as f64).collect();
    for (label, values) in [("smooth", &field), ("gaps",&gaps), ("dense",&rough)] {
        time(&format!("vector_{label}"), || {
            extract_display_levels(black_box(values),height,width,4.,100_000).unwrap()
        });
    }
}
```

## Samples in milliseconds

```text
base3 vector_smooth 38.7839 28.6956 30.5504 19.9402 19.2805 30.9348 30.6590 25.0316 29.1396
base3 vector_gaps 20.0374 20.5208 21.3354 20.6858 20.0120 20.8197 18.4878 23.7920 26.9430
base3 vector_dense 19.7352 17.7873 22.2559 24.6839 18.7061 22.2858 25.2342 21.2035 21.7995
vec-equal vector_smooth 17.5472 19.7827 14.3772 15.0521 18.0731 15.7749 17.4182 16.0388 20.0812
vec-equal vector_gaps 14.7925 15.2185 12.8995 11.8317 16.7006 13.2471 21.6558 15.3654 18.1132
vec-equal vector_dense 14.2801 21.9467 15.9047 16.7623 18.1063 17.7351 19.0548 17.1390 17.4940
vec-final vector_smooth 10.3115 9.6472 9.7388 11.3512 10.7600 10.1241 10.9561 10.1232 9.6293
vec-final vector_gaps 13.7285 12.7444 12.7036 14.2262 12.6334 12.2480 12.7098 11.9634 12.5592
vec-final vector_dense 17.9948 21.9712 21.7914 18.6954 21.1750 16.6454 17.6790 24.5452 18.3814
vec-output vector_smooth 14.1104 12.0073 9.6645 10.7743 12.3631 13.2402 14.0363 10.2765 15.1812
vec-output vector_gaps 14.6648 16.1058 11.6343 18.5704 14.2744 15.6895 14.5311 15.3534 13.3293
vec-output vector_dense 19.7426 16.3911 16.5494 15.9925 19.4910 18.8524 20.3624 16.4308 18.1367
vec-output vector_smooth 13.2382 11.7867 10.4047 9.3617 10.0601 10.4061 10.1973 9.2264 10.0800
vec-output vector_gaps 13.5499 13.6842 11.1673 9.9935 14.9053 14.0957 12.6057 12.6942 11.2588
vec-output vector_dense 15.6080 16.2420 15.6482 16.0031 16.3553 16.0251 13.5638 19.7395 18.6341
vec-final vector_smooth 8.8450 11.3471 12.1860 13.4098 10.0149 9.5605 9.0894 11.8048 12.0965
vec-final vector_gaps 11.6417 13.6220 15.2062 14.0269 9.5733 10.2607 10.8040 11.1624 11.6889
vec-final vector_dense 19.1235 15.2072 21.1562 16.5080 19.0448 22.6778 17.9203 22.1772 24.7319
vec-equal vector_smooth 11.6904 12.9373 12.6087 13.6336 14.5000 12.0558 13.2219 11.3095 14.3030
vec-equal vector_gaps 15.2270 14.0170 14.5278 12.8811 16.1219 13.6762 18.8525 18.3632 20.2892
vec-equal vector_dense 14.5029 16.2124 16.0035 16.7035 16.4353 18.7478 15.2768 17.8263 15.7951
base3 vector_smooth 19.8329 19.5816 31.3064 28.3554 27.7535 25.9472 27.3419 32.7035 29.9153
base3 vector_gaps 21.2259 22.1789 27.8192 27.7096 24.6136 29.5784 31.1135 36.1784 32.5285
base3 vector_dense 28.0089 26.4929 25.7851 20.3529 17.0544 18.8770 19.8336 26.9661 27.5601
```
