# RDPS and HRDPS wind rotation

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Profiling full native grids found repeated angle calculations per cell.
Axis evaluates each column and row angle once. Final also rotates disjoint
rows in parallel. Each call uses the same component buffers in place.
Column storage costs one pair of f64 values per column, about 40 KiB on
HRDPS. The projection equations and order of operations are unchanged.

| Case | Base ms | Axis ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| rdps | 22.746 | 11.553 | 4.060 | -82.2% |
| hrdps | 50.419 | 31.569 | 10.428 | -79.3% |

RDPS has 1140 × 1045 cells and HRDPS has 2540 × 1290. A separate
comparison matched all 8,935,800 component bit patterns with non-finite
samples, signed zero and arbitrary f32 values. A single-worker comparison
with five samples per process in base, final, final, base order reduced
RDPS from 19.707 to 12.807 ms and HRDPS from 54.653 to 32.833 ms.
The fixture times rotation alone and excludes file decoding.

## Reproduction

Run order was base, axis, final, final, axis, base. Each process used four Rayon workers,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_rotation -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/regional_grids.rs
#[test]
#[ignore]
fn measure_rotation() {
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
    for (label, width, height, rotate) in [
        ("rdps", RDPS_WIDTH, RDPS_HEIGHT, rotate_rdps as fn(&mut [f32], &mut [f32])),
        ("hrdps", HRDPS_WIDTH, HRDPS_HEIGHT, rotate_hrdps),
    ] {
        let mut u: Vec<_> = (0..width*height).map(|i| (i%67) as f32-28.).collect();
        let mut v: Vec<_> = (0..width*height).map(|i| (i%47) as f32-26.).collect();
        time(label, || rotate(black_box(&mut u), black_box(&mut v)));
    }
}
```

## Samples in milliseconds

```text
base3 rdps 28.4493 21.0756 26.8648 21.3079 19.6927 21.7219 25.6952
base3 hrdps 89.6352 81.3396 68.1814 56.8935 52.6781 47.5565 47.4111
rot-axis rdps 10.5978 10.2906 10.7509 11.1877 10.1892 14.9112 13.3414
rot-axis hrdps 31.1994 31.7936 29.9042 29.2778 30.0382 32.4737 28.8604
rot-par rdps 4.9381 4.2541 4.1296 4.4403 3.9525 4.2695 4.8065
rot-par hrdps 12.5841 9.7430 12.1311 10.4512 10.3122 10.4043 12.1205
rot-par rdps 4.2874 3.7364 3.7250 3.9903 3.7382 3.6982 3.8975
rot-par hrdps 10.7497 10.4740 9.8590 10.4793 10.0538 10.3542 9.5199
rot-axis rdps 16.8060 12.9890 11.9191 10.7294 10.9233 12.1110 16.4608
rot-axis hrdps 31.5812 36.3084 32.9278 30.8888 36.6007 31.5569 32.3092
base3 rdps 33.8636 21.7732 28.4995 21.9308 23.2836 22.2089 25.0740
base3 hrdps 50.4444 48.8193 45.2701 48.9679 50.3938 45.7691 54.6760
```
