# Model planning, domain geometry, render cache keys, and bridge validation

16 December 2026

## Change

- **`model_planning.rs`**: Replace `HashSet<String>` and per-item case conversions in `choose_noaa_fields_from_names`, `choose_ifs_fields_from_names`, `supports_noaa_surface_merge_names`, and `supports_ifs_surface_merge_names` with `u16` bitmasks and ASCII length-bucketed matching (preserving `.to_uppercase()` / `.to_lowercase()` for non-ASCII inputs). Replace per-field `escape_regex_literal`, `Vec<String>`, and `.join("|")` in `build_noaa_search_str` / `build_ifs_search_str` with direct buffer writes (`push_escaped_cased`). Replace `BTreeMap<i64, i64>` in `collapse_and_plan` with linear scans on strictly sorted valid spans, in-place sorting of the parsed rows otherwise, and an in-place merge of allowed gaps. Skip the gap merge when `exact.len() <= 1`, `max_gap <= 0`, or `overhead_limit == 0`.
- **`model_domain_rules.rs`**: Introduce a stack-allocated `longitude_segments_array` helper (`([(f64, f64); 2], usize)`) used directly by `domain_rect_intersects_core`, `domain_rect_contains_core`, `outline_sample_points_core`, and `outline_vertex_in_bounds_core` (with an early return on empty outlines and exact `seg_len * 9` pre-sizing for samples).
- **`render_and_cache_rules.rs`**: Skip `replace('_', "")` in `parse_python_float` when no underscore is present, match ASCII PNG mode names on a 21-byte stack buffer in `normalise_png_mode_core`, avoid extra string allocations in `canonical_key_parts_core`, and write directory prefixes directly into a single pre-sized buffer via `push_alnum_underscore` in `directory_prefix_core`.
- **`profile_and_progress_rules.rs`**: Validate progress IDs in one pass over UTF-8 bytes in `validate_progress_id_core`, use a zero-allocation `<= 32`-key fast path and borrowed `&str` error assembly (`push_py_list_repr` / `push_py_str_repr`) in `param_keys_core`, and accumulate integers directly over bytes in `sfc_index_from_string` (allocating only when an overflowing input contains underscores).

## Original paired measurements before review

| Workload | Baseline | Optimised | Change | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `model_planning::field_selection_and_merge` (80 NOAA + 80 IFS) | 11,358.7 ns | 1,665.7 ns | −85.3% | 6.82x |
| `model_planning::collapse_and_plan_sorted` (120 spans) | 2,616.0 ns | 517.0 ns | −80.2% | 5.06x |
| `model_planning::collapse_and_plan_unsorted` (120 spans) | 1,520.5 ns | 1,282.8 ns | −15.6% | 1.19x |
| `model_domain_rules::domains_and_outlines` (64 pairs) | 21,033.2 ns | 4,717.0 ns | −77.6% | 4.46x |
| `render_and_cache_rules::bounded_float_and_png_mode` (60 calls) | 11,070.5 ns | 5,525.0 ns | −50.1% | 2.00x |
| `render_and_cache_rules::cache_keys_and_dir_prefix` (60 calls) | 23,323.2 ns | 9,883.8 ns | −57.6% | 2.36x |
| `profile_and_progress_rules::param_keys_core` (60 calls) | 25,071.0 ns | 5,965.2 ns | −76.2% | 4.20x |
| `profile_and_progress_rules::id_and_sfc_index` (80 inputs) | 4,797.0 ns | 4,088.8 ns | −14.8% | 1.17x |

The paired `--release` measurements above were recorded prior to post-benchmark review cleanups (`str::to_lowercase` / `str::to_uppercase` on the non-ASCII branch of `push_escaped_cased`, moving `exact.len() <= 1 || max_gap <= 0` ahead of `exact_bytes` in `collapse_and_plan`, and deduplicating the unknown-mode error return in `normalise_png_mode_core`), none of which alter output values or hot-path allocations.

## Review measurements on 17 December 2026

The original table predates the review changes. These follow-up measurements compare the submitted range planner at `d89872b` with the revised planner. They measure the Rust function alone, excluding inventory parsing, networking and decoding.

| Rows | Before (ns) | After (ns) | Time saved |
| --- | ---: | ---: | ---: |
| 120 sorted | 606 | 514 | 15.2% |
| 120 reversed | 811 | 656 | 19.1% |
| 8,192 identical | 19,205 | 16,351 | 14.9% |
| 8,192 reversed disjoint | 43,716 | 34,495 | 21.1% |

For each input, generate inclusive pairs `(i * step, i * step + 999)` from zero using steps 1,050, 1,050, 0 and 50,000 respectively. Reverse the second and fourth lists. Use a 20,000-byte gap limit and a 0.25 overhead ratio. Prepare a fresh mutable batch before timing each path so every reversed input starts reversed. The original function takes the same rows by shared reference.

The paired Rust harness used `rustc 1.99.1 --edition 2021 -O` on Windows x64, alternating order and passing inputs and results through `black_box`. Each run used three warmup pairs then nine timed pairs of 10,000 calls for short inputs or 200 calls for long inputs. The table gives the median of three run medians in nanoseconds per call.

The revised planner reuses the parsed rows and coalesced spans. For 8,192 reversed disjoint ranges this removes two temporary buffers of 131,072 bytes each on x64. This is a count of allocation sizes, not a peak memory measurement. A separate comparison of 20,000 generated cases against `d89872b` found identical returned spans and errors, including duplicate starts, malformed ends and non-finite overhead ratios.

Validation also covers the shared cumulative gap budget, escaped backslashes and control characters on both bridge key lookup paths and in PNG errors, and the signed 64-bit lower bound. The surface-index validator still rejects negative indices.

## Checks

- Added permanent unit tests in all four modules covering Unicode long-s field folding (`\u{017f}pfh`, `pre\u{017f}`, `ab\u{017f}v`), `supports_ifs_surface_merge_names` and IFS missing-field ordering, Greek `Final_Sigma` (`\u{039f}\u{03a3}` -> `\u{03bf}\u{03c2}`) regex escaping, sorted vs unsorted/duplicate-start span coalescing, antimeridian and `NaN` domain clamping, underscore and whitespace PNG/float edge cases (`Some("   ")`, `\u{00a0}HI_RES\u{00a0}`), negative `fxx` prefixes, `64`/`65`-byte progress IDs, `> 32`-key `param_keys_core` escaping, and `i64::MIN` magnitude / underscored 400-digit surface index parsing.
- Verified locally with `cargo fmt`, `cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- model_planning model_domain_rules render_and_cache_rules profile_and_progress_rules`, and dual `cargo clippy` (`--lib` and `--lib --tests` with `-D warnings`).

## Reproduction

Baseline implementations derived from `origin/main` at `e898e95` were paired in-process against the optimised functions with `rustc 1.99.1 (58cf8f9c3 2026-10-13)` on Windows x64 (`--release`, LTO `thin`, locked dependencies). Each harness ran 3 warmup pairs followed by 7 measured pairs with alternating call order per pair, `std::hint::black_box` on inputs and outputs, equality assertions per pair, and `Instant` timing reporting the median of the 7 measured pairs:

- `model_planning::field_selection_and_merge`: mixed-case required/optional fields plus 70 extra `VAR_*` names per NOAA and IFS inventory, exercising `choose_*_fields_from_names`, `supports_*_surface_merge_names`, and `build_*_search_str`.
- `model_planning::collapse_and_plan_sorted` / `collapse_and_plan_unsorted`: 120 sorted disjoint byte spans and 120 reversed/overlapping duplicate-start spans (`max_gap = 20_000`, `max_overhead_ratio = 0.25`).
- `model_domain_rules::domains_and_outlines`: 4 model boxes × 16 query boxes (normal and antimeridian-crossing) across `domain_rect_intersects_core`, `domain_rect_contains_core`, `outline_sample_points_core`, and `outline_vertex_in_bounds_core` (36-vertex perimeter).
- `render_and_cache_rules::bounded_float_and_png_mode`: 6 paired (float, PNG mode) inputs repeated × 10 (60 paired calls) across `bounded_float_core` and `normalise_png_mode_core`.
- `render_and_cache_rules::cache_keys_and_dir_prefix`: 6 model/member/spatial triples repeated × 10 across `canonical_key_parts_core` and `directory_prefix_core`.
- `profile_and_progress_rules::param_keys_core`: 50 valid and 10 invalid (`missing` + `extra`) calls to `param_keys_core`.
- `profile_and_progress_rules::id_and_sfc_index`: 8 string inputs repeated × 10 across `validate_progress_id_core` and `sfc_index_from_string`.

```powershell
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- model_planning model_domain_rules render_and_cache_rules profile_and_progress_rules
```
