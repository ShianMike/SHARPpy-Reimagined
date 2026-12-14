# Native GRIB point extraction

Windows x64, Intel Core i5-1235U, rustc 1.99.1, optimized bench profile,
locked dependencies. The ecCodes DLL came from eccodes 2.50.0. The base
revision is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
The inputs are the canonical planner-selected forecast-hour-zero messages from
16 July 2026. Use the same byte streams for every revision.

| Input | Product | Run UTC | File bytes | SHA-256 |
| --- | --- | --- | ---: | --- |
| RAP | awp130pgrb | 04Z | 9815504 | `67A9CD7521E4E8A61406A516E87F461024EACF2589CD2E2F13F2D30A63E6C42D` |
| NAM | awphys | 00Z | 37539877 | `FAA291AD708CCFCAF209E373BBA50EA59839B08E939281B77424EBB371C42A79` |
| GEFS | atmos.5 | 00Z | 11552600 | `515ABCFEC9962F1E99EC7D13F189B8F1878929705CE86603E19F6A0C617DF50D` |

DLL SHA-256 `1789D65A92AF334BC008E37B425D9C4B8EAA721406CB3B2FC80607BA3DB576A4`.

## Baseline profile

With inventories and geometry already in memory, one RAP lookup spent 1,600
of 1,741 ms unpacking values. NAM spent 577 of 728 ms and GEFS 146 of 200 ms
in the same stage. The old 64 MiB threshold excluded all three inputs from
reuse of the final column. Input size alone poorly predicts unpacking time.

The native timings include opening and mapping the file. A cold sample starts
a process with no native inventory. The OS file cache may be warm. These
measurements exclude downloads and the calling application's own cache, which
can already satisfy some repeated coordinates without calling the decoder.

## Results in milliseconds

| Input | Calls | Main | Exact | Cell | Main to cell |
| --- | --- | ---: | ---: | ---: | ---: |
| RAP | Cold | 2228.74 | 2113.76 | 1983.66 | -11.0% |
| RAP | Exact repeat | 1771.78 | 10.05 | 9.57 | -99.5% |
| RAP | Cold plus two repeats | 5720.60 | 2134.71 | 2002.80 | -65.0% |
| RAP | Evicted geometry and column | 1793.39 | 1868.21 | 1873.19 | 4.4% |
| RAP | Evicted column only | 1727.77 | 1750.07 | 1737.87 | 0.6% |
| NAM | Cold | 1035.21 | 1138.70 | 1048.69 | 1.3% |
| NAM | Exact repeat | 762.97 | 35.72 | 33.20 | -95.6% |
| NAM | Cold plus two repeats | 2562.29 | 1210.65 | 1115.10 | -56.5% |
| NAM | Evicted geometry and column | 824.41 | 865.07 | 870.04 | 5.5% |
| NAM | Evicted column only | 746.72 | 758.65 | 762.98 | 2.2% |
| GEFS | Cold | 330.64 | 335.49 | 337.80 | 2.2% |
| GEFS | Exact repeat | 193.12 | 11.27 | 11.54 | -94.0% |
| GEFS | Cold plus two repeats | 705.22 | 357.61 | 360.89 | -48.8% |
| GEFS | Evicted geometry and column | 198.44 | 192.08 | 196.10 | -1.2% |
| GEFS | Evicted column only | 169.25 | 178.57 | 197.21 | 16.5% |

Cold and evicted controls remain expensive. Hashing the current bytes costs
time even on a miss. The largest increase was 16.5% on the GEFS column-only
eviction control. The three runs show variation in cold and miss times,
so the cold RAP change alone does not establish a speedup.

## Changing coordinates

These measurements isolate the second change. Exact caches matching requests.
Cell also allows a different request when ecCodes selects the same index,
latitude and longitude on a single shared grid for all fields. Both require
identical input bytes and missing-value convention. Both retain at most
16 results with up to 512 levels each.

| Input | Selection | Exact ms | Cell ms | Time change |
| --- | --- | ---: | ---: | ---: |
| RAP | Same cell | 1802.36 | 58.52 | -96.8% |
| RAP | Different cell | 1769.62 | 1818.73 | 2.8% |
| RAP | Distant cell | 1755.13 | 1823.56 | 3.9% |
| NAM | Same cell | 823.83 | 104.19 | -87.4% |
| NAM | Different cell | 835.97 | 849.37 | 1.6% |
| NAM | Distant cell | 817.93 | 833.38 | 1.9% |
| GEFS | Same cell | 189.49 | 17.08 | -91.0% |
| GEFS | Same cell, wider offset | 178.68 | 17.14 | -90.4% |
| GEFS | Distant cell | 187.10 | 191.80 | 2.5% |

## Reproduction

Use the ecCodes library and its dependencies on the runtime search path.
For each model, set `SHARPMOD_ECCODES_LIBRARY` to the library file and
`SHARPMOD_GRIB_BENCH_FIXTURE` and `SHARPMOD_GRIB_TEST_FIXTURE` to the same
GRIB file. Set `SHARPMOD_GRIB_PROFILE_REFERENCE` to a fresh JSON file path
for each model and keep it across runs. Set `SHARPMOD_GRIB_PROFILE_OUTPUT`
to a different path for each run. Build once per revision and run the
optimized test executable printed by Cargo from the same directory.

```powershell
cargo bench --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib --no-run
& $exe grib::profiling::profile_configured_point_extraction --ignored --nocapture
& $exe fixed_fixture_multipoint_matches_scalars_when_configured --nocapture
```

The profiler checks every matrix value, selected coordinate, vorticity bit,
level count, surface merge and removal count against the base output. It now
clears the column cache for the two geometry controls. On the base revision
these small inputs had no cached columns. The additional coordinate sequence
in the second test starts in the first patch commit. It compares all five
scalar outputs with one independent vector decode in the same process.

Each set uses a fresh process for each model and each test. Revision order
was main, exact, cell, cell, exact, main, main, exact, cell. Exact is commit
`fbd8e1c98c5c452ce28cda8b46f53b2d14b18150`. Cell includes both changes.
Values are medians of three runs, or six observations for exact repeats.
The three-call measurement sums the first three calls within each run before
taking the median.

## Samples in milliseconds

Each row gives cold, two exact repeats, both caches evicted and just the
column evicted. After the slash are the separate scalar timings for
(35.18, -97.44) twice, (35.18001, -97.44001), (35.23, -97.39) and
(36.18, -98.44). The middle offset stays in the original cell on GEFS only.

```text
rap main1 2108.581 1870.785 1741.23 1793.395 1727.765
rap main2 2377.407 1802.322 1962.777 2226.054 1991.814
rap main3 2228.743 1704.568 1661.827 1737.116 1716.876
rap exact1 2113.76 11.036 9.915 1868.214 1750.074 / 2071.01 9.856 1839.604 1769.621 1755.998
rap exact2 2196.751 12.139 10.187 1887.722 2088.25 / 2131.922 9.629 1802.357 1811.898 1755.134
rap exact3 1930.619 9.04 8.737 1834.766 1733.556 / 2184.211 10.196 1787.018 1735.416 1751.388
rap cell1 2195.449 11.049 9.931 2010.11 1753.548 / 2232.777 10.147 58.525 1797.761 1780.589
rap cell2 1983.662 9.347 9.792 1873.193 1735.214 / 2021.569 9.023 54.944 1818.733 1823.558
rap cell3 1941.722 9.147 9.002 1776.155 1737.87 / 2137.423 9.527 66.623 2069.717 2116.973
nam main1 1035.213 798.695 728.379 824.408 746.718
nam main2 1073.582 794.411 723.975 773.559 702.818
nam main3 1013.789 773.744 752.189 909.25 865.333
nam exact1 1138.7 37.545 34.407 887.957 746.46 / 1028.532 34.663 823.833 835.968 817.927
nam exact2 1372.21 37.102 37.038 865.074 797.452 / 1022.839 33.651 921.045 897.744 871.226
nam exact3 1049.845 33.215 33.115 861.644 758.653 / 1013.585 33.708 821.253 788.586 799.957
nam cell1 1087.809 36.484 38.714 891.419 762.975 / 1015.202 36.023 105.238 825.755 802.529
nam cell2 1048.694 33.45 32.958 870.037 730.798 / 1025.715 32.48 103.227 849.37 920.386
nam cell3 1048.277 31.574 31.435 836.289 910.16 / 1062.762 32.736 104.19 863.196 833.376
gefs main1 376.494 198.298 199.921 210.935 178.165
gefs main2 330.643 188.588 185.993 187.335 169.253
gefs main3 314.966 169.873 197.659 198.444 166.637
gefs exact1 335.749 12.153 11.034 189.969 197.509 / 325.234 10.962 178.534 178.682 187.097
gefs exact2 335.49 11.713 10.408 193.898 178.575 / 382.635 12.775 204.073 194.006 189.205
gefs exact3 312.559 11.505 10.287 192.083 176.126 / 325.433 10.247 189.494 178.239 174.725
gefs cell1 337.799 11.553 11.536 196.103 196.769 / 336.41 11.035 17.809 17.137 191.8
gefs cell2 319.485 10.916 10.554 193.507 197.21 / 357.461 11.92 17.084 18.699 233.598
gefs cell3 572.405 20.705 13.363 287.428 229.833 / 305.132 11.027 16.713 16.742 181.961
```
