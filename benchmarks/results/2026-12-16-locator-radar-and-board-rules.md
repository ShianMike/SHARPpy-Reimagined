# Locator geometry, coordinate scanning, radar rules, and board formatting

16 December 2026

## Change

- **`locator_overlay_geom.rs`**: Hoist projected bounding-box spans (`dx`, `dy`) and pre-size output rings in `project_shape_rings_core`. Replace per-step `Vec<usize>` allocations inside `search_coordinate_label` (`digit_ends`, `fraction_ends`, `space_ends`, `separator_ends`, `sign_ends`) with stack arrays / range iterators, gate start positions on ASCII digits, `+`, or `-`, and iterate ASCII inputs directly over `&[u8]` without allocating `Vec<(usize, char)>` via a shared `TextCursor` trait (with Unicode parity preserved for multi-byte inputs).
- **`locator_geometry.rs`**: Replace `ordered: Vec`, `HashSet`, and `.sort_by_key` in `enforce_overlay_exclusivity_core` with a fixed 5-slot `[Option<Option<String>>; 5]` table and `collect_slot_selections`. Add ASCII case-insensitive matching (`family_rank_ignore_case` and `"none"` check) and parse comma-delimited tokens directly into slots in `parse_overlay_spec_core`.
- **`radar_rules.rs`**: Stream `text.split_whitespace()` directly into a bounded 300-char buffer in `service_exception_text_core` instead of collecting `Vec<&str>`, joining into an intermediate `String`, and re-collecting the 300-char prefix. Precompute the reference latitude and cosine once per `site_nearest_index_core` call.
- **`board_formatting.rs`**: Write formatted fixed-precision digits and Python-rounded integers directly into pre-sized output buffers (`push_fixed_digits`, `push_py_fixed`, `push_py_round_int`) across `py_fixed`, `py_round_int_str`, `dirspd_text`, `format_temp_core`, and `format_pwat_core`, and add an ASCII fast path in `normalise_unit_core`.

## Paired measurements

| Workload | Baseline | Optimised | Change | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `locator_overlay_geom::strip_coordinate_label_core` (60 labels) | 67,833.0 ns | 4,031.0 ns | −94.1% | 16.83x |
| `locator_geometry::parse_overlay_spec_core` (50 specs) | 31,635.6 ns | 8,994.6 ns | −71.6% | 3.52x |
| `board_formatting::format_temp_core` + `format_pwat_core` (200 values) | 33,073.0 ns | 12,452.0 ns | −62.3% | 2.66x |
| `radar_rules::service_exception_text_core` (20 calls) | 19,088.6 ns | 9,651.2 ns | −49.4% | 1.98x |
| `radar_rules::site_nearest_index_core` (180 sites × 20 calls) | 43,924.5 ns | 43,858.0 ns | −0.2% | 1.00x |

The 5 paired `--release` measurements above were captured prior to post-benchmark Clippy/review cleanups (`RangeInclusive` -> `Range` and `.next()` in `locator_overlay_geom.rs`, exact `valid_rings` pre-sizing in `project_shape_rings_core`, named compile-time rank constants in `locator_geometry.rs`, and `MAX_EXCEPTION_CHARS` predicate ordering in `radar_rules.rs`), none of which alter output values or add allocations. `enforce_overlay_exclusivity_core` is exercised directly inside the `parse_overlay_spec_core` workload, while `project_shape_rings_core`, `dirspd_text`, and `normalise_unit_core` are verified by unit tests without standalone table rows. `site_nearest_index_core` remained at parity (`−0.2%`) because per-site trigonometric calls dominate runtime relative to hoisting the query cosine once per query.

## Checks

- Added permanent unit tests in all four modules covering empty/`"  NoNe  "`/non-ASCII (`\u{212a}`)/late-unknown overlay specs, non-ASCII word boundaries and multi-ring projection in `locator_overlay_geom.rs`, exact 300-char ASCII/UTF-8 whitespace limits in `radar_rules.rs`, and non-finite/`-0.0`/`-0.4`/non-ASCII unit normalisation edge cases in `board_formatting.rs`.
- `cargo fmt --manifest-path rust/sharpmod-rs/Cargo.toml --all` passed.
- `cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- locator_overlay_geom locator_geometry radar_rules board_formatting` passed all 61 unit tests (`0` failed, `0` ignored, `1,019` filtered out).
- `cargo clippy --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- -D warnings -A clippy::useless-conversion` and `cargo clippy --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib --tests -- -D warnings -A clippy::useless-conversion -A clippy::chunks-exact-to-as-chunks` both exited `0` with `0` warnings.

## Reproduction

Baseline functions derived from `origin/main` at `e898e95` were paired in-process against the optimised implementations with `rustc 1.99.1 (58cf8f9c3 2026-10-13)` on Windows x64 (`--release`, LTO `thin`, locked dependencies). Each harness ran 3 warmup pairs followed by 7 measured pairs with alternating call order per pair, `std::hint::black_box` on inputs and outputs, equality assertions per pair, and `Instant` timing reporting the median of the 7 measured pairs:

- `locator_overlay_geom::strip_coordinate_label_core`: 60 coordinate labels across 6 bearing, comma, and non-matching strings × 10.
- `locator_geometry::parse_overlay_spec_core`: 50 overlay specs across 5 combinable, exclusive, `NONE`, and unmet-prerequisite specs × 10 (exercising `enforce_overlay_exclusivity_core`).
- `board_formatting::format_temp_core` + `format_pwat_core`: 200 alternating `format_temp_core(Some(v), true)` and `format_pwat_core(Some(v), false)` calls for `v = -40.5 + 0.725 * i`.
- `radar_rules::service_exception_text_core`: 20 `ServiceExceptionReport` XML scans at `max_scan_bytes = 4096`.
- `radar_rules::site_nearest_index_core`: 20 nearest-site queries across 180 synthetic radar sites within `460.0` km.

```powershell
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- locator_overlay_geom locator_geometry radar_rules board_formatting
```
