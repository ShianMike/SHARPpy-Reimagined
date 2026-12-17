# Map overlay rules, label decluttering, luminance, and hit-testing

Paired `--release` benchmarks of `map_geography`, `surface_overlay_rules`, `storm_report_rules`, and `overlay_hit_testing` comparing baseline `main` (`e898e95`) against this branch after eliminating per-candidate clones/hash maps/powf/regex-style character allocations and introducing bounded spatial grids and single-buffer formatting.

## Paired `--release` medians

| Workload | Pairs | Before µs | After µs | Time change | Speedup |
| --- | ---: | ---: | ---: | ---: | ---: |
| `storm_report_rules::layer_shape_matches_core` (250 checks) | 7 | 25.40 | 1.23 | -95.1% | 20.58× |
| `surface_overlay_rules::declutter_indices_core` (1200 stations, cap=200) | 7 | 98.53 | 6.73 | -93.2% | 14.63× |
| `overlay_hit_testing::needs_town_name_core` (100 labels) | 7 | 43.68 | 4.65 | -89.4% | 9.39× |
| `overlay_hit_testing::format_description_core` (100 calls) | 7 | 33.63 | 5.05 | -85.0% | 6.66× |
| `storm_report_rules::cache_key_core` (50 URLs) | 7 | 48.69 | 7.86 | -83.9% | 6.20× |
| `surface_overlay_rules::format_observation_text_core` (100 descriptions) | 7 | 126.28 | 20.50 | -83.8% | 6.16× |
| `overlay_hit_testing::is_us_address_core` (200 checks) | 7 | 8.02 | 1.45 | -81.9% | 5.54× |
| `storm_report_rules::build_url_core` (20 dated/live boxed URLs) | 7 | 73.26 | 15.89 | -78.3% | 4.61× |
| `map_geography::declutter_core` (1000 candidates, viewport cap=200) | 7 | 587.11 | 135.98 | -76.8% | 4.32× |
| `map_geography::luminance_core` (256 colors) | 7 | 10.99 | 2.55 | -76.8% | 4.31× |
| `storm_report_rules::marker_ring_core` (100 rings) | 7 | 17.13 | 5.43 | -68.3% | 3.16× |
| `map_geography::declutter_core` (400 candidates, viewport cap=40) | 7 | 105.73 | 38.55 | -63.5% | 2.74× |
| `map_geography::declutter_core` (400 candidates, no viewport cap=40) | 7 | 65.18 | 25.55 | -60.8% | 2.55× |
| `storm_report_rules::normalise_filter_core` (160 calls) | 7 | 14.96 | 6.67 | -55.4% | 2.24× |
| `surface_overlay_rules::format_subtitle_core` (100 subtitles) | 7 | 36.10 | 16.76 | -53.6% | 2.15× |

## Key optimizations

- **`map_geography`**: Replaced per-tier `BTreeSet` + cloned `Candidate` vectors + `HashMap<(i64, i64), Vec<Candidate>>` in `declutter_core`, `push_spread_with_viewport`, and `push_spread_without_viewport` with in-place index permutation, contiguous checkerboard cell runs in reused scratch buffers, and zero-clone `std::mem::take` output construction; added an IEEE-754 bit-exact axis-distance prefilter (`within_min_distance`) and bounded 2D spatial grid (`PlacedGrid`); replaced three per-call `powf(2.4)` calls in `luminance_core` with a 256-entry `LazyLock` sRGB-to-linear table (`SRGB_LINEAR_LUT`); removed the intermediate `to_lowercase` allocation in `normalise_label_density_core`; and fast-pathed PyO3 `PyTuple` / `PyList` extraction.
- **`surface_overlay_rules`**: Hoisted viewport spans in `declutter_indices_core`, pre-sized `occupied` and `kept`, added an exact axis-distance prefilter plus bounded 2D grid (`DeclutterGrid`, falling back linearly for overflow/out-of-bounds seeded points), and replaced multi-allocation `format!` chains in `format_observation_text_core` and `format_subtitle_core` with single pre-sized `String` buffers. (A `LazyLock` change tested for `station_ring_core` regressed by +4.5% in `--release` and was reverted.)
- **`storm_report_rules`**: Precomputed the 16-vertex unit circle (`MARKER_UNIT_CIRCLE`) for `marker_ring_core`, eliminated `.to_lowercase()` allocations in `normalise_filter_core` and `layer_shape_matches_core` via exact ASCII byte helpers, wrote `build_url_core` directly into one pre-sized buffer without `Vec<(String, String)>` or per-parameter `quote_plus`, and encoded `cache_key_core`'s 16-byte SHA-256 prefix on the stack.
- **`overlay_hit_testing`**: Added a stack-buffered zero-allocation ASCII fast path with digit prefiltering in `needs_town_name_core` and `coordinate_label_matches` (retaining the full Unicode `Vec<char>` + `.to_lowercase()` fallback for non-ASCII strings), collapsed `format_description_core` into a single pre-sized `String`, removed `.to_lowercase()` heap allocations in `is_us_address_core` and ASCII `from_address_fields_core`, and switched `marker_hits_select_core` to `sort_unstable`.

## Reproduce

- **Environment & build**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)` on Windows x64, crate `sharpmod-rs v3.11.4` (`rust/sharpmod-rs/Cargo.toml`), `[profile.release]` (`codegen-units = 1`, `lto = "thin"`).
- **Paired benchmark driver**: Baseline helpers copied verbatim from `e898e95` and the updated functions were run inside one binary over 3 warmup pairs + 7 alternating AB/BA pairs with `std::hint::black_box`, asserting exact equality (`.to_bits()` for `f64`) before timing.
- **Unit verification** (passes without any temporary benchmark harness):

```sh
cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- map_geography surface_overlay_rules storm_report_rules overlay_hit_testing
```
