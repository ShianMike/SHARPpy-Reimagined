# Benchmark Report: RRFS GRIB2 `.idx`, ECMWF `.index` JSONL, and IGRA v2 Parsers

- **Date:** 2026-12-16
- **Branch:** `perf/model-inventories-and-igra`
- **Base:** `main` (`e898e95`)
- **Crate:** `sharpmod-rs` (`rust/sharpmod-rs`)
- **Profile:** `cargo test --locked --release --lib` (paired alternating 7-round median timings on identical inputs)

## Summary of Optimizations

1. **RRFS / NOAA GRIB2 `.idx` Parsing & Known-Pattern Matching (`rust/sharpmod-rs/src/rrfs_nomads/idx.rs`)**
   - Single-pass `line.split(':')` borrowing `&str` slices during parsing and sorting (`rows.sort_unstable()`), deferring `String` materialization until range validation succeeds and eliminating intermediate `BTreeSet<u64>`, `Vec<u64>`, and `BTreeMap<u64, u64>` structures via contiguous sorted run scanning.
   - Replaced per-line `format!(":{var}:{level}:")` heap allocations (`8` allocations per non-matching line) in surface-pair matching with compile-time static `&str` token slices (`NOAA_SURFACE_TOKENS`, `CFS_SURFACE_TOKENS`) guarded by fast `"surface:"` / `" above ground:"` prechecks.
   - Accelerated `line_matches_mb_vars` using `memchr::memchr_iter(b':', ...)` and `\d+(?:\.\d+)? mb:` suffix gating before variable-name matching, retaining the general fallback when any variable name contains `:`.

2. **ECMWF Open Data `.index` JSON-Lines Parsing (`rust/sharpmod-rs/src/ecmwf_inventory.rs`)**
   - Streamed ASCII LF/CRLF `.index` payloads via `text.lines()` without allocating an upfront `Vec<&str>` from `python_splitlines` (retaining `python_splitlines` fallback for non-ASCII / Unicode line boundaries).
   - Replaced per-line `serde_json::from_str::<Value>` DOM construction with a zero-DOM borrowed `serde::Deserialize` visitor (`RawInventoryRecord<'a>`) using `Cow<'a, str>`, lazy `IntField<'a>` conversion, last-key-wins semantics, and `ValidatedJsonSkip` validation on unused fields so unsupported `levtype`/`param` lines allocate zero heap memory.

3. **IGRA v2 Station Archive Header & Windowed Sounding Decoding (`rust/sharpmod-rs/src/igra.rs`)**
   - Eliminated `Box<dyn Iterator>` dynamic dispatch and 11-per-header / 9-per-level repeated `line.is_ascii()` full-line scans by passing `ascii: bool` into `header_with_ascii` and `level_with_ascii`, paired with a zero-allocation `fast_ascii_i64` integer fast path (falling back to `python_float_literal` for underscores and Unicode digits).
   - Replaced full-archive O(N) scanning and line-by-line `lines.nth(index)` traversal in `sounding_rows` with a prefix-bounded `memchr_iter(b'\n', ...)` window (`try_ascii_window`) that validates and slices only through `index + 1 + count` lines (falling back to `python_splitlines` whenever non-ASCII or legacy separators appear).

## Paired 7-Round `--release` Timings

| Workload | Baseline (`main`) | Optimized | Delta | Speedup |
| :--- | ---: | ---: | ---: | ---: |
| `igra::sounding_rows` (120-level sounding `#100` in 1,000-sounding / 121k-line archive, 200 iters/round) | `691.7 µs` | `118.7 µs` | `-82.8%` | `5.82×` |
| `rrfs_nomads::idx::parse_idx_rows` + `match_known_search` (`1,500`-record `.idx`, 120 iters/round) | `2,159.6 µs` | `454.6 µs` | `-79.0%` | `4.75×` |
| `ecmwf_inventory::parse_inventory` (`1,200`-line ECMWF `.index` JSONL, 100 iters/round) | `2,111.2 µs` | `954.6 µs` | `-54.8%` | `2.21×` |
| `igra::headers` (`1,000` soundings across `121,000` lines / `6.7 MiB`, 40 iters/round) | `2,267.0 µs` | `1,416.1 µs` | `-37.5%` | `1.60×` |

## Correctness & Parity Verification

- Exact output equality verified across all 4 workloads (`Vec<IdxRecordRow>`, matched record indices, `Vec<InventoryRow>`, `Vec<Header>`, and `SoundingRows` columns/counts).
- Regression tests cover out-of-order `.idx` offsets, fractional millibar levels (`0.5 mb`), escaped-colon variable names (`A:B`), ECMWF Unicode digits/line separators, duplicate JSON keys, lone UTF-16 surrogates, out-of-range floats, 130-level deep nesting rejection, and IGRA non-standard line separators both inside and after the target sounding window.
