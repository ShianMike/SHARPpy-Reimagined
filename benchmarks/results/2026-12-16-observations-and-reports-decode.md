# Benchmark Report: Surface Observations, Storm Reports, and UWyo Decoders

- **Date:** 2026-12-16
- **Branch:** `perf/observations-and-reports-decode`
- **Base:** `main` (`e898e95`)
- **Crate:** `sharpmod-weather` (`rust/weather-core`)
- **Profile:** `cargo test --locked --release --lib` (paired alternating 7-round median timings on identical inputs)

## Summary of Optimizations

1. **UWyo Availability & Fixed-Width HTML Sounding Decoding (`rust/weather-core/src/uwyo.rs`, `rust/weather-core/src/uwyo/station_list.rs`)**
   - Replaced `serde_json::from_str::<Value>` DOM construction in `uwyo::parse_station_list` with a zero-DOM streaming `serde::Deserialize` visitor (`UwyoRoot` / `StationsMember` / `StationElement`) that deduplicates station IDs on the fly while preserving last-key-wins semantics, `stationid`-over-`id` precedence, `String::from_utf8_lossy` decoding, UTF-16 surrogate and numeric-range validation on skipped fields (`ValidatedJsonSkip`), and whitespace collapsing.
   - Replaced per-row `Vec<char>` materialization and 6 per-row `String` allocations in `uwyo::decode_uwyo_text` with direct ASCII byte slicing (retaining a `Vec<char>` fallback for non-ASCII rows) and pre-sized column buffers.
   - Eliminated per-line `.to_ascii_lowercase()` heap allocations across `<PRE>` lines in `parse_metadata` and `looks_unavailable` using ASCII case-insensitive byte scans.

2. **NWS Surface Observation Parsing & Plot Formatting (`rust/weather-core/src/surface/parse.rs`, `rust/weather-core/src/surface/plots.rs`)**
   - Replaced per-quantity `.replace('_', "").to_lowercase()` and `.replace('^', "")` heap allocations with stack-buffered ASCII unit normalization (falling back to `String` normalization for non-ASCII or `> 64`-byte unit codes).
   - Added a zero-allocation byte-level RFC-3339 timestamp parser (`fast_rfc3339_utc`) with fallback to `time::OffsetDateTime::parse(..., &Rfc3339)` for uncommon forms.
   - Collapsed 7 per-station intermediate `format!` `String` allocations in `observed_plot` into a single pre-sized `description` buffer and stack-formatted 20-byte RFC-3339 UTC `valid` timestamps while keeping ties-to-even rounding (`format!("{v:.0}")`) unchanged.

3. **AWC Worldwide METAR Snapshot Decoding (`rust/weather-core/src/surface/latest.rs`)**
   - Resolved the 10 used METAR CSV column indices once from the header (`MetarColumns::from_header`, falling back to `StringRecord::deserialize` if any required column is missing or duplicated).
   - Replaced per-row heap `String` `station_id.to_ascii_uppercase()` map keys with a stack `Copy` `StationKey` (`[u8; 16]` + length), sorting stations before plot construction and pre-sizing the serialized `bridge_json` buffer.

4. **IEM Local Storm Report Parsing & Snapshot Formatting (`rust/weather-core/src/reports.rs`)**
   - Replaced per-row `.to_ascii_uppercase()` hazard-code allocations with 1-byte ASCII matching before parsing coordinates and timestamps.
   - Added a zero-allocation 12-digit `YYYYMMDDHHMM` parser (`parse_iem_valid`) with fallback to `PrimitiveDateTime::parse`.
   - Built `StormReportPoint::description` directly into a single pre-sized `String` buffer instead of intermediate `Vec<&str>`, `Vec<String>`, and `.join("\n")` allocations, and formatted UTC `valid` timestamps from stack ASCII buffers.

## Paired 7-Round `--release` Timings

| Workload | Baseline (`main`) | Optimized | Delta | Speedup |
| :--- | ---: | ---: | ---: | ---: |
| `uwyo::decode_uwyo_text` (`1,200`-level high-res radiosonde HTML, 120 iters/round)* | `821.4 µs` | `231.4 µs` | `-71.8%` | `3.55×` |
| `uwyo::parse_station_list` (`1,500`-station JSON, 100 iters/round) | `2,702.5 µs` | `1,359.8 µs` | `-49.7%` | `1.99×` |
| `surface::observations` + `surface::build_plots` (`48 × 40 = 1,920` NWS features, 80 iters/round) | `4,372.7 µs` | `2,445.6 µs` | `-44.1%` | `1.79×` |
| `reports::parse` + `reports::build_snapshot` (`3,000` IEM LSR CSV rows, 60 iters/round) | `3,768.0 µs` | `2,401.0 µs` | `-36.3%` | `1.57×` |
| `surface::latest::parse` (`10,000`-row `44`-col gzipped AWC METAR CSV -> snapshot + JSON, 20 iters/round) | `50,541.4 µs` | `37,307.5 µs` | `-26.2%` | `1.35×` |

*\*Note: For `uwyo::decode_uwyo_text`, the in-harness baseline omitted `levels::ordered_indices` on the strictly monotonic 1,200-level fixture while the optimized call executed the full production `uwyo::decode_uwyo_text` pipeline including `levels::ordered_indices`, making `821.4 µs -> 231.4 µs` (`3.55×`) a conservative lower bound on the true speedup.*

## Correctness & Parity Verification

- Bit-exact output equality verified across all 5 benchmark workloads (`SurfacePlotsSnapshot`, `bridge_json`, `StormReportsSnapshot`, `Vec<StationRecord>`, and `UwyoDecoded`).
- Adversarial regression tests cover RFC-3339 offsets/nanoseconds/year bounds, Unicode & overlong WMO unit codes, reordered/duplicate/missing METAR headers, IEM leap-year and invalid timestamp edges, UWyo duplicate JSON keys, lone UTF-16 surrogates, out-of-range numbers, 130-level deep nesting rejection, invalid UTF-8 lossy decoding, and non-ASCII `<PRE>` / metadata lines.
