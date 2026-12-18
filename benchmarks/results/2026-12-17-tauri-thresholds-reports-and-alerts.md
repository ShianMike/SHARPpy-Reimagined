# Benchmark Results — Tauri Threshold, Weather Alert, Report, Station, and Analysis DTO Validators (Wave P)

- **Date:** 2026-12-17
- **Branch:** `perf/tauri-thresholds-reports-and-alerts`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path src-tauri/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference validation logic against the optimized validators. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired `AB`/`BA` timing functions executed prior to committing and removed afterward so no ignored or extra benchmark targets remain in crate sources.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `threshold_catalog::csv_300k_validate` | `200 ×` 4,500-row threshold CSV character/newline bounds check | `1.1767 ms` | `0.0013 ms` | `905.15x` |
| `weather_alerts::validate_500_alerts` | `500` active NWS polygon alerts (`alert_time`, `api.weather.gov` URL, `HashSet` IDs) | `0.2806 ms` | `0.0648 ms` | `4.33x` |
| `analysis::validate_180_parameters` | `48 ×` 180-parameter `SoundingAnalysis` + parcel/motion tables | `0.1414 ms` | `0.0367 ms` | `3.85x` |
| `reports::validate_500_reports` | `32 ×` 500-point `StormReports` `#rrggbb` + ASCII time validation | `0.7773 ms` | `0.2489 ms` | `3.12x` |
| `thresholds::validate_32_members` | `40 ×` 32-member `ThresholdEvaluation` validate + stack dedup/tally | `0.3247 ms` | `0.1125 ms` | `2.89x` |
| `stations::validate_2500_catalog` | `16 ×` 2,500-station `StationCatalog` whitespace & UTF-8 bounds check | `1.0944 ms` | `0.6542 ms` | `1.67x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `threshold_catalog::e2e_metrics_and_csv_validate` | `48 ×` 59-metric catalog + 4,500-row threshold CSV validation | `0.5895 ms` | `0.0563 ms` | `10.47x` |
| `thresholds::e2e_eval_validate_and_serialize` | `16 ×` 32-member `ThresholdEvaluation` validate + camelCase IPC JSON | `0.5341 ms` | `0.1897 ms` | `2.82x` |
| `weather_alerts::e2e_alerts_validate_and_ipc` | `500` NWS alerts `validate()` + camelCase IPC JSON serialization | `0.8784 ms` | `0.6603 ms` | `1.33x` |
| `stations::e2e_catalog_validate_and_ipc` | 2,500-station IPC JSON deserialize + `validate()` + serialize | `1.6112 ms` | `1.5104 ms` | `1.07x` |
| `analysis::e2e_analysis_validate_and_ipc` | `16 ×` 180-parameter `SoundingAnalysis` `validate()` + JSON serialize | `0.5719 ms` | `0.5454 ms` | `1.05x` |
| `reports::e2e_reports_validate_and_ipc` | `500` `StormReports` `validate()` + camelCase IPC JSON serialization | `0.1353 ms` | `0.1342 ms` | `1.01x` |

> Note: In `reports::e2e_reports_validate_and_ipc`, camelCase `serde_json::to_vec` formatting of 500 report structs dominates wall time (`~0.13 ms`), making single-shot E2E IPC speedup `1.01x` (`5/7` pairs won by opt) even though isolated validation improves `3.12x` (`7/7` pairs). Similarly, `serde_json` framing dominates `stations::e2e_catalog_validate_and_ipc` (`1.07x` E2E vs `1.67x` validation) and `analysis::e2e_analysis_validate_and_ipc` (`1.05x` E2E vs `3.85x` validation).

## Raw 7-Sample Timings (ms)

- `stations::validate_2500_catalog`:
  - `base`: `[1.1655, 1.9157, 1.6587, 1.0944, 1.0641, 1.0604, 1.0929]`
  - `opt`: `[0.9209, 1.4695, 0.8197, 0.6542, 0.5872, 0.5899, 0.6369]`
- `stations::e2e_catalog_validate_and_ipc`:
  - `base`: `[1.9121, 1.6515, 1.4576, 1.4265, 1.4556, 2.7781, 1.6112]`
  - `opt`: `[1.5726, 1.5104, 1.4592, 1.3966, 1.4219, 2.6355, 2.0421]`
- `thresholds::validate_32_members`:
  - `base`: `[0.3285, 0.3330, 0.3088, 0.3186, 0.3290, 0.3171, 0.3247]`
  - `opt`: `[0.1089, 0.1080, 0.1185, 0.1163, 0.1147, 0.1104, 0.1125]`
- `thresholds::e2e_eval_validate_and_serialize`:
  - `base`: `[0.3109, 0.5341, 0.2939, 0.5571, 0.5695, 0.7430, 0.4912]`
  - `opt`: `[0.1702, 0.1520, 0.2095, 0.1897, 0.3474, 0.2881, 0.1621]`
- `threshold_catalog::csv_300k_validate`:
  - `base`: `[1.1881, 1.1767, 1.1363, 1.0774, 1.7368, 1.6463, 1.1356]`
  - `opt`: `[0.0012, 0.0011, 0.0013, 0.0010, 0.0025, 0.0022, 0.0013]`
- `threshold_catalog::e2e_metrics_and_csv_validate`:
  - `base`: `[0.5850, 0.5876, 0.5895, 0.5893, 0.5921, 0.6016, 0.5931]`
  - `opt`: `[0.0651, 0.0604, 0.0612, 0.0552, 0.0563, 0.0554, 0.0563]`
- `weather_alerts::validate_500_alerts`:
  - `base`: `[0.2746, 0.2806, 0.2731, 0.2763, 0.2811, 0.2878, 0.2998]`
  - `opt`: `[0.0648, 0.0643, 0.0651, 0.0645, 0.0658, 0.0643, 0.0675]`
- `weather_alerts::e2e_alerts_validate_and_ipc`:
  - `base`: `[1.3849, 1.0097, 0.8536, 0.8784, 0.7647, 0.9721, 0.7627]`
  - `opt`: `[0.8804, 0.9780, 0.6603, 0.5503, 0.6798, 0.5493, 0.6587]`
- `reports::validate_500_reports`:
  - `base`: `[0.5270, 0.4870, 0.4869, 0.9315, 1.1191, 0.8708, 0.7773]`
  - `opt`: `[0.2332, 0.2290, 0.2291, 0.3880, 0.5924, 0.6017, 0.2489]`
- `reports::e2e_reports_validate_and_ipc`:
  - `base`: `[0.1353, 0.1279, 0.2181, 0.1351, 0.2175, 0.1324, 0.2230]`
  - `opt`: `[0.1252, 0.1209, 0.1447, 0.2053, 0.1319, 0.1911, 0.1342]`
- `analysis::validate_180_parameters`:
  - `base`: `[0.1411, 0.1414, 0.1361, 0.1418, 0.1359, 0.1442, 0.1480]`
  - `opt`: `[0.0380, 0.0379, 0.0349, 0.0380, 0.0353, 0.0367, 0.0358]`
- `analysis::e2e_analysis_validate_and_ipc`:
  - `base`: `[1.2628, 1.0231, 0.5901, 0.5719, 0.5571, 0.5553, 0.5462]`
  - `opt`: `[0.9825, 0.9574, 0.5879, 0.5454, 0.5423, 0.5104, 0.5096]`

## Memory & Allocation Tradeoffs

- `stations.rs`: introduces `chars_within_fast` (and `check_text_fast` / `check_opt_text_fast`), using `str::len()` bounds (`len <= high` with `len >= 4 * low` or `low <= 1`) to bypass full UTF-8 decoding in `O(1)` when mathematically sufficient and otherwise counting UTF-8 leading bytes (`(b as i8) >= -0x40`), plus printable-ASCII first/last byte checks in `check_record` before calling `id.trim()`.
- `thresholds.rs`: removes temporary `ThresholdConditionInput` String clones in `ThresholdCondition::validate`, replaces `Vec<String>` + `BTreeSet` unique checks on 1–3 conditions and 2–32 members with stack slices, fuses `ThresholdMember::validate()` with all seven member tallies into one loop pass, and compares sorted stack-allocated condition keys (`[&str; MAX_CONDITIONS]`) against each member's `BTreeMap` keys with zero heap allocations.
- `threshold_catalog.rs`: uses `HashSet<&str>` (`seen_keys`) in `ThresholdMetrics::validate` without cloning metric key strings, pairwise checks for 1–3 `default_metrics`, and `O(1)` byte-length fast path + `as_bytes().contains(&b'\n')` on `ThresholdCsv::validate`.
- `weather_alerts.rs`: replaces `BTreeSet::new()` with pre-sized `HashSet<&str>`, validates canonical RFC 3339 timestamps via `parse_rfc3339_fast` and canonical `https://api.weather.gov/...` URLs without full URL parser allocations while falling back verbatim to `time::Rfc3339` and `tauri::Url::parse`, and bounds ring coordinates inline.
- `reports.rs` & `analysis.rs`: replace scalar-decoding `chars().count()` checks with `check_text_fast` / `check_opt_text_fast`, unrolled 7-byte `#rrggbb` validation, and `is_ascii()` byte-length checks in `time_ok`.
