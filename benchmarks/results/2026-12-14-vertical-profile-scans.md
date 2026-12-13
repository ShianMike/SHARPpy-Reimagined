# Reading vertical profiles without temporary level arrays

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

Each timing covers 1,024 calls. The initial profile on 512 ascending
levels took 3.78 ms preparing interpolators, 1.70 ms checking 6 km
coverage and 3.36 ms querying isotherms. All three built temporary
vectors. The updated code records the first crossing while looking for
an exact temperature, fills interpolator columns directly for strictly
increasing heights, and checks consecutive gaps on ordered profiles.
The sorted fallback still handles out-of-order coverage checks and
repeated heights when preparing an interpolator.

The standard case uses 72 levels. Deep and gaps use 512 levels, with
one missing temperature in eleven for gaps. Isotherm batches use eight
temperatures per iteration. Exact, missing and crossing repeat one
temperature each on the deep profile. The following are native method
timings with no file I/O or caller overhead.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| prepare-standard | 0.554 | 0.228 | -58.8% |
| eligible-standard | 0.192 | 0.028 | -85.6% |
| iso-standard | 0.423 | 0.189 | -55.4% |
| prepare-deep | 2.077 | 1.243 | -40.2% |
| eligible-deep | 1.033 | 0.236 | -77.1% |
| iso-deep | 1.843 | 0.956 | -48.1% |
| exact | 1.419 | 0.229 | -83.8% |
| missing | 1.702 | 1.021 | -40.0% |
| crossing | 1.842 | 0.921 | -50.0% |
| prepare-gaps | 1.977 | 1.129 | -42.9% |
| eligible-gaps | 1.034 | 0.236 | -77.2% |
| iso-gaps | 1.899 | 0.882 | -53.6% |

An alternative that scanned temperatures twice improved exact hits
from 0.220 to 0.123 ms but took 1.034 vs 0.943 ms for the mixed deep
query and 1.411 vs 1.008 ms for a missing level. Those trial medians
used nine samples per process in base, single, double, double, single,
base order. The final comparison below retains the single scan.

All 16 module tests passed. A separate fixed-seed comparison across
6,000 columns matched 48,000 isotherm results, 36,000 interpolators
with eight probes each, and 216,000 coverage decisions. The fixtures
included inversions, gaps, signed zero, duplicate levels and nonfinite
values. Floating-point results were compared by bits.

## Reproduction

Run order was base, final, final, base, final, base, base, final. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 11 timed calls per case. Medians pool four processes for
each version. Timing includes internal allocations and excludes fixture setup
but includes dropping each individual result within the batch.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_vertical5 -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/vertical_profile.rs
#[test]
#[ignore]
fn measure_vertical5() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..13 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    use self::{
        compute_isotherm_pres_and_hght as query, compute_native_six_km_cape_eligible as eligible,
        compute_prepare_interpolator as prepare,
    };
    for (n, name) in [(72, "standard"), (512, "deep"), (512, "gaps")] {
        let h: Vec<_> = (0..n)
            .map(|i| 100. + 14000. * i as f64 / n as f64)
            .collect();
        let p: Vec<_> = h.iter().map(|z| 3. - z / 18240.).collect();
        let t: Vec<_> = h
            .iter()
            .enumerate()
            .map(|(i, z)| {
                if name == "gaps" && i % 11 == 0 {
                    f64::NAN
                } else {
                    25.4 - z * 0.0065
                }
            })
            .collect();
        let targets = [0., -10., -12., -15., -18., -20., -30., -40.];
        {
            time(&format!("prepare-{name}"), || {
                for _ in 0..1024 {
                    black_box(prepare(black_box(&h), &t, 500.));
                }
            });
            time(&format!("eligible-{name}"), || {
                for _ in 0..1024 {
                    black_box(eligible(black_box(&h), 0, 500.));
                }
            });
        }
        time(&format!("iso-{name}"), || {
            for _ in 0..128 {
                for &level in &targets {
                    black_box(query(black_box(&t), &p, &h, black_box(level)).unwrap());
                }
            }
        });
        if name == "deep" {
            for (case, level) in [("exact", t[97]), ("missing", -99.), ("crossing", -13.27)] {
                time(case, || {
                    for _ in 0..1024 {
                        black_box(query(black_box(&t), &p, &h, black_box(level)).unwrap());
                    }
                });
            }
        }
    }
}
```

## Samples in milliseconds

```text
vert-base prepare-standard 0.6778 0.7012 0.6880 0.6609 0.5529 0.5591 0.5425 0.5472 0.5472 0.5422 0.5460
vert-base eligible-standard 0.2015 0.1903 0.1911 0.2020 0.1982 0.1906 0.1900 0.1960 0.2138 0.2586 0.2307
vert-base iso-standard 0.4313 0.4282 0.4307 0.6984 0.7735 0.4749 0.4899 0.5164 0.4234 0.4205 0.4230
vert-base prepare-deep 2.2327 2.1113 2.0705 2.9182 2.1680 2.0509 2.0659 2.0416 2.0696 2.1216 2.4449
vert-base eligible-deep 1.0613 1.0424 1.0417 1.0516 1.0549 1.0448 1.0403 1.0404 1.0360 1.2576 1.0406
vert-base iso-deep 1.8167 1.7383 1.7548 1.9602 1.8411 1.7850 1.9894 2.2344 1.9845 1.8641 1.8586
vert-base exact 1.4279 1.4524 1.4087 1.4230 1.6450 2.2839 1.6232 1.4651 1.4366 1.4160 1.4820
vert-base missing 1.8085 2.0117 2.6421 1.9319 1.7899 1.8101 1.7986 1.8006 1.8043 1.7936 2.0110
vert-base crossing 1.8591 1.8411 1.9150 1.8601 1.8577 2.1799 2.1866 1.9415 1.8557 1.8733 1.8688
vert-base prepare-gaps 1.9902 2.3553 2.1389 2.1121 1.9756 1.9829 1.9794 1.9756 1.9757 2.4356 2.0030
vert-base eligible-gaps 1.1612 1.0299 1.0300 1.0380 1.0217 1.0228 1.0204 1.0698 1.0191 1.2873 1.6093
vert-base iso-gaps 1.8095 1.8483 1.9059 1.8083 1.7844 2.6093 2.1107 2.1026 1.9605 1.8963 2.1000
vert-sorted prepare-standard 0.2795 0.3366 0.3205 0.2467 0.2384 0.2289 0.2184 0.2189 0.2198 0.2251 0.2202
vert-sorted eligible-standard 0.0274 0.0274 0.0288 0.0307 0.0306 0.0313 0.0297 0.0297 0.0296 0.0297 0.0296
vert-sorted iso-standard 0.1776 0.1693 0.1646 0.1645 0.1645 0.1698 0.2022 0.2257 0.2066 0.1720 0.1685
vert-sorted prepare-deep 1.1554 1.1796 1.3798 1.1865 1.1122 1.4423 1.1182 1.2438 1.1248 1.0951 1.3204
vert-sorted eligible-deep 0.2464 0.2566 0.2642 0.2745 0.2359 0.2424 0.2321 0.2368 0.2318 0.2320 0.2322
vert-sorted iso-deep 0.9296 0.9541 0.9580 0.9296 0.9756 1.0308 1.0950 1.0740 0.9447 1.2161 1.2472
vert-sorted exact 0.2275 0.2186 0.2188 0.2186 0.2243 0.2196 0.2199 0.2212 0.2195 0.2373 0.2400
vert-sorted missing 1.0193 1.0677 1.5361 1.0175 1.1310 1.0185 1.0472 1.0074 1.0099 1.0098 1.0140
vert-sorted crossing 0.9207 0.9371 0.9181 0.9231 0.9326 0.9211 0.9205 0.9184 1.0877 0.9154 0.9688
vert-sorted prepare-gaps 1.1963 1.0860 1.1900 1.1649 1.1734 1.0870 1.2308 1.3329 1.1117 1.4215 1.1309
vert-sorted eligible-gaps 0.2480 0.2720 0.2641 0.2498 0.2493 0.2333 0.2318 0.2321 0.2315 0.2313 0.2314
vert-sorted iso-gaps 0.8851 0.8749 0.8773 0.8953 0.8930 0.8787 0.8785 0.8714 0.8755 0.8753 0.9974
vert-sorted prepare-standard 0.2491 0.2618 0.2486 0.2506 0.2489 0.2491 0.2507 0.2507 0.2494 0.2578 0.2491
vert-sorted eligible-standard 0.0314 0.0313 0.0313 0.0314 0.0313 0.0314 0.0314 0.0315 0.0314 0.0313 0.0313
vert-sorted iso-standard 0.1872 0.1873 0.1979 0.1933 0.1972 0.1937 0.1884 0.1886 0.1891 0.1890 0.1888
vert-sorted prepare-deep 1.2532 1.3330 1.5766 1.7944 1.3749 1.2557 1.2509 1.2571 1.2554 1.2417 1.2108
vert-sorted eligible-deep 0.3000 0.3373 0.3249 0.3774 0.2667 0.2688 0.2457 0.2457 0.2457 0.2462 0.2510
vert-sorted iso-deep 1.2907 1.0563 1.0720 1.0447 1.0511 1.0482 1.0493 1.0308 1.0032 1.0324 1.0428
vert-sorted exact 0.2332 0.2339 0.2410 0.2345 0.2342 0.2369 0.2302 0.3311 0.2448 0.2375 0.2436
vert-sorted missing 1.1492 1.3936 1.1558 1.0922 1.1081 1.0985 1.1316 1.1667 1.0720 1.0891 1.2231
vert-sorted crossing 1.0441 1.1810 1.0709 0.9768 0.9524 0.9510 0.9477 0.9511 0.9921 0.9457 0.9425
vert-sorted prepare-gaps 1.1287 1.1297 1.1783 1.4714 1.2991 1.2349 1.1071 1.1514 1.2611 1.1652 1.0478
vert-sorted eligible-gaps 0.2554 0.2403 0.2257 0.2360 0.2247 0.2324 0.2489 0.2523 0.2384 0.2316 0.2206
vert-sorted iso-gaps 0.9121 0.8809 1.3454 0.9410 0.8827 0.9320 0.9535 0.9257 0.9196 0.9206 0.9251
vert-base prepare-standard 0.6474 0.6861 0.5827 0.7348 0.5891 0.5288 0.5765 0.5512 0.5542 0.5334 0.4997
vert-base eligible-standard 0.1931 0.1891 0.1891 0.1894 0.1922 0.1909 0.1705 0.1677 0.1733 0.1671 0.1688
vert-base iso-standard 0.4430 0.4227 0.4219 0.5358 0.6397 0.6314 0.6099 0.4748 0.4689 0.5325 0.5596
vert-base prepare-deep 1.8466 1.8763 1.9958 1.9264 2.0582 2.2134 1.9034 1.9513 1.8995 2.0632 1.8807
vert-base eligible-deep 1.1851 1.0907 1.0287 1.0328 1.0302 0.9793 0.9364 0.9549 0.9356 0.9424 0.9437
vert-base iso-deep 2.1950 1.7960 1.8229 1.8717 1.6568 1.7002 1.7166 1.6795 1.6866 1.6866 1.9229
vert-base exact 1.3306 1.3089 1.3082 1.3034 1.3016 1.3153 1.2926 1.2717 1.2735 1.4208 1.6939
vert-base missing 1.6708 1.6454 1.6582 1.6766 1.6719 1.9227 1.7130 1.6412 1.6284 1.6547 1.6237
vert-base crossing 1.8913 2.0946 1.6630 1.8890 1.9637 1.8090 1.8076 1.8113 1.9418 1.9972 1.6769
vert-base prepare-gaps 1.9944 1.9967 1.9406 1.9450 1.9442 1.9390 2.1450 2.0809 2.0176 1.9970 1.9781
vert-base eligible-gaps 1.0226 1.0167 1.0219 1.0190 1.2547 1.1735 1.1802 0.9662 1.0323 1.0375 1.0119
vert-base iso-gaps 1.7799 2.1649 1.9309 1.9545 2.3640 2.0436 1.9670 1.9633 1.6457 2.0564 1.9842
vert-sorted prepare-standard 0.2187 0.2195 0.2171 0.2174 0.4841 0.3816 0.2334 0.2278 0.3189 0.2902 0.2176
vert-sorted eligible-standard 0.0275 0.0276 0.0277 0.0276 0.0276 0.0276 0.0277 0.0277 0.0277 0.0276 0.0276
vert-sorted iso-standard 0.4424 0.2090 0.2069 0.2061 0.2125 0.2178 0.2240 0.2099 0.2184 0.2157 0.2285
vert-sorted prepare-deep 1.3074 1.2210 1.2734 1.1041 1.1495 1.0955 1.1735 1.3493 1.2583 1.1799 1.1013
vert-sorted eligible-deep 0.2321 0.2353 0.2321 0.2323 0.2321 0.2322 0.2321 0.2321 0.2321 0.2357 0.2315
vert-sorted iso-deep 0.9292 0.9295 0.9364 0.9424 0.9371 0.9387 0.9318 1.1582 1.0075 1.0540 0.9529
vert-sorted exact 0.2822 0.2789 0.2782 0.2309 0.2192 0.2285 0.2395 0.2417 0.2393 0.2497 0.2355
vert-sorted missing 1.0251 1.0072 1.0101 1.0071 1.0105 1.1380 1.0220 1.1352 1.0072 1.0129 1.0082
vert-sorted crossing 0.9166 0.9214 0.9175 0.9204 0.9188 0.9219 0.9182 0.9213 0.9177 0.9208 1.0608
vert-sorted prepare-gaps 1.0712 1.0483 1.0661 1.0676 1.0741 1.0692 1.0667 1.1294 1.1274 1.0924 1.1556
vert-sorted eligible-gaps 0.2320 0.2593 0.5037 0.2455 0.2820 0.3241 0.3161 0.2269 0.3323 0.3588 0.2984
vert-sorted iso-gaps 0.8875 0.8925 0.8950 0.8884 0.8831 0.8718 0.8804 0.8825 0.8874 0.8812 0.8832
vert-base prepare-standard 0.6522 0.6572 0.6471 0.6552 0.5521 0.5546 0.5534 0.5407 0.5449 0.5466 0.5500
vert-base eligible-standard 0.3793 0.3763 0.4451 0.3381 0.3170 0.1933 0.1928 0.1923 0.1924 0.1902 0.1893
vert-base iso-standard 0.4084 0.4061 0.4352 0.4858 0.4100 0.4091 0.4583 0.4199 0.4140 0.4127 0.4102
vert-base prepare-deep 2.0248 2.0880 2.1405 2.0665 2.0280 2.2826 2.1400 2.0333 2.0360 2.1499 2.3454
vert-base eligible-deep 1.0833 1.0242 1.0327 1.1608 1.0213 1.0226 1.0192 0.9630 0.9320 0.9294 0.9270
vert-base iso-deep 1.8735 1.8739 1.9053 1.8949 1.9035 2.1031 2.8312 2.0355 1.8531 1.8459 1.8555
vert-base exact 1.4253 1.4429 1.5133 1.4932 1.3199 1.2895 1.2746 1.2952 1.3264 1.2776 1.3317
vert-base missing 2.1931 2.0913 1.6229 1.6252 1.6674 1.6506 1.6631 1.6085 1.6056 1.7309 1.9050
vert-base crossing 1.6967 1.7487 1.6874 1.6801 1.6954 1.7223 1.9053 1.9453 1.7474 1.6586 1.7144
vert-base prepare-gaps 1.9790 1.9329 2.0959 1.9347 1.9503 1.9491 1.9394 1.9381 1.9521 1.9510 2.2228
vert-base eligible-gaps 1.0756 1.0835 1.0564 1.0324 1.0329 1.0884 1.0333 1.0384 1.0303 1.1585 1.0140
vert-base iso-gaps 1.8760 1.8684 1.8556 1.9088 1.8546 1.8537 1.9013 2.0432 1.7499 2.0128 1.8874
vert-base prepare-standard 0.6478 0.6579 0.6468 0.6498 0.5384 0.5467 0.5394 0.5340 0.5472 0.5480 0.6462
vert-base eligible-standard 0.2144 0.1961 0.1971 0.1992 0.1962 0.1798 0.1756 0.1768 0.1758 0.1889 0.2030
vert-base iso-standard 0.4160 0.4161 0.4157 0.4181 0.4064 0.4063 0.4041 0.4041 0.4161 0.4104 0.4056
vert-base prepare-deep 2.0834 2.1728 2.1136 2.2969 2.1020 2.0909 2.0622 2.0892 2.0705 2.2069 2.0880
vert-base eligible-deep 1.0364 1.0299 1.0343 1.0284 1.0362 1.0933 1.0278 1.0310 1.0265 1.0353 1.0788
vert-base iso-deep 1.8263 1.9366 1.8315 1.8357 1.8273 1.8410 2.0023 1.7088 1.7417 1.7547 1.7707
vert-base exact 1.6987 1.4359 1.4366 1.4982 1.5382 1.5113 1.4686 1.4181 1.4015 1.4054 1.4016
vert-base missing 1.7391 1.6476 1.7480 1.6620 1.6492 1.6672 1.6241 1.6911 1.7122 1.8728 1.7786
vert-base crossing 1.8428 1.8043 1.8040 1.8105 1.8610 1.8492 2.5384 1.7720 1.6524 1.6986 1.7436
vert-base prepare-gaps 1.9475 2.0088 2.4669 1.8523 1.7789 1.7777 2.2051 1.9123 1.7618 1.7674 2.5878
vert-base eligible-gaps 1.0388 1.0358 1.0349 1.0342 1.0277 1.0348 1.0339 1.0368 0.9438 0.9636 1.0034
vert-base iso-gaps 1.8758 1.8330 1.8449 2.0084 1.9190 1.8824 1.6775 2.3472 1.7046 1.6284 1.6329
vert-sorted prepare-standard 0.1965 0.2075 0.1970 0.1960 0.1959 0.1969 0.1961 0.1971 0.1978 0.1965 0.1982
vert-sorted eligible-standard 0.0275 0.0273 0.0274 0.0324 0.0275 0.0275 0.0274 0.0275 0.0275 0.0275 0.0275
vert-sorted iso-standard 0.1653 0.1622 0.1622 0.1623 0.1622 0.2256 0.1626 0.1627 0.1673 0.1626 0.1625
vert-sorted prepare-deep 1.1037 1.1708 1.2996 1.5129 1.1914 1.6973 1.5840 1.3108 1.0336 0.9956 1.0135
vert-sorted eligible-deep 0.2576 0.2622 0.2551 0.3069 0.2414 0.2167 0.2104 0.2244 0.2105 0.2107 0.2106
vert-sorted iso-deep 0.8449 0.8481 0.8975 0.8521 0.8504 1.1726 0.9277 0.9371 0.9276 0.9310 0.9281
vert-sorted exact 0.2182 0.2186 0.2184 0.2200 0.2184 0.2175 0.2177 0.2225 0.2198 0.2193 0.2177
vert-sorted missing 0.9214 0.9160 0.9333 0.9555 0.9347 0.9590 1.2663 1.0418 1.0291 1.0086 1.0103
vert-sorted crossing 0.8701 0.8335 0.8374 0.8337 0.8347 0.8785 0.8335 0.8359 0.8336 0.8385 0.8346
vert-sorted prepare-gaps 1.0764 1.1474 1.1469 1.1437 1.0838 1.0509 1.0546 1.0669 1.0514 1.0773 1.1514
vert-sorted eligible-gaps 0.2350 0.2323 0.2945 0.2355 0.2103 0.2102 0.2100 0.2101 0.2365 0.2232 0.2338
vert-sorted iso-gaps 0.8548 0.8634 0.8248 0.8001 0.8019 0.7918 0.7921 0.8012 0.8173 0.7988 0.7945
```
