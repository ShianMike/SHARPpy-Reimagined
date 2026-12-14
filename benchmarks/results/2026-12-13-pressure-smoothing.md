# Pressure smoothing for display contours

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Smoothing was the largest component of a regional sea-level pressure
contour request. Both parallelizes the original horizontal and vertical
passes. Bands processes 64 output rows at a time with the required input
overlap. This trial duplicated some work. Final also pairs finite anomalies
with their valid coverage once per source row and applies each weight
across a full row. Each cell retains its original accumulation order.

| Case | Base ms | Both ms | Bands ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| pressure_global | 36.196 | 20.884 | 25.307 | 16.442 | -54.6% |
| pressure_region | 95.293 | 48.265 | 57.376 | 36.640 | -61.5% |
| pressure_gaps | 90.634 | 40.332 | 53.373 | 34.819 | -61.6% |

At width 2048 the full intermediate array used 32 MiB. Each active
band now holds at most 88 intermediate rows, or 2.75 MiB, plus two row
buffers. Adjacent bands recompute up to 24 rows. Constructing the field
and tracing segments are excluded. A separate comparison matched all
8,042,877 f64 bit patterns across 30 inputs including poles, missing
data, narrow grids and partial bands.

## Reproduction

Run order was base, both, bands, final, final, bands, both, base. Each process used four Rayon workers,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_p3grid -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/contours/pressure.rs
#[test]
#[ignore]
fn measure_p3grid() {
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
    let (width, height) = (2048usize, 1024usize);
    let field: Vec<_> = (0..width*height).map(|i| {
        let (x,y) = ((i%width) as f64, (i/width) as f64);
        1000. + 12.*(0.004*x).sin() + 9.*(0.006*y).cos()
    }).collect();
    let gaps: Vec<_> = field.iter().enumerate()
        .map(|(i,&v)| if i%83==0 {f64::NAN} else {v}).collect();
    let region = (-125., -65., 25., 55.);
    let world = (-180., 180., -90., 90.);
    for (label, values, bounds) in [("global", &field, world), ("region", &field, region),
                                     ("gaps", &gaps, region)] {
        let proj = Projection::new(height,width,bounds).unwrap();
        time(&format!("pressure_{label}"), || smooth_grid(black_box(values),height,width,&proj));
    }
}
```

## Samples in milliseconds

```text
base3 pressure_global 61.7587 47.6093 60.6954 40.1732 33.1045 35.3849 34.3097
base3 pressure_region 130.4197 85.0579 89.1815 92.6283 101.4118 97.9574 102.5256
base3 pressure_gaps 87.4005 86.8097 84.6040 97.0676 88.9637 86.5116 85.0458
pressure-xy pressure_global 20.7469 20.9000 19.4618 18.8121 21.6468 20.5015 20.8466
pressure-xy pressure_region 51.3156 42.9237 44.1310 50.5079 51.5586 53.1976 64.0006
pressure-xy pressure_gaps 39.1666 57.3760 41.4601 45.2947 40.1857 40.4780 39.1950
pressure-band pressure_global 19.3747 25.1270 28.8941 25.1196 25.4879 22.4371 26.6740
pressure-band pressure_region 58.2423 69.6689 66.9949 51.5278 52.3491 46.4804 49.9794
pressure-band pressure_gaps 50.3834 51.8656 60.2928 51.6561 51.2692 54.8797 47.3316
pressure-final pressure_global 19.2562 16.4244 20.3729 15.8555 22.1881 13.3715 18.1011
pressure-final pressure_region 30.8266 39.0140 34.7434 44.4268 43.6355 38.0089 45.6884
pressure-final pressure_gaps 37.0956 34.9057 30.9574 32.1518 33.5410 31.1427 35.9847
pressure-final pressure_global 16.4590 14.5240 17.5804 15.9352 18.5662 15.9167 15.5215
pressure-final pressure_region 41.8888 34.9339 27.8741 32.7431 33.7221 40.2458 35.2715
pressure-final pressure_gaps 36.2507 32.8047 36.2781 43.3668 49.4642 28.8211 34.7331
pressure-band pressure_global 28.9234 25.0895 29.4816 26.1260 23.5322 20.4706 27.1979
pressure-band pressure_region 63.9303 66.1585 69.1974 53.5886 59.8224 56.5087 55.8681
pressure-band pressure_gaps 55.2490 42.6116 55.3432 47.9790 63.4947 65.4716 63.1405
pressure-xy pressure_global 23.4027 17.5800 22.2206 20.8685 23.1496 23.8616 22.3966
pressure-xy pressure_region 45.6067 52.4877 49.9370 46.5938 43.2341 39.4816 39.0226
pressure-xy pressure_gaps 36.4720 47.7053 42.3633 39.9095 39.7380 40.0194 50.8279
base3 pressure_global 37.6363 35.7793 35.5101 37.1102 34.3749 36.0870 36.3040
base3 pressure_region 91.4023 132.7271 99.0188 89.7167 89.5513 100.3120 90.9690
base3 pressure_gaps 92.3040 99.4827 95.0258 92.3096 93.9915 95.0506 85.9504
```
