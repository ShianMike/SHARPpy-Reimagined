# Building the ICON nearest-cell index

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Profile of a 2,949,120-point synthetic globe with the native cell count
and a 2880 × 1441 target showed 211–240 ms for tree construction and
268–338 ms for nearest-cell queries. The index is cached across fields.
These times apply to the initial mapping with decoded coordinates.

Group cells by nearest latitude row. Compare neighboring sources with
the existing Cartesian distance calculation, preserving lower-index
ties. The code documents a conservative bound on excluded cells. A
single unverified result triggers the original tree for all interior
rows. The middle version tracks column and cell references. The final
version uses a u16 column and the original u32 cell index.

| Case | Base ms | Bands ms | Compact bands ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| icon | 494.651 | 131.823 | 123.316 | -75.1% |

Two additional runs tested sensitivity to mesh layout. Both use the
same fixture as below with one input change each, warmups as below
and process order base, final, final, base.

- Permuting both coordinate vectors by source index
  `(j * 100003) % n` reduced median time from 617.609 to 248.078 ms
  (59.8%, four timed calls per process).
- Clamping each latitude with `v.clamp(-79., 79.)` forces fallback.
  Median time increased from 4,307.738 to 4,349.519 ms (1.0%, three
  timed calls per process). A mesh with large gaps gets no speedup.
- The dense fixture used more peak working memory. Windows process
  peaks sampled at 20 ms intervals were 133.0 and 133.1 MiB on base
  and 160.8 and 161.0 MiB on the final version. A trial storing only
  cell indices cost 9% more time than storing the column too.
- Six module tests passed, including a new seam and coverage test.
  The original and final versions matched all 20,750,400 indices
  across five meshes including shuffled, coarse, clipped and tied
  coordinates. Real provider downloads are outside these measurements.

Additional raw timings in ms follow.

```text
icon-order-old icon 525.6214 677.8019 810.7708 597.8453
icon-order-last icon 278.8489 279.6520 305.5741 200.9853
icon-order-last icon 205.9791 196.5532 217.3079 299.7173
icon-order-old icon 603.1311 490.7121 632.0863 665.1393
icon-order-old icon 4437.3770 5140.1590 4739.1337
icon-order-last icon 4489.4657 4746.1816 4077.1906
icon-order-last icon 4209.5727 5121.5960 4198.9033
icon-order-old icon 3955.5495 3806.1957 4178.0984
```

## Reproduction

Run order was big, dense, result, result, dense, big. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 5 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_mesh -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/icon_mesh.rs
#[test]
#[ignore]
fn measure_mesh() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..7 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let n=2_949_120usize;
    let lats:Vec<f32>=(0..n).map(|j|(1.-(2.*j as f64+1.)/n as f64).asin().to_degrees() as f32).collect();
    let lons:Vec<f32>=(0..n).map(|j|((j as f64*137.50776405003785)%360.-180.)as f32).collect();
    time("icon",||nearest_indices(black_box(&lats),black_box(&lons)).unwrap());
}
```

## Samples in milliseconds

```text
icon-big icon 486.4018 492.7175 490.6108 474.6430 472.4458
icon-dense icon 146.9982 139.7436 140.4789 125.8372 139.2732
icon-result icon 122.7986 122.3535 129.6732 141.7376 120.2918
icon-result icon 139.4792 117.5077 123.8334 135.3643 119.2336
icon-dense icon 126.9897 125.5824 131.7367 121.3149 131.9086
icon-big icon 499.5386 496.5837 535.5771 521.5161 511.7984
```
