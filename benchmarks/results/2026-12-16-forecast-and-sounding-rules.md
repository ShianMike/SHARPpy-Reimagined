# Optimize IGRA2 selection, Open-Meteo rules, SPC outlook rules, and threshold rules

Windows x64, rustc 1.99.1, locked dependencies, `--release` profile (`lto = "thin"`, `codegen-units = 1`).
Base `e898e95` (origin/main).
These modules are independent of the preceding performance PRs.

## Summary of Changes

- **`rust/sharpmod-rs/src/igra2_selection.rs`**:
  - Genericized `resolve_station_index_core` and `ambiguous_station_message` over `S: AsRef<str>` so `igra2_resolve_station_index` borrows PyO3 `Vec<String>` inputs directly instead of collecting four `Vec<&str>` copies across the 2,800-station catalog.
  - Replaced `Vec<usize>` `.filter().collect()` allocations in WMO/ICAO/name scans with a stack-only `MatchState` (`None` / `One(usize)` / `Many(Vec<usize>)`) that allocates only on multi-match ambiguities, and tracked exact station ID matches without heap allocation on duplicates.
  - Added ASCII stack-buffer fast paths and zero-allocation `contains_ascii_case_insensitive` scanning while preserving `.to_uppercase()` / `.to_lowercase()` Unicode fallback semantics.
- **`rust/sharpmod-rs/src/openmeteo_logic.rs`**:
  - Replaced `Vec<char>` allocation in `redact_core` with a `memchr::memchr(b'=', ...)` fast reject and single-pass ASCII redaction (preserving exact `=` token continuation and non-ASCII fallback).
  - Replaced URL-splitting and hostname extraction string allocations with borrowed `Cow<str>` cleaning, `split_scheme_netloc_borrowed`, and `extract_rawhostname`.
  - Replaced the 33-allocation `sha256_hex` pipeline in `credential_scope_core` with a single-allocation stack formatter `format_scope_digest`.
  - Removed intermediate lowercase/normalization allocations in `namespaced_key_core`, `api_model_for_key_core`, `is_selectable_api_model_core`, and `hourly_variables_core` (pre-formatting each `_{level}hPa` suffix once into a `Vec<([u8; 32], u8)>` table across the five variable families).
- **`rust/sharpmod-rs/src/spc_outlook_rules.rs`**:
  - Replaced multi-pass `format_g` formatting in `feature_style_core` and `display_label_core` with `push_format_g(&mut String, f64)`, including an exact integer fast path bounded to `value.abs() <= 99_999.0` to preserve C `%.5e` formatting/rounding (e.g., `999_999.6 -> "1e+06"`).
  - Added ASCII fast paths in `cig_level_core` and `is_qualifier_label_core` (`is_sign_label_trimmed`) with exact Unicode `.to_uppercase()` fallback.
  - Pre-sized `candidates_for_core` to `MAX_CANDIDATES` (`12`), reused the `issuances` buffer across days, and stopped early once `12` candidates are collected.
- **`rust/sharpmod-rs/src/threshold_rules.rs`**:
  - Added an inline `[&str; 8]` uniqueness fast path (falling back to `HashSet` above 8 conditions) in `validate_definition_core`.
  - Replaced intermediate `outcomes: Vec<Option<bool>>` and `absent: Vec<&str>` allocations in `evaluate_member_conditions_core` with a single pass and lazy missing-reason assembly.
  - Collapsed eight separate `member_states` passes in `result_counts_reconcile_core` into a single pass writing to a fixed `[i64; 7]` tally array.

## Paired `--release` Benchmark Results

| Workload | Baseline ns | Optimized ns | Time change | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `igra2_selection::resolve_station_index_core` (2800 stations, 4 queries) | 201,470.0 | 49,945.0 | -75.2% | 4.03x |
| `openmeteo_logic::redact_core` (50 URLs) | 23,920.5 | 4,072.0 | -83.0% | 5.87x |
| `openmeteo_logic::normalise_base_url_core` (40 calls) | 35,894.5 | 9,607.0 | -73.2% | 3.74x |
| `openmeteo_logic::credential_scope_core` (50 calls) | 121,679.5 | 6,382.0 | -94.8% | 19.07x |
| `spc_outlook_rules::candidates_for_core` (20 archive/live queries) | 62,508.0 | 50,187.0 | -19.7% | 1.25x |
| `spc_outlook_rules::feature_style_core` (160 features) | 109,528.0 | 30,114.0 | -72.5% | 3.64x |
| `threshold_rules::evaluate_member_conditions_core` (200 members) | 25,638.5 | 15,971.0 | -37.7% | 1.61x |
| `threshold_rules::result_counts_reconcile_core` (100 members x 50 calls) | 39,419.0 | 23,319.0 | -40.8% | 1.69x |

All paired runs verified output equality between the baseline and optimized implementations on every warmup and timed pass. Run the regression tests in the project environment with:

```powershell
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- igra2_selection openmeteo_logic spc_outlook_rules threshold_rules
```

## Reproduction

Each paired benchmark alternated baseline-first and optimized-first execution order across 10 iterations (3 warmups followed by 7 timed passes) in a single `--release` process (`--test-threads=1`), reporting the median per-call latency in nanoseconds:

- `igra2_selection`: 20 inner iterations per pass over 2,800 synthetic stations across 4 queries (`"usm00001900"`, `"2350"`, `"kbcd"`, `"westheimer"`).
- `openmeteo_logic`: 200 inner iterations per pass over 50 URLs (`redact_core`), 40 URLs (`normalise_base_url_core`), and 50 credential calls (`credential_scope_core`).
- `spc_outlook_rules`: 100 inner iterations per pass over 20 archive/live `candidates_for_core` queries and 200 inner iterations over 160 `feature_style_core` labels (`torn`, `wind`, `cat`, `hail`, `prob`, `SIGN`, `CIG2`).
- `threshold_rules`: 200 inner iterations per pass over 200 4-condition member rows (`evaluate_member_conditions_core`) and 50 × 100-member state arrays (`result_counts_reconcile_core`).
