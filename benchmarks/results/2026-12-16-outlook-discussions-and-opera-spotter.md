# Benchmark Report: NOAA Outlook Discussions, OPERA ODIM Radar, and Spotter Placefile Decoders

- **Date:** 2026-12-16
- **Branch:** `perf/outlook-discussions-and-opera-spotter`
- **Base:** `main` (`e898e95`)
- **Crate:** `sharpmod-weather` (`rust/weather-core`)
- **Profile:** `cargo test --locked --release --lib` (paired alternating 7-round median timings on identical inputs)

## Summary of Optimizations

1. **NOAA SPC & WPC Outlook Text/HTML Discussion Decoders (`rust/weather-core/src/outlook_discussion.rs`)**
   - Replaced whole-document `.replace("\r\n", "\n").replace('\r', "\n")` copies across `unwrap_paragraphs`, `parse_spc_discussion`, `parse_wpc_qpferd`, `parse_wpc_ero_page`, and `parse_wpc_qpfhsd` with a zero-allocation `NormalizedLines` iterator that matches CRLF and standalone-CR line splitting semantics identically.
   - Replaced per-line `Vec<&str>` + `String` word joins and paragraph `Vec<String>` joins with single-pass bounded-capacity builders (`unwrap_paragraph_slice`, `unwrap_paragraph_lines`) and zero-copy `cap_text_owned` truncation.
   - Eliminated `raw.to_ascii_lowercase()` full-HTML copies and unconditional 6-pass entity `.replace(...)` chains in `extract_pre_text` via slice-copy `<...>` tag stripping (`extract_pre_text_cow`) and `'&'` presence gating, and removed per-line/per-period `to_ascii_lowercase()` / `to_ascii_uppercase()` allocations in `is_abbreviation_ending`, `day_heading`, `parse_nws_local_time`, `parse_wpc_valid_endpoint`, `looks_like_wpc_risk_headline`, and `parse_qpfhsd_day_tag`.

2. **EUMETNET OPERA ODIM HDF5 Radar Decoder & Scan Listing (`rust/weather-core/src/opera_radar/decode.rs`, `rust/weather-core/src/opera_radar.rs`)**
   - Eliminated full-sweep intermediate `Vec<f64>` allocations (up to `1440 × 4096 × 8 = 47.2 MiB` per multi-byte sweep) by streaming `u16`, `i16`, `f32`, `f64`, and partial-table `u8`/`i8` samples directly per ray (`Samples::Stream` / `decode_ray`) into each `Radial`'s `Vec<f32>` while preserving exact calibration validation precedence.
   - Replaced per-sweep `format!` + RFC 3339 timestamp string parsing (`parse_odim_datetime` and `parse_nominal_compact_utc`) with direct fixed-width ASCII digit parsing, retained resolved HDF5 candidate group handles across sweep selection, skipped redundant sorting when radials are already ordered by azimuth, eliminated per-link `Vec<&str>` path/filename allocations in `parse_scans`, and cached the bundled OPERA reflectivity `Palette` via `OnceLock`.

3. **Spotter Network Placefile Parser (`rust/weather-core/src/spotter_network/placefile.rs`)**
   - Replaced `time::format_description` runtime parsing on every `Icon:` record with a direct 23-byte `"YYYY-MM-DD HH:MM:SS UTC"` parser (`parse_spotter_timestamp`) and an ASCII integer fast path for icon coordinates (`is_finite_float_token`).
   - Deferred `motion` parsing until `End:` after `is_fresh(popup.timestamp, now)` succeeds so expired and ambiguous records skip motion parsing, and added a direct byte-level ASCII fast path in `display_name` while preserving the full UTF-16 code-unit clipping path for non-ASCII names.

## Paired 7-Round `--release` Timings

| Workload | Baseline (`main`) | Optimized | Delta | Speedup |
| :--- | ---: | ---: | ---: | ---: |
| `opera_radar::decode` (`parse_odim_datetime`, 5,000 iters/round) | `204.24 ns` | `10.56 ns` | `-94.8%` | `19.34×` |
| `outlook_discussion::extract_pre_text` + `unwrap_paragraphs` (3-day WPC QPFERD HTML `<pre>` bulletin, 500 iters/round) | `31.21 µs` | `12.11 µs` | `-61.2%` | `2.58×` |
| `opera_radar::decode` (`720 × 1,000` 16-bit `u16` ODIM reflectivity sweep decoding & calibration, 80 iters/round) | `4,292.79 µs` | `1,996.07 µs` | `-53.5%` | `2.15×` |
| `outlook_discussion::parse_spc_discussion` (8-section SPC Day 1 convective outlook bulletin, 500 iters/round) | `38.82 µs` | `19.81 µs` | `-49.0%` | `1.96×` |
| `spotter_network::placefile::parse` (`1,500`-object `gr.txt` feed with mixed fresh/expired spotters, 100 iters/round) | `1,112.80 µs` | `875.98 µs` | `-21.3%` | `1.27×` |

## Correctness & Parity Verification

- Exhaustive 1,296-combination line-splitting and paragraph-unwrapping test verifies exact parity with `s.replace("\r\n", "\n").replace('\r', "\n").lines()` across mixed LF, CR, and CRLF sequences, alongside Unicode multi-byte `cap_text` boundaries, HTML tag/entity extraction, and abbreviation-aware sentence extraction.
- Bit-exact `f32::to_bits()` parity verified across 8-bit (`u8`/`i8`) lookup-table and streamed 16/32/64-bit (`u16`, `i16`, `f32`, `f64` LE/BE) ODIM radar ray decoders, plus bundled Norwegian (`PVOL`) and Finnish (`SCAN`) HDF5 fixtures.
- Exact equivalence verified against `PrimitiveDateTime::parse` and `f64::parse` across leap years, invalid calendar dates, leap seconds (`23:59:60`), signed years, and non-finite float tokens in Spotter Network placefiles.
