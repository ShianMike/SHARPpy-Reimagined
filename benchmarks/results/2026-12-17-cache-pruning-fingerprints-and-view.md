# Wave V Performance Benchmark — Cache Pruning, Fingerprints, Sounding View & Decoder Clean

- **Branch:** `perf/cache-pruning-fingerprints-and-view`
- **Base:** `e898e9560bbdb97a6bf94d10964e04495029618a`
- **Profile:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- --nocapture --test-threads=1` (`2` warmups + `7` alternating `AB`/`BA` pairs per workload, median comparison)

## Summary of Changes
- `rust/sharpmod-rs/src/bridge_cache_bindings.rs`: Replace per-byte `format!("{b:02x}")` loops in `encode_hex_lower` (`sha256_hex` and `random_hex8`) with a fixed lowercase nibble lookup table; reuse `PyString::to_str`, pre-size `Vec`, and write directly into `serde_json::Map` (`BTreeMap`-backed) without maintaining a redundant `BTreeMap` in `py_to_json`; construct Python lists via `PyList::new`; borrow `&PyString::to_str()` and normalize trailing `'Z'` timestamps in a stack `[u8; 64]` buffer (`Cow`) in `live_cache_ttl` alongside `pyo3::intern!` in `live_cache_ttl` and `live_cache_write`.
- `rust/sharpmod-rs/src/profile_fingerprints.rs`: Introduce `Buffer::Zeroes(usize)` + stack `4096`-byte `sha256_zeroes` hashing to avoid heap-allocating zeroed mask buffers for plain arrays and `nomask` masked arrays; copy C-contiguous (`is_c_contiguous()`) `f64` arrays via `as_slice()` directly into pre-sized byte vectors while preserving C-order iteration for Fortran/strided layouts; build signature entries with fixed-size arrays and `pyo3::intern!` attribute/column names.
- `rust/sharpmod-rs/src/decoder_clean.rs`: Track `any_valid` in the single mask pass in `compute_sanitize_keep_mask` and pre-size `compute_clean_column` using exact kept element counts.
- `rust/sharpmod-rs/src/sounding_view.rs`: Iterate `PyDict::iter()` directly over `PyString` keys without intermediate `.keys()` lists or `String` allocations; return borrowed `&str` choices via `choice<'a>`; pass interned `PyString` keys with pointer short-circuiting and construct edit lists via `PyList::new`.
- `rust/sharpmod-rs/src/cache_pruning.rs`: Use `pyo3::intern!` for entry/attribute keys and borrow `&paths[index]` directly inside `PyList::new`.
- `rust/sharpmod-rs/src/cache_entries.rs`: Reuse original `PyString` objects via `to_py_string` without Rust `String` round-trips, pre-size entry/field vectors, use `PyList::new`, and intern dictionary keys via `pyo3::intern!`.

## Paired `--release` Timing Results (7 Alternating AB/BA Pairs)

| Benchmark | Baseline Median (ns) | Candidate Median (ns) | Speedup | Pair Wins |
| --- | ---: | ---: | ---: | :---: |
| `sha256_hex_x4000` (256B payload) | 7,731,100 | 1,169,000 | **6.613x** | 7/7 |
| `sounding_view_80edits_x100` | 7,154,900 | 2,673,200 | **2.677x** | 7/7 |
| `cache_entries_50_x30` | 9,300,100 | 3,832,600 | **2.427x** | 7/7 |
| `live_cache_ttl_x4000` (`Z` timestamp) | 903,600 | 379,000 | **2.384x** | 7/7 |
| `cache_pruning_200_x30` | 1,484,100 | 646,800 | **2.295x** | 7/7 |
| `profile_metric_signature_500_x100` | 5,041,200 | 2,359,100 | **2.137x** | 7/7 |
| `live_cache_digest_x250` (16 keys) | 3,489,700 | 2,535,400 | **1.376x** | 7/7 |
| `decoder_clean_2000_x1000` | 4,716,000 | 3,695,900 | **1.276x** | 6/7 |

### Raw Samples (ns)
- `sha256_hex_x4000`: base=`[7756100, 7731100, 7565600, 8211700, 7348800, 7725400, 8426800]` | new=`[1156800, 1203100, 1027900, 1216900, 1169000, 1107500, 1320500]`
- `sounding_view_80edits_x100`: base=`[7025700, 7203900, 7154900, 8228200, 6665800, 6990400, 7253700]` | new=`[2577200, 2553400, 2782300, 2673200, 2482400, 2801200, 2851500]`
- `cache_entries_50_x30`: base=`[7651200, 9855700, 9441200, 8995500, 9532900, 9300100, 7944700]` | new=`[4125200, 5691500, 3767100, 3739000, 3832600, 3920600, 3430500]`
- `live_cache_ttl_x4000`: base=`[969000, 886500, 915600, 900900, 906500, 903600, 902300]` | new=`[367300, 391300, 370700, 379700, 370600, 379000, 383500]`
- `cache_pruning_200_x30`: base=`[1627900, 1533500, 1484100, 1474400, 1466000, 1473100, 1493000]` | new=`[664100, 652800, 645800, 646800, 650300, 643300, 639800]`
- `profile_metric_signature_500_x100`: base=`[5199700, 4970400, 5515500, 4942600, 5027400, 5041200, 5095900]` | new=`[2363800, 2283400, 2365100, 2359100, 2356900, 2356800, 2391100]`
- `live_cache_digest_x250`: base=`[3615600, 3489700, 3391200, 3649800, 3621600, 3408900, 3430500]` | new=`[2674600, 2442100, 2535400, 2554500, 2427200, 2374600, 2861000]`
- `decoder_clean_2000_x1000`: base=`[5380300, 4677500, 5976300, 4293300, 4853500, 4094400, 4716000]` | new=`[4203900, 3858900, 3419500, 3429600, 3474300, 4265200, 3695900]`
