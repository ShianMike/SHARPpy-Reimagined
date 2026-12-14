# Projecting GREFS probability grids

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
The two projection modules are unchanged by earlier performance PRs.

Profiling a 720 × 360 probability frame on top of the prior performance
work measured 20.78 ms building the coordinates and 3.02 ms sampling a
precomputed grid. The scalar projection was evaluating the same 360
radii and 720 longitude angles at each of 259,200 pixel centres. The
new loop computes each radius and angle once, leaving longitude
normalization, pixel centres, projection arithmetic and interpolation
unchanged. It stores 720 pairs of f64 values (11.25 KiB) per call.

This table compares the PR independently with main. The two full cases
include a clone of the 185 × 129 probability field, coordinate construction
and resampling. The conus case spans the contiguous US and the zoom case
takes a smaller region from the same synthetic grid. No network or file
decoding is in the timed section.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| coordinates | 23.694 | 2.035 | -91.4% |
| conus | 31.114 | 10.290 | -66.9% |
| zoom | 30.677 | 9.787 | -68.1% |

With the earlier resampling optimizations applied on both sides, the
CONUS median fell from 24.308 to 5.760 ms (76.3%). The smaller region
fell from 24.340 to 6.450 ms (73.5%). That comparison used nine timed
calls per process in the same order as below.

All 13 focused tests passed including the new pixel-centre regression.
Across 16 views, 8,294,400 f64 coordinate values and 4,147,200 f32
pixels matched the old code bit for bit. The comparison includes
equivalent central meridians, two-standard-parallel projections,
a southern cone, a dateline crossing, gaps and out-of-domain cells.

The fixture times the full cases. To isolate coordinate construction
as in the first row, return the two vectors just before the call to
`reproject::regional` in a copy of `ProbabilityGrid::reproject` with
return type `(Vec<f64>, Vec<f64>)`, using the same CONUS bounds.

## Reproduction

Run order was base, final, final, base. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_grefsmain -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/grib/grefs_grid.rs
#[test]
#[ignore]
fn measure_grefsmain() {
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
    let projection = Lambert::new(-95., 25., 25., 6371229.).unwrap();
    let origin = projection.project(-133.459, 12.19);
    let bounds = (-130., -65., 22., 55.);
    let values = Array2::from_shape_fn((129, 185), |(y, x)| {
        if (y * 185 + x) % 109 == 0 {
            f32::NAN
        } else {
            ((x + 5 * y) % 101) as f32
        }
    });
    let frame = || ProbabilityGrid {
        values: values.clone(),
        projection,
        origin,
        dx: 40635.,
        dy: 40635.,
    };
    time("conus", || frame().reproject(black_box(bounds)).unwrap());
    time("zoom", || {
        frame()
            .reproject(black_box((-108., -93., 32., 41.)))
            .unwrap()
    });
}
```

## Samples in milliseconds

```text
grefs-main-old coordinates 24.1957 20.0205 23.1925 20.8657 20.9236 21.1157 21.3625
grefs-main-old conus 27.0410 31.5699 30.4139 30.1085 29.5617 29.7939 29.1587
grefs-main-old zoom 30.8572 30.1741 30.9016 32.1678 26.8607 30.4960 28.5426
grefs-main-new coordinates 2.0306 2.1895 2.3419 1.9089 1.8158 1.7937 1.8582
grefs-main-new conus 11.4047 11.4417 11.5004 9.7189 11.6669 9.3485 9.2007
grefs-main-new zoom 8.5941 8.5640 7.6999 9.1626 9.0991 9.0011 9.6149
grefs-main-new coordinates 2.4287 2.1681 2.1244 2.0401 1.9813 1.9043 2.3069
grefs-main-new conus 10.6368 10.2449 11.2172 9.5929 10.0499 9.5275 10.3341
grefs-main-new zoom 10.5249 10.3265 10.5695 11.1269 10.3662 9.9590 10.4452
grefs-main-old coordinates 24.4919 27.0862 24.2344 24.3822 22.3564 24.9050 24.9186
grefs-main-old conus 32.8871 31.8378 32.8171 31.6159 32.2333 33.8024 30.6573
grefs-main-old zoom 32.9479 31.8924 31.7087 30.0255 32.2276 29.2655 30.2101
```
