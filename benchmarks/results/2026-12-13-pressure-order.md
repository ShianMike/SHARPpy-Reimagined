# Pressure ordering and exact deduplication

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies,
optimized bench profile. Baseline `ae4c1ab32771b85dd21382717b7c865e3dbb014f`
(3.11.2). Build each revision once and use fresh processes in base, patch,
patch, base order. The median pools 30 samples per revision after dividing
each sample time by its iteration count.

The previous implementation allocated a vector of index and pressure pairs,
sorted it, and built a second index vector. Filtering directly into indices
lets ordered columns skip sorting. Ascending columns reverse after adjacent
duplicates are removed. Mixed columns use a stable sort and final deduplication.
The new regression checks which source row survives when invalid levels
separate duplicates.

## Existing Criterion workload

```powershell
cargo bench --locked --manifest-path rust/sharpmod-rs/Cargo.toml --bench kernels -- `
  'pressure_sort_dedup_100k' --warm-up-time 0.4 --sample-size 15 --measurement-time 1 --noplot
```

The 100,000 descending levels took **1.299 ms before and 0.377 ms after**
(71.0% less). This is ordering alone. ERA5 retrieval, decoding and the
other fields in a column are outside timing. Sample times in ns per call
are rounded to one decimal.

```text
base 1303320.0 1440260.0 2407593.3 1511590.0 1924668.0 1965686.7 2221722.9 1869472.5 1271397.8 1435916.0 1555538.2 2488516.7 1825478.5 1674587.1 1438353.3
patch 433015.0 481910.0 584381.7 739865.0 485318.0 424746.7 413180.7 401456.9 302746.1 294261.0 291772.7 291400.4 287790.8 289622.5 295805.7
patch2 393735.0 406590.0 408325.0 409935.0 407807.0 427880.8 390082.9 364530.0 298302.2 302321.5 297927.7 319877.9 327810.0 320326.8 289737.0
base2 1098414.3 1248635.7 1235395.2 1242907.1 1414251.4 1295073.8 1178418.4 1124326.8 1190158.7 1282872.9 1226271.4 1262219.0 1274746.2 1244141.8 1259011.4
```

## Shorter columns

A separate direct Rust measurement used the same inputs as the added
37- and 137-level benchmarks. Each process timed 11 groups of
`floor(800000 / levels)` calls with black-boxed inputs and results,
using `rustc -C opt-level=3 -C codegen-units=1`. Medians in ns per call
cover two processes per revision. Check all six shapes with the Criterion
command above using `pressure_sort_dedup` as the filter and this patch's
bench file on both revisions. The two measurement methods have different
overheads.

| Order and size | Base ns | Patch ns |
| --- | ---: | ---: |
| descending-37 | 383 | 114 |
| ascending-37 | 405 | 119 |
| mixed-37 | 776.5 | 583 |
| descending-137 | 837.5 | 343.5 |
| ascending-137 | 909 | 359.5 |
| mixed-137 | 2317.5 | 1707.5 |
