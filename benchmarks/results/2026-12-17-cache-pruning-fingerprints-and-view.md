# Wave V Performance Benchmark — Cache Pruning, Fingerprints, Sounding View & Decoder Clean

- **Branch:** `perf/cache-pruning-fingerprints-and-view`
- **Base:** `e898e9560bbdb97a6bf94d10964e04495029618a`
- **Profile:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- --nocapture --test-threads=1` (`2` warmups + `7` alternating `AB`/`BA` pairs per workload, median comparison)

## Summary of Changes
- `rust/sharpmod-rs/src/bridge_cache_bindings.rs`: Replace per-byte `format!("{b:02x}")` loops in `encode_hex_lower` (`sha256_hex` and `random_hex8`) with a fixed lowercase nibble lookup table; pre-size `Map`/`Vec`, reuse `PyString::to_str`, and skip intermediate `BTreeMap` allocation when `!sort_keys` in `py_to_json`; construct Python lists via `PyList::new`; avoid unconditional `.replace('Z', "+00:00")` String allocation via `Cow` and apply `pyo3::intern!` in `live_cache_ttl` and `live_cache_write`.
- `rust/sharpmod-rs/src/profile_fingerprints.rs`: Introduce `Buffer::Zeroes(usize)` + stack `4096`-byte `sha256_zeroes` hashing to avoid heap-allocating zeroed mask buffers for plain arrays and `nomask` masked arrays; copy contiguous `f64` arrays via `as_slice()` directly into pre-sized byte vectors; build signature entries with fixed-size arrays and `pyo3::intern!` attribute/column names.
- `rust/sharpmod-rs/src/decoder_clean.rs`: Track `any_valid` in the single mask pass in `compute_sanitize_keep_mask` and pre-size `compute_clean_column` using exact kept element counts.
- `rust/sharpmod-rs/src/sounding_view.rs`: Iterate `PyDict::iter()` directly over `PyString` keys without intermediate `.keys()` lists or `String` allocations; return `&'static str` from `choice`; pass interned `PyString` keys and construct edit lists via `PyList::new`.
- `rust/sharpmod-rs/src/cache_pruning.rs`: Use `pyo3::intern!` for entry/attribute keys and borrow `&paths[index]` directly inside `PyList::new`.
- `rust/sharpmod-rs/src/cache_entries.rs`: Reuse original `PyString` objects via `to_py_string` without Rust `String` round-trips, pre-size entry/field vectors, use `PyList::new`, and intern dictionary keys via `pyo3::intern!`.

## Paired `--release` Timing Results (7 Alternating AB/BA Pairs)

| Benchmark | Baseline Median (ns) | Candidate Median (ns) | Speedup | Pair Wins |
| --- | ---: | ---: | ---: | :---: |
| `sha256_hex_x4000` (256B payload) | 7,731,100 | 1,169,000 | **6.613x** | 7/7 |
| `sounding_view_80edits_x100` | 7,154,900 | 2,673,200 | **2.677x** | 7/7 |
| `cache_entries_50_x30` | 9,300,100 | 3,832,600 | **2.427x** | 7/7 |
| `cache_pruning_200_x30` | 1,484,100 | 646,800 | **2.295x** | 7/7 |
| `profile_metric_signature_500_x100` | 5,887,800 | 2,635,900 | **2.234x** | 7/7 |
| `decoder_clean_2000_x1000` | 4,716,000 | 3,695,900 | **1.276x** | 6/7 |
| `live_cache_digest_x250` (16 keys) | 3,984,700 | 3,275,000 | **1.217x** | 7/7 |
| `live_cache_ttl_x4000` (`Z` timestamp) | 2,195,500 | 1,818,900 | **1.207x** | 4/7 |

### Raw Samples (ns)
- `sha256_hex_x4000`: base=`[7756100, 7731100, 7565600, 8211700, 7348800, 7725400, 8426800]` | new=`[1156800, 1203100, 1027900, 1216900, 1169000, 1107500, 1320500]`
- `sounding_view_80edits_x100`: base=`[7025700, 7203900, 7154900, 8228200, 6665800, 6990400, 7253700]` | new=`[2577200, 2553400, 2782300, 2673200, 2482400, 2801200, 2851500]`
- `cache_entries_50_x30`: base=`[7651200, 9855700, 9441200, 8995500, 9532900, 9300100, 7944700]` | new=`[4125200, 5691500, 3767100, 3739000, 3832600, 3920600, 3430500]`
- `cache_pruning_200_x30`: base=`[1627900, 1533500, 1484100, 1474400, 1466000, 1473100, 1493000]` | new=`[664100, 652800, 645800, 646800, 650300, 643300, 639800]`
- `profile_metric_signature_500_x100`: base=`[7320100, 5887800, 6614800, 6536500, 5393800, 5010600, 5234200]` | new=`[2659200, 2709400, 2635900, 2651900, 2301300, 2274900, 2312300]`
- `decoder_clean_2000_x1000`: base=`[5380300, 4677500, 5976300, 4293300, 4853500, 4094400, 4716000]` | new=`[4203900, 3858900, 3419500, 3429600, 3474300, 4265200, 3695900]`
- `live_cache_digest_x250`: base=`[4121900, 3896700, 3566000, 5421000, 3984700, 3870600, 4891900]` | new=`[3275000, 3805200, 3083500, 3021500, 3318500, 3216800, 3340700]`
- `live_cache_ttl_x4000`: base=`[2921000, 2237800, 2110800, 2195500, 1848700, 3579800, 2148000]` | new=`[1818900, 1815800, 2779000, 3490700, 2000700, 1709800, 1764900]`
