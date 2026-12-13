# Native radar sector sampling

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The initial 2048 × 1024 frame profile spent about 17 ms sampling radial
codes. Every pixel searched all 720 sorted starts and normalized three
angles, even beyond the last gate. Gate rejects out-of-range distances
first. Wrap also skips remainders for angles already in range. Final bounds
the same inclusive search by whole degrees for large frames. The table
contains start offsets, so gaps and fractional angles still use the exact
comparisons. Timings include construction of the index.

| Case | Base ms | Gate ms | Wrap ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| radar | 18.113 | 11.944 | 9.812 | 4.769 | -73.7% |
| radar_near | 18.744 | 19.763 | 13.730 | 7.406 | -60.5% |
| radar_far | 19.366 | 3.689 | 3.336 | 2.719 | -86.0% |

The three synthetic frames use 670, 335 and 1,675 metres per pixel.
Early rejection alone cost time at close range. The complete change
improved all three distances. A separate differential check matched
1,510,126 output bytes across 96 cases including duplicated or unnormalized
starts, missing values, negative bearings and frame sizes around 4,096.

## Reproduction

Run order was base, gate, wrap, final, final, wrap, gate, base. Each process used four Rayon workers,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_radar -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/radar_sampling.rs
#[test]
#[ignore]
fn measure_radar() {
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
    let (w,h) = (2048usize,1024usize);
    let n = w*h;
    let (nr,ng) = (720,1832);
    let codes: Vec<u8> = (0..nr*ng).map(|i| (i%251) as u8).collect();
    let start: Vec<_> = (0..nr).map(|i| i as f64/2.).collect();
    let end: Vec<_> = start.iter().map(|a| a+0.5).collect();
    let rad = Radials::new(&codes,nr,ng,&start,&end,250.,2125.).unwrap();
    let coords = |i: usize| ((i%w) as f32-w as f32/2.,h as f32/2.-(i/w) as f32);
    let bearings: Vec<_> = (0..n).map(|i| {
        let (a,b) = coords(i);
        a.atan2(b).to_degrees().rem_euclid(360.)
    }).collect();
    let ranges: Vec<_> = (0..n).map(|i| {
        let (a,b) = coords(i);
        a.hypot(b)*670.
    }).collect();
    time("radar", || rad.sample(black_box(&bearings), &ranges).unwrap());
    let near: Vec<_> = ranges.iter().map(|d| d*0.5).collect();
    time("radar_near", || rad.sample(black_box(&bearings), &near).unwrap());
    let far: Vec<_> = ranges.iter().map(|d| d*2.5).collect();
    time("radar_far", || rad.sample(black_box(&bearings), &far).unwrap());
}
```

## Samples in milliseconds

```text
rad-base radar 17.4214 17.2780 17.6886 19.0703 18.4630 18.9400 19.1410 21.8836 18.8085
rad-base radar_near 19.0725 19.6148 18.6146 18.8538 19.2975 19.7117 18.6687 19.6093 18.6371
rad-base radar_far 18.1682 18.5610 18.4186 19.5574 19.0941 18.9049 19.4699 20.2237 18.7037
rad-gate radar 11.8995 10.7022 12.0382 12.2977 12.0508 11.0692 11.9893 11.6192 10.6193
rad-gate radar_near 18.6371 19.2370 19.2653 18.0416 19.6740 19.1346 18.6218 20.0178 20.1026
rad-gate radar_far 3.4742 3.4658 3.7373 4.4814 3.5342 3.5732 3.7469 4.6989 3.5658
rad-wrap radar 9.7451 10.3737 9.7159 9.8780 10.6598 9.3649 10.5493 10.0101 9.2905
rad-wrap radar_near 15.6889 16.7789 19.7198 15.4825 16.7952 15.0728 15.4742 15.6502 13.9043
rad-wrap radar_far 3.1926 3.2883 3.5327 3.5370 3.1767 3.2291 3.3839 4.1556 3.1676
rad-final radar 4.4016 5.7317 4.4668 4.4089 4.8279 4.9720 4.4109 4.3248 6.7834
rad-final radar_near 7.6553 7.7993 7.2919 7.4749 6.3828 6.4072 7.2770 6.5572 7.4679
rad-final radar_far 2.5813 3.2737 2.7259 2.6955 2.5516 2.5333 2.7608 3.5603 2.9343
rad-final radar 6.2618 4.7229 4.3249 4.8146 5.7108 4.4203 4.5620 5.6800 4.9628
rad-final radar_near 6.5271 8.2604 7.7020 8.2718 7.3438 8.0644 6.9671 8.2748 7.1066
rad-final radar_far 2.7118 2.6293 3.1644 3.3218 3.1753 3.1293 2.5188 2.5019 2.5943
rad-wrap radar 11.9170 10.0677 12.4064 10.0035 8.5716 9.4476 8.4758 9.1691 8.5031
rad-wrap radar_near 13.1409 13.3802 13.5563 12.4217 13.0749 13.1461 13.5456 13.5137 13.0331
rad-wrap radar_far 3.0057 3.4948 4.1074 2.9522 3.0039 3.0452 3.6675 3.6335 3.5871
rad-gate radar 14.3359 13.4184 11.6513 10.4974 12.0434 11.8690 10.9158 12.3280 12.7901
rad-gate radar_near 20.3061 19.8523 19.6393 19.9553 22.1728 20.2155 20.4013 19.2866 20.2812
rad-gate radar_far 3.6057 3.7871 4.5258 3.6081 3.6844 4.5296 4.2063 3.6927 3.6742
rad-base radar 17.6093 17.1984 18.2803 16.4845 17.0439 18.6703 16.5301 18.6135 17.9462
rad-base radar_near 18.2148 18.4303 18.3261 21.6211 18.8191 18.6584 18.6662 18.2509 19.8690
rad-base radar_far 19.5790 18.1510 19.4482 19.2840 20.0365 23.2595 18.4834 20.8731 21.3513
```
