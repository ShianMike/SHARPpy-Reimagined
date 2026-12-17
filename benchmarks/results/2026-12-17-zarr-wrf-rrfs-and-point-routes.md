# Wave W Performance Benchmark — Zarr Planning/Normalization, WRF Extraction, RRFS & Point Routes

- **Branch:** `perf/zarr-wrf-rrfs-and-point-routes`
- **Base:** `e898e9560bbdb97a6bf94d10964e04495029618a`
- **Profile:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- --nocapture --test-threads=1` (`2` warmups + `7` alternating `AB`/`BA` pairs per workload, median comparison)

## Summary of Changes
- `rust/sharpmod-rs/src/rrfs_nomads/mod.rs`: Normalize ASCII RRFS domain identifiers in a fixed `[u8; 32]` stack buffer (preserving Unicode fallback) in `lookup_domain`, borrow Python strings directly without cloning in `domain_from_py` / `rrfs_domain_for`, apply `pyo3::intern!`, and format NOMADS/ensemble URLs directly into one pre-sized `String::with_capacity(144)` buffer via `std::fmt::Write` in `rrfs_build_url`.
- `rust/sharpmod-rs/src/model_point_routes.rs`: Accept borrowed `&str` in `Subsets::observe` and `Option<&str>` in `prefer_model_point_subset` so existing route keys update in-place without heap allocation or cloning; borrow `PyString` keys with `pyo3::intern!` in `ModelPointSubset::__call__`.
- `rust/sharpmod-rs/src/zarr_point/mod.rs`: Parse consolidated `.zarray` metadata keys in `hrrr_pressure_plan` with zero-allocation 5-segment `.split('/')` checks and byte-level ASCII validation; optimize `hrrr_surface_plan` with `PyDict` fast-path iteration and `PyString` borrowing; pass positional `dtype` into `np.frombuffer(raw, dtype)` and apply `pyo3::intern!` in `decode_hrrr_zarr_point` and `geometry`. *(Note: `zarr_point/fetch.rs` was left unchanged after focusing on the measured hot paths.)*
- `rust/sharpmod-rs/src/zarr_point/normalize.rs`: Read contiguous `PyReadonlyArray1` slices without extra `PyDict` kwargs wrappers, hoist column slice lookups outside the level loop, push directly to column vectors, flatten via preallocated `Vec::with_capacity(9 * count)`, and apply `pyo3::intern!`.
- `rust/sharpmod-rs/src/wrf_point.rs`: Import `numpy` and `float64` once per `wrf_point_columns` call instead of per-variable in `column()`, inspect `PyReadonlyArrayDyn::shape()` directly and read C-contiguous (`is_c_contiguous()`) slices without `.ravel()` / Python shape extraction, apply `pyo3::intern!`, and write directly into 6 preallocated pressure-sorted output columns instead of transposing an intermediate `Vec<[f64; 6]>`.

## Paired `--release` Timing Results (7 Alternating AB/BA Pairs)

| Benchmark | Baseline Median (ns) | Candidate Median (ns) | Speedup | Pair Wins |
| --- | ---: | ---: | ---: | :---: |
| `rrfs_lookup_domain_x40000` | 5,035,900 | 843,400 | **5.971x** | 7/7 |
| `rrfs_build_url_x3000` | 8,685,500 | 2,929,500 | **2.965x** | 7/7 |
| `subsets_observe_x100000` | 6,284,400 | 2,245,800 | **2.798x** | 7/7 |
| `zarr_pressure_plan_x40` (50 levels) | 9,733,600 | 5,958,800 | **1.633x** | 7/7 |
| `zarr_decode_point_f64_x1000` (150x150 chunk) | 1,745,400 | 1,077,700 | **1.620x** | 6/7 |
| `zarr_normalize_point_x150` (50 levels) | 4,364,800 | 3,238,400 | **1.348x** | 7/7 |
| `wrf_point_columns_x25` | 11,513,700 | 9,806,500 | **1.174x** | 5/7 |

### Raw Samples (ns)
- `rrfs_lookup_domain_x40000`: base=`[5185200, 5576000, 5035900, 5223600, 4761100, 4550700, 4560100]` | new=`[843400, 859600, 866500, 911100, 728400, 767700, 829300]`
- `rrfs_build_url_x3000`: base=`[9171600, 8685500, 9318500, 7902000, 7662100, 8630100, 9008800]` | new=`[2983600, 2883500, 2735300, 2733200, 3970000, 3620600, 2929500]`
- `subsets_observe_x100000`: base=`[5667000, 5748500, 5897300, 6437000, 6284400, 6697800, 6426000]` | new=`[1978600, 1972100, 2232700, 2324800, 2253600, 2245800, 2281500]`
- `zarr_pressure_plan_x40`: base=`[10284700, 8968500, 9119900, 8830200, 11414200, 9811000, 9733600]` | new=`[6557200, 5570900, 5958800, 6826800, 5209600, 6409300, 5602300]`
- `zarr_decode_point_f64_x1000`: base=`[1594600, 1665300, 1669400, 1788500, 1784500, 1778800, 1745400]` | new=`[998000, 1051700, 1077700, 1072100, 1998300, 1581100, 1088300]`
- `zarr_normalize_point_x150`: base=`[4123400, 4132100, 4195900, 4609100, 4453600, 5938900, 4364800]` | new=`[3166900, 3101200, 3111400, 3409600, 3261300, 3272900, 3238400]`
- `wrf_point_columns_x25`: base=`[10404500, 11513700, 10300100, 12130600, 9882500, 12601800, 11678100]` | new=`[10648500, 9477600, 9806500, 10615200, 10606500, 8595200, 8825800]`
