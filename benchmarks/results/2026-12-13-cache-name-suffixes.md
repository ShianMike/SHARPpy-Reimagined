# Storage scan filename matching

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Storage inventory uses the same short lists of suffix globs on
every file. The maps and live cases use the corresponding patterns
from the bridge. The default pattern matches any filename. A literal
suffix can be checked directly. Windows uses ASCII case folding for
ASCII inputs and retains the original Unicode matcher otherwise.
Complex wildcard or character class patterns retain that matcher too.

The first three cases each process 32,768 deterministic names in memory.
The last walks an existing source tree with the same map filters and
includes filesystem work. Metadata, path containment, symlink handling
and partial-file checks are unchanged.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| maps | 54.643 | 1.550 | -97.2% |
| live | 48.239 | 1.320 | -97.3% |
| any | 17.515 | 0.095 | -99.5% |
| directory | 15.197 | 13.534 | -10.9% |

The directory timing varies with the filesystem and local cache state.
The single-threaded in-memory results isolate matching costs. Four
Rust tests passed. A separate Windows comparison matched 911,250
original outcomes from 18 patterns and 50,625 generated names.

## Reproduction

Run order was orig, final, final, orig. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/weather-core/Cargo.toml --lib measure_cachehits -- --ignored --nocapture
```

```rust
// In rust/weather-core/src/bridge_cache.rs
#[test]
#[ignore]
fn measure_cachehits() {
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
    let names:Vec<_>=(0..32768).map(|i| {
        let suffix=[".json.gz",".part",".png",".txt",".PNG",".ar2"][i%6];
        format!("hrrr-20261213T00Z-f{:03}-{:064x}{}",i%48,i,suffix)
    }).collect();
    for (label,patterns) in [("maps",vec!["*.png","*.json.gz","*.part"]),
       ("live",vec!["*.json.gz","*.part"]),("any",vec!["*"])] {
        time(label,||black_box(&names).iter().filter(|name|patterns.iter()
            .any(|s|glob_matches(black_box(s),name))).count());
    }
    let dir=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sharpmod-rs/src");
    let patterns=vec!["*.png".into(),"*.json.gz".into(),"*.part".into()];
    time("directory",||scan_storage_files(black_box(&dir),&patterns,0.).unwrap());
}
```

## Samples in milliseconds

```text
cache-orig maps 85.3371 64.9689 61.8874 58.3581 53.0963 58.2866 66.1004 54.1834 60.2016
cache-orig live 48.9760 47.5018 56.2695 58.9121 58.9774 43.1353 62.7108 64.4550 53.1828
cache-orig any 22.9525 18.3631 18.4544 18.7474 18.2284 22.1261 24.2431 19.6744 22.2675
cache-orig directory 19.0698 18.7303 22.3969 21.6786 18.9746 20.9697 19.8880 16.9049 17.3924
cache-final maps 1.6780 1.9023 1.9289 1.7582 1.5244 2.0197 1.6038 1.5547 1.5462
cache-final live 2.4487 2.3460 1.7030 1.6127 1.4793 1.2966 1.3076 1.2519 1.2170
cache-final any 0.0978 0.0881 0.1830 0.1935 0.1798 0.1736 0.1741 0.1839 0.1861
cache-final directory 14.0400 22.9927 14.2102 17.4606 18.0308 13.7791 12.9273 14.6259 13.2891
cache-final maps 1.4198 1.3522 1.3487 1.3998 1.3551 1.4443 1.4851 1.7545 1.5889
cache-final live 1.3319 2.0926 1.7878 1.3580 1.2453 1.1752 1.2725 1.2028 1.1707
cache-final any 0.1162 0.0822 0.0822 0.0822 0.0830 0.0844 0.0888 0.0914 0.0853
cache-final directory 11.8255 16.5846 14.1498 12.9717 12.1614 11.9737 12.9140 12.2549 11.4522
cache-orig maps 45.5326 45.7237 47.5926 46.1209 46.0381 55.1028 47.3064 53.0553 56.3873
cache-orig live 39.2077 36.7782 42.5391 55.4175 57.5715 39.2171 38.8534 40.7482 39.2157
cache-orig any 15.1615 15.2965 15.2066 15.5018 16.6659 16.8013 16.6687 16.7266 16.7085
cache-orig directory 12.7173 12.9561 13.4889 11.4507 12.8871 12.8712 12.7770 13.2084 12.7372
```
