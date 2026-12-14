# Joining display contour paths

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Graph construction took 32–36 ms of a 43 ms call on 73,260 segments.
Reserve storage for the node list and lookup tables using the segment
count. Then identify each unrounded sample interval by its row-major
index and keep the two rounded fractions separate. Zero marks an exact
vertex. A crossing rounded to zero uses one.

The last step uses the first incident edge to recognize duplicates
where at least one endpoint was new. Only joins between existing nodes
enter the set. Neither the traversal order nor the curve budget changes.

| Case | Base ms | Reserved ms | Smaller keys ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: | ---: |
| sparse_28645 | 8.190 | 7.316 | 4.537 | 4.885 | -40.4% |
| long_73260 | 29.771 | 27.436 | 16.056 | 14.428 | -51.5% |
| gaps_65265 | 27.745 | 22.273 | 15.681 | 13.422 | -51.6% |

Timing starts with precomputed segments. The suffix gives the number of
input segments. Extraction and map projection are outside the timed
region. The final set change saved 1.6–2.3 ms in the two larger cases.
The smaller case was 0.35 ms slower than the intermediate version with
compact keys alone and 40.4% faster than base.

A separate comparison with the original matched 2,254,147 paths and
17,725,454 vertices across 512 graphs, including level and coordinate
bits, direction and path order. Cases included synthetic contour fields,
gaps, shuffled and reversed duplicates, junctions, signed zero and
crossings within 1e-10 of a vertex.

## Reproduction

Run order was original, capacity, small, final, final, small, capacity, original. Each process used four Rayon workers,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_paths -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/isobar_paths.rs
#[test]
#[ignore]
fn measure_paths() {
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
    let (width,height)=(2048usize,1024usize);
    for (label,freq,skip) in [("sparse",0.004,0),("long",0.02,0),("gaps",0.02,83)] {
        let values:Vec<f64>=(0..width*height).map(|i| {
            if skip!=0 && i%skip==0 {return f64::NAN}
            let (x,y)=((i%width) as f64,(i/width) as f64);
            1008.+12.*(x*freq).sin()+9.*(y*freq*1.1).cos()
        }).collect();
        let edges=crate::contours::extract_display_levels(&values,height,width,4.,100_000).unwrap();
        time(&format!("{}_{}",label,edges.len()), || {
            smooth_paths(black_box(&edges),&values,height,width)
        });
    }
}
```

## Samples in milliseconds

```text
path-original sparse_28645 8.2036 7.2597 8.9962 8.1765 8.9455 7.3670 9.5738 7.9499 9.4957
path-original long_73260 25.4389 28.1662 31.1171 29.8853 27.1134 33.6017 36.5424 31.0293 33.6600
path-original gaps_65265 34.6590 35.9294 26.1716 24.7438 36.0937 26.8433 33.5996 33.7278 31.3846
path-capacity sparse_28645 9.1735 9.5131 11.0350 10.0242 6.3321 5.5587 7.1590 11.2137 7.7448
path-capacity long_73260 29.1348 26.9041 24.4666 26.7494 21.3105 18.9231 25.4469 19.9818 26.3361
path-capacity gaps_65265 25.5730 24.8784 18.6244 23.0876 22.9059 18.1528 20.7548 24.7344 29.1544
path-small sparse_28645 4.2346 5.0567 5.9175 4.6342 4.5722 7.5728 4.0349 4.0451 4.1789
path-small long_73260 15.8066 18.4541 15.2134 18.0782 12.4374 17.6483 15.4107 15.4415 15.0403
path-small gaps_65265 12.5775 12.9081 20.7192 17.2872 14.3856 13.0899 19.9429 15.8831 16.5310
path-final sparse_28645 6.0176 4.8074 4.2217 5.2897 4.4648 3.9611 5.9922 5.1383 5.2093
path-final long_73260 18.0537 13.8755 13.0157 12.8525 14.4815 17.8574 14.3741 12.3234 17.0925
path-final gaps_65265 13.9093 12.2505 13.5015 13.3515 11.9501 14.7621 12.0997 13.4119 14.1644
path-final sparse_28645 4.9622 4.4389 4.6301 5.1594 4.3938 4.3639 5.3195 4.9677 4.5172
path-final long_73260 13.2973 17.2135 15.3391 14.7051 12.0883 11.0447 17.5824 12.8725 16.4746
path-final gaps_65265 13.6178 12.0691 13.5590 13.6941 12.4385 11.6641 13.4327 13.4942 12.0472
path-small sparse_28645 4.3706 3.9524 3.8461 5.0999 5.7422 4.5027 4.9659 4.9078 3.8262
path-small long_73260 23.0289 16.9729 14.5837 12.2422 16.3061 13.6064 16.8591 18.2261 18.7052
path-small gaps_65265 12.9755 12.4093 17.1637 18.4601 17.7428 16.9064 14.6894 12.6889 15.4785
path-capacity sparse_28645 6.6263 6.0832 6.4683 9.6703 7.4739 6.3599 6.2752 8.6754 5.8554
path-capacity long_73260 31.7012 34.8550 33.2574 34.0819 34.0711 30.6990 30.8537 27.5935 27.2791
path-capacity gaps_65265 25.9539 18.4978 20.1927 21.6405 23.9983 27.2698 18.2268 16.5530 19.2837
path-original sparse_28645 7.4143 10.7797 6.7148 9.2261 7.9884 9.6838 8.5793 7.6498 7.9552
path-original long_73260 27.6313 28.4483 29.6573 42.4900 30.8395 41.9976 25.9131 28.5074 26.4570
path-original gaps_65265 26.1561 25.0187 25.6526 30.2592 28.6472 32.6642 26.8070 24.8256 24.1818
```
