# Polar radar gate indexing and PNG rendering

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

On a 720 × 1,832 sweep with 210 physical levels, sorting and deduplicating
took about 12 ms and generating codes took 14 ms out of 31 ms with a warm
projection. Seen filters repeated bit patterns before sorting. Probe also
checks a cached index before binary search. Both trials used 4,096 slots.
Final uses 65,536 slots to reduce collisions on larger sets and a numeric
lower bound on misses. It releases the 256 KiB filter before building the
128 KiB index. The exact sort, precision limit and palette rules remain.

| Case | Base ms | Seen ms | Probe ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| polar | 32.428 | 21.211 | 9.661 | 9.903 | -69.5% |
| polar_wide | 50.300 | 38.282 | 22.741 | 18.664 | -62.9% |
| polar_sparse | 12.366 | 9.526 | 8.248 | 8.723 | -29.5% |
| polar_many | 65.616 | 66.803 | 66.255 | 43.164 | -34.2% |

Each timed call renders a 512 × 512 PNG at the first bundled site (KABR)
with a cached WGS84 projection. Inputs use 210 levels, 1,024 levels, sparse
210-level returns and 32,000 levels, respectively. The first projection adds
about 45 ms on this system and is outside these warm timings. Across 48
separate cases, the serialized bounds and 1,303,969 PNG bytes matched the
base, including narrow and wide metadata, folded gates and missing data.
The lookup also handles both signs of zero in one sweep, consistent with the
existing deduplication rule.

## Reproduction

Run order was base, seen, probe, final, final, probe, seen, base. The renderer used four sampling threads,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Each call includes output allocation and excludes input setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run on a machine with at least four logical CPUs.

```sh
cargo test --locked --release --manifest-path rust/weather-core/Cargo.toml --lib measure_polar -- --ignored --nocapture
```

```rust
// In rust/weather-core/src/polar_radar.rs
#[test]
#[ignore]
fn measure_polar() {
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
    let site = &crate::radar_sites::sites()[0];
    let palette = Palette {
        stops: vec![(-32., "#011122".into()), (90., "#fdfefe".into())],
        units: "dBZ".into(), display: String::new(), stepped: false,
        floor: Some(0.), ceiling: None, ticks: vec![],
    };
    let options = RenderOptions {
        pixels: 512,
        bounds: Some(Bounds { west: site.lon-3., east: site.lon+3.,
            south: site.lat-3., north: site.lat+3. }),
        folded_rgb: Some([120, 80, 162]),
    };
    for (name, levels, stride) in [("polar", 210, 1), ("polar_wide", 1024, 1),
                                   ("polar_sparse", 210, 7), ("polar_many", 32000, 1)] {
        let sweep = Sweep {
            site_id: site.id.clone(), valid_time: String::new(), elevation_angle: 0.5,
            radials: (0..720).map(|r| Radial {
                azimuth: r as f64*0.5, width: 0.5, elevation_angle: None,
                first_gate_m: 2125., gate_spacing_m: 250.,
                values: (0..1832).map(|i| {
                    if (i/19+r)%stride != 0 || i%29==0 { return f32::NAN; }
                    if i%101==0 { return f32::INFINITY; }
                    ((i*37 + r*23 + (i*r)%107)%levels) as f32*0.5-32.
                }).collect(),
            }).collect(),
        };
        time(name, || render_with_options(black_box(&sweep), site, &palette, options).unwrap());
    }
}
```

## Samples in milliseconds

```text
pol-base polar 32.5873 35.4988 38.6317 36.5515 32.9843 38.0817 35.4572
pol-base polar_wide 57.0567 50.7198 49.4531 65.1017 53.6246 55.2604 58.1778
pol-base polar_sparse 12.8581 14.9785 15.2142 13.9496 13.3667 12.3320 12.3992
pol-base polar_many 65.5827 66.9289 61.7333 63.4954 74.5489 70.3015 65.6497
pol-seen polar 20.9201 20.6858 19.9007 20.1051 20.5204 20.3938 21.1095
pol-seen polar_wide 35.7282 39.2750 37.9335 37.4581 38.3933 37.6583 37.8672
pol-seen polar_sparse 10.0498 9.2876 9.9364 9.3186 9.8207 9.0754 9.8168
pol-seen polar_many 65.4951 66.8439 66.8562 68.1883 65.6657 67.5567 65.6715
pol-total polar 10.2919 9.7783 9.4959 10.0744 9.1675 9.5013 9.5108
pol-total polar_wide 23.1619 22.7053 22.3400 23.9044 23.6133 22.5609 22.0573
pol-total polar_sparse 7.9946 8.6057 7.8025 8.9268 7.9785 9.5656 7.7149
pol-total polar_many 67.7709 69.6753 67.0739 66.4006 66.9805 62.2337 64.3817
pol-levels polar 9.8775 9.0429 9.8350 9.4280 9.3875 10.7687 10.3661
pol-levels polar_wide 19.2729 17.8881 18.8323 18.8665 18.1679 17.6816 18.8453
pol-levels polar_sparse 9.9617 7.8629 8.7364 7.5600 8.6938 7.7503 9.1517
pol-levels polar_many 43.3737 42.6034 40.4986 43.6609 43.1394 43.5762 40.4989
pol-levels polar 9.6705 10.0349 9.3184 10.4688 9.9276 10.1514 10.7648
pol-levels polar_wide 18.2578 18.4963 18.4858 19.4638 18.0793 19.3290 20.1070
pol-levels polar_sparse 8.9984 9.9417 8.7103 8.0624 9.4921 7.8520 9.4270
pol-levels polar_many 47.4215 52.3163 42.9872 43.1886 42.8919 43.6203 42.3531
pol-total polar 9.8873 9.3952 9.4139 9.5427 10.1520 9.8901 10.0175
pol-total polar_wide 23.5504 22.7772 21.6310 22.4173 23.4869 23.6237 22.4479
pol-total polar_sparse 8.3581 8.1171 10.0759 7.7998 10.6808 8.1381 8.5993
pol-total polar_many 66.6499 66.9068 64.2075 66.0184 65.7711 65.5906 66.1104
pol-seen polar 21.3125 25.6600 24.9867 23.1814 22.1947 23.2812 25.7136
pol-seen polar_wide 39.4578 38.1701 38.4544 39.0723 47.7287 53.0883 36.8852
pol-seen polar_sparse 10.3871 9.2855 9.3144 10.8140 9.0571 9.7332 9.0696
pol-seen polar_many 67.9735 66.3305 65.6078 65.7952 69.3960 68.8875 66.7621
pol-base polar 30.7643 29.4586 30.7469 30.2166 31.6607 30.3330 32.2690
pol-base polar_wide 46.0728 50.7834 49.8804 48.8601 45.7166 47.0123 49.1201
pol-base polar_sparse 11.2968 11.3454 12.8120 11.5817 12.1067 11.5961 11.0440
pol-base polar_many 67.4250 61.8819 65.6648 66.4264 63.8820 63.0893 63.4138
```
