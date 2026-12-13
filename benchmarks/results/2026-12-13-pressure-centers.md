# Synoptic pressure-center detection

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The initial profile on a 2048 × 1024 global grid spent 273–387 ms
computing extrema, 90–119 ms smoothing and 8–13 ms choosing labels.
Only a cell winning its own window can become a center. Eliminate
losers early and check the whole window for survivors. This removes
the horizontal and full-grid winner arrays. With 16-byte winner pairs,
the old second scan could have three such grids live (96 MiB).

The scan column checks the adjacent rows before the full window. The
next two columns add parallel smoothing and direct summation in fully
finite interior windows. The last column of timings also screens the
immediate left and right neighbors. The public function, masks,
row-major addition order, wrap rules and candidate order are unchanged.

| Case | Base ms | Scan ms | Parallel ms | Interior ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| regional | 65.048 | 25.881 | 13.741 | 11.464 | 10.514 | -83.8% |
| global | 355.273 | 92.172 | 54.912 | 43.075 | 38.222 | -89.2% |
| noisy | 65.951 | 35.098 | 27.724 | 22.114 | 17.641 | -73.3% |

Regional and noisy grids use 1024 × 512 cells. Global uses 2048 × 1024.
Fixtures include regular gaps. These times cover detection from the
f32 field through the final ordered labels. The benchmark makes no
file or network requests.

A separate differential check matched all 148,478 ordered candidates
including prominence bits on 4,410 grids. On 4,365 completed cases it
matched all 24,914 returned centers including coordinate bits. The
remaining 45 stress cases (extreme magnitudes or sparse discrete data)
triggered the same existing sort panic in both versions. The comparator
breaks equal prominence ties by pressure only within a kind, then by
flat index. Mixed kinds can violate transitivity. This change leaves
that ordering policy untouched. The benchmark fixtures all completed.

## Reproduction

Run order was base, scan, par, fast, final, final, fast, par, scan, base. Each process used four Rayon workers,
two warmups and 7 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_centers -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/pressure_centers.rs
#[test]
#[ignore]
fn measure_centers() {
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
    for (name,width,height) in [("regional",1024,512),("global",2048,1024),("noisy",1024,512)] {
        let bounds = if name == "global" { [-180.,-90.,180.,90.] } else { [-125.,25.,-65.,55.] };
        let field: Vec<f32> = (0..width*height).map(|i: usize| {
            let x=(i%width) as f32;
            let y=(i/width) as f32;
            let noise=if name=="noisy" { (i.wrapping_mul(2654435761) % 67) as f32 * 0.15 } else { 0. };
            if i%83==0 {f32::NAN} else {1008.+12.*(x*0.02).sin()+9.*(y*0.022).cos()+noise}
        }).collect();
        time(name, || detect(black_box(&field),height,width,&bounds,"hPa"));
    }
}
```

## Samples in milliseconds

```text
centers-base regional 65.4584 85.5874 54.2763 75.9772 72.8019 59.3105 76.7666
centers-base global 513.0789 490.5673 472.9563 398.9814 360.7258 446.6143 497.5357
centers-base noisy 92.8455 65.8198 75.2676 68.4674 65.2496 68.8160 67.5254
centers-scan regional 26.6804 22.9409 22.2461 20.4058 27.2097 30.3352 23.5760
centers-scan global 115.8710 94.7845 112.2123 134.5304 85.1507 90.0549 81.7811
centers-scan noisy 39.1042 41.9755 43.9602 47.5352 48.8038 34.0910 36.1050
centers-par regional 14.1606 15.5022 15.3235 16.1376 15.3439 14.6767 13.4974
centers-par global 57.6070 58.1378 59.5070 63.8561 62.6101 57.3232 59.0366
centers-par noisy 28.0342 29.1819 29.3900 29.2500 28.3878 27.9217 28.9650
centers-fast regional 11.3906 10.9715 12.1176 11.1480 10.8631 12.0773 11.5946
centers-fast global 44.3246 43.9195 44.4592 45.0877 42.1753 42.8534 43.3290
centers-fast noisy 24.5438 23.1669 23.4453 23.3639 23.3021 22.7933 22.5911
centers-final regional 11.9134 10.5099 11.0229 10.8837 11.0758 10.5286 11.3214
centers-final global 38.8723 40.1282 38.0776 39.9167 37.8141 38.2416 37.7171
centers-final noisy 18.5130 17.7433 18.5821 17.6684 17.6139 18.0144 17.7533
centers-final regional 10.2974 9.4070 9.1373 10.5179 10.0824 10.0567 10.2103
centers-final global 37.6225 38.2034 39.2291 40.2383 40.5650 38.1245 33.0806
centers-final noisy 18.3752 12.9819 12.3893 12.7195 14.0035 12.5592 15.3747
centers-fast regional 11.6433 12.2110 11.4823 11.0928 11.4550 10.9335 11.4739
centers-fast global 44.9540 43.2965 37.4748 35.2487 39.2540 33.5270 41.3378
centers-fast noisy 16.5007 21.6364 17.3667 21.3900 21.0747 17.5546 14.8522
centers-par regional 13.4500 13.7520 13.7300 12.9734 12.8675 12.0587 12.6833
centers-par global 50.0631 42.8160 46.5734 45.3206 52.5006 46.5306 42.6131
centers-par noisy 23.4689 27.0758 26.7139 24.9265 20.0900 27.5258 20.0806
centers-scan regional 28.9169 18.8714 25.0814 21.2501 27.0224 27.4006 31.4283
centers-scan global 111.7748 94.2901 80.7974 79.5010 76.9258 98.3492 77.2769
centers-scan noisy 25.2044 28.0776 33.7851 41.3007 30.2287 29.6334 28.8274
centers-base regional 67.8903 85.0157 58.2882 64.6380 61.2175 51.1984 50.9739
centers-base global 286.7404 290.5743 285.9194 290.9493 349.8203 322.2853 281.6484
centers-base noisy 62.3514 83.2546 64.6648 64.8673 57.1979 66.0832 59.9002
```
