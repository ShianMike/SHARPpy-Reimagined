# WMS radar capabilities XML, DWD DX ray decoding, and radar listings

Paired `--release` benchmarks of `radar_time::parse_capabilities`, `dwd_radar::decode::decode`, `dwd_radar::parse_listing`, `australian_radar::parse_listing`, and `nexrad_level2::parse_listing` after eliminating whole-document uppercase copies, cloned inheritance vectors on every XML element, repeated `time::format_description::parse_borrowed` / `Rfc3339` parsing on fixed-digit timestamps, and intermediate heap allocations during DWD DX ray decoding.

## Paired `--release` medians

| Workload | Pairs | Before µs | After µs | Time change | Speedup |
| --- | ---: | ---: | ---: | ---: | ---: |
| `dwd_radar::parse_listing` (500 HTML links) | 7 | 110.04 | 46.74 | -57.5% | 2.35× |
| `nexrad_level2::parse_listing` (300 objects, 27,717 B) | 7 | 215.88 | 97.29 | -54.9% | 2.22× |
| `radar_time::parse_capabilities` (458,636 B WMS XML) | 7 | 146.90 | 71.79 | -51.1% | 2.05× |
| `australian_radar::parse_listing` (500 mixed links) | 7 | 94.32 | 57.54 | -39.0% | 1.64× |
| `dwd_radar::decode::decode` (official `ESSEN` 360-ray DX) | 7 | 82.89 | 52.01 | -37.3% | 1.59× |

## Key optimizations

- **`radar_time::parse_capabilities`**: Replaced the full-payload `.to_ascii_uppercase().contains("<!DOCTYPE")` heap allocation and duplicate scan with single-pass `<!doctype` checks folded into the `rest.find('<')` loop (plus `invalid_or_unsafe` scanning on any early structural error return so `<!doctype` error precedence matches `origin/main`). Shared inherited layer timestamp schedules via `Option<Rc<Vec<OffsetDateTime>>>` with `Rc::try_unwrap` ownership handoff, borrowed XML tag names (`&'a str`), single-chunk borrowed text slices (`Option<&'a str>`) on `Frame` for `<Name>` and `<Dimension>`, a fast-path UTC RFC 3339 parser falling back to `Rfc3339` for non-UTC offsets or leap-second syntax, and `sort_and_dedup_scans` skipping sort when input timestamps are already strictly increasing.
- **`dwd_radar::decode::decode`**: Validated DX header timestamps directly via fixed-digit calendar checks (`parse_ascii_digits::<2>` + `utc_from_parts`), scanned `[u8; 2]` chunks with a stack-allocated `[usize; 720]` ray-offset array instead of two heap `Vec` allocations, initialized 128-gate `Vec<f32>` buffers at `-32.5_f32` so zero-runs only advance the gate cursor, and checked azimuth ordering before sorting.
- **`nexrad_level2::parse_listing`, `dwd_radar::parse_listing`, and `australian_radar::parse_listing`**: Checked `<!doctype` / `<!entity` in one `str::find('<')` scan (`has_xml_unsafe_decl`), preserved isolated `split("<Contents>")` / `split("href=\"")` entry boundaries, passed static `<Key>`/`<Size>` tag delimiters instead of per-entry `format!`, decoded fixed-format `YYYYMMDD_HHMMSS` / `YYMMDDHHMM` stamps directly via `parse_ascii_digits` + `utc_from_parts`, and pre-sized listing vectors.

## Reproduce

Compiled with `cargo` (`--release`, `--locked`, `rust/weather-core/Cargo.toml`) on Windows x64, running 3 warmup pairs + 7 alternating AB/BA pairs with `std::hint::black_box` and verifying exact output equality (including bit-exact `.to_bits()` DWD gate and angle equality against `origin/main` before timing).

```sh
cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib -- radar_time dwd_radar australian_radar nexrad_level2
```
