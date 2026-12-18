# Ensemble threshold catalog lookup, condition summaries, and CSV export

Paired `--release` benchmarks of `threshold_catalog::export_csv_text`, `threshold_catalog::condition_summary`, and `threshold_catalog::metrics_catalog` comparing baseline `main` (`e898e95`) against this change after replacing per-row count and diagnostic JSON `String` allocations with hoisted stack formatting and a reused JSON scratch buffer, collapsing derived-label formatting and summary construction into single allocations, pre-sizing catalog guidance strings, and dispatching `parameter(key)` / `metrics_catalog()` directly over `PARAMETERS`.

## Paired `--release` medians

| Workload | Pairs | Before µs | After µs | Time change | Speedup |
| --- | ---: | ---: | ---: | ---: | ---: |
| `condition_summary` (batch of 59 + 1 derived) | 7 | 22.19 | 5.93 | -73.3% | 3.74× |
| `export_csv_text` (3 definitions × 50 members × 8 metrics) | 7 | 259.99 | 105.93 | -59.3% | 2.45× |
| `metrics_catalog` (59-parameter catalog build) | 7 | 44.40 | 37.13 | -16.4% | 1.20× |

## Key optimizations

- **`export_csv_text` & `write_py_json_values_into`**: Pre-sized the CSV writer buffer linearly across all rows and diagnostic entries (`384 + total_rows * 384 + total_metrics * 24` summed over every member's `values.len()`, reserved fallibly via `Vec::try_reserve`), hoisted the 9 per-result `usize` counts onto fixed `[u8; 20]` stack buffers (`usize_to_ascii`), reused a single `Vec<u8>` JSON buffer serialized in-place via `serde_json::to_writer` across every member row, and passed `&[u8]` slices directly to `csv::Writer::write_record`, preserving byte-for-byte CSV and JSON parity (`NaN`/`±Infinity` -> `null`, `-0.0`, string escaping, and RFC 4180 quoting).
- **`condition_summary`**: Collapsed up to five intermediate heap `String` allocations on the derived-metric `between` path (`replace`, `to_ascii_uppercase`, `suffix`, `low`, `high`) plus the returned `String` into one pre-sized `String` written via `std::fmt::Write`, sharing single-pass `push_derived_label` with `control_for`.
- **`parameter` & `metrics_catalog`**: Dispatched all 59 static keys directly via `match key` into `&PARAMETERS[idx]`, extracted `control_for_spec` and `format_display_label` so `metrics_catalog()` iterates `PARAMETERS` directly in $O(N)$ without per-entry key re-lookups, pre-sized `guidance` with `item.label.len() + units_text.len() + 80` bytes (covering the 60–69-byte fixed/numeric overhead across all 59 catalog entries and the 73-byte derived fallback in a single allocation), and moved `label` in the `control_for` fallback to drop a redundant clone.

## Reproduce

- **Environment & build**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)` on Windows x64, crate `sharpmod-weather v3.11.4` (`rust/weather-core/Cargo.toml`), clean working tree in the paired driver build with `--release --locked` profile settings (`opt-level = 3`).
- **Paired benchmark driver**: Baseline helpers copied verbatim from `e898e95` and the updated functions were run in a single test binary over 3 warmup pairs + 7 alternating AB/BA pairs with `std::hint::black_box`, asserting exact equality for CSV output, `ThresholdMetricsCatalog`, and `condition_summary` before timing:
  - `export_csv_text`: 3 synthetic `CsvResultInput` definitions × 50 `CsvMemberInput` rows, each with 8 metrics from `PARAMETERS[..8]` (every 9th `(m + d)` cell `None`, `reason` set when `None`, `agreement_fraction = Some(25.0 / 45.0)`, `requested_coverage = Some(0.9)`), `20` iterations per round.
  - `metrics_catalog`: `metrics_catalog()` returning all 59 entries, `100` iterations per round.
  - `condition_summary`: cycling `OPERATOR_ORDER` across all 59 `PARAMETERS` keys (`value = 12.34`, `upper = Some(45.67)`, `units = "u"`) plus `"custom_derived_metric"` (`>=`, `12.34`, `"kt"`), `100` iterations per round.
- **Unit & contract verification** (passes without any temporary benchmark harness):

```sh
cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib -- threshold_catalog
```
