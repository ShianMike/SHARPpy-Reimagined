# Sounding Parsing, Parcel Thermodynamics, Convective Temperature & Kinematics Optimization (`2026-12-16`)

## Summary

Optimized native sounding row parsing (`parsing.rs`), parcel/downdraft/convective-temperature thermodynamics (`parcels.rs`, `parcels/start.rs`, `parcels/convective_temperature.rs`, `parcels/maximum.rs`), and multi-layer kinematics (`kinematics.rs`) in `sharpmod-rs`:

1. **Zero-allocation sounding row parser (`parsing.rs`)**:
   - Replaced whole-input `Vec<&str>` line collection (`python_splitlines`), per-row `Vec<&str>` column splitting, per-token `Vec<char>` Unicode normalization, and `.to_ascii_lowercase()` `String` allocations in `is_canonical_header` / `explicit_nonfinite` with streaming `PythonLines<'a>`, stack-allocated `[&str; 6]` column splitting, byte-fast ASCII trimming (`is_ascii_python_whitespace` verified exhaustively against all 128 ASCII bytes), and borrowed `Cow::Borrowed` ASCII fast paths in `python_float_literal`.
2. **Parcel, effective-inflow, DCAPE, MPL, and convective-temperature optimizations (`parcels.rs`, `parcels/start.rs`, `parcels/convective_temperature.rs`, `parcels/maximum.rs`)**:
   - Shared a single `log10_pressure` pass across all `PressureSeries` constructions in `ParcelProfile::new` and `maximum_parcel_level`, replacing descending `O(N log N)` sorts with `O(N)` reversals when strictly descending (falling back to stable `sort_by` on non-monotonic or duplicate-pressure rows).
   - Added `O(1)` adjacent-bracket stepping (`upper - 1` / `upper + 1`) to `PressureSeries::log_sampler`, avoiding repeated `O(log N)` binary searches during monotonic 1-hPa scans in `most_unstable_start`, `effective_start`, `mean_theta_e`, and sub-LCL dry integration.
   - Cached constant `100 hPa` Poisson powers in `theta_e`, shared the 100-hPa layer mean across forecast and mixed-layer parcel starts (`forecast_and_mixed_layer_starts`), reused the surface parcel ascent at `index == sfc` in `effective_layer` when start bits match, and added mathematically proven `EFFECTIVE_GATE` early-abort (`CIN <= -250`) and post-500-hPa early-accept (`CAPE >= 101`, `CIN > -250`) bounds.
   - Pruned upper-tropospheric/stratospheric Wobus `theta_e` solves in `profile_dcape` above `0.99 * (lower_bound - 100 hPa)` while preserving the highest-pressure lower bracket (and any ties) outside `PressureSeries::at_log`'s endpoint snap window, eliminated duplicate `temp_series.at` lookups, and replaced downdraft `wet_lift` `.powf(ROCP)` calls with precomputed `Level::lift_to`.
   - Reused 1-hPa dry-step and moist-level endpoints plus precomputed `Level` Poisson factors in `TemperatureSearch::cape` (`convective_temperature.rs`) and `maximum_parcel_level`.
3. **Prefix-sum layer means and zero-allocation streaming SRH (`kinematics.rs`)**:
   - Precomputed `SamplePrefix` prefix sums in `LayerSamples` for `O(log S)` bit-exact pressure-weighted and unweighted layer means instead of rescanning up to 5,000 samples per layer, hoisted surface helicity lookups into `PreparedKinematics::new`, reused `BasicLayer` top wind interpolations, and streamed storm-relative helicity without per-layer `Vec<f64>` allocations.

## Equivalence Verification

- **Bit-exact output verification (`0 ULP`)**: A combined 64-bit FNV-1a bit-level fingerprint over every parsed row, every parcel diagnostic and plotting trace (`surface`, `forecast`, `most_unstable`, `mixed_layer`, `effective`), `effective_bottom_pressure`/`effective_top_pressure`, DCAPE summary and traces, `TemperatureSearch::convective_temperature`, `profile_kinematics` storm motion and 15-column layer matrix, and `BatchAnalysisExecutor::analyze` (`32 × 128`) matched identically between `origin/main` and this branch (`0x74e5b25a5535e060` == `0x74e5b25a5535e060`).
- **Adversarial regression tests**: Added unit tests verifying `is_ascii_python_whitespace` across all 128 ASCII bytes, streaming vs masked SRH in `kinematics.rs`, ungated vs gated `effective_layer` across strongly capped, shallow (`top > 500 hPa`), and duplicate-surface-pressure regimes, and full-profile vs pruned `profile_dcape` near the `500 hPa` `at_log` endpoint boundary and on unsorted/duplicate-pressure columns.

## Paired `--release` Benchmark Results (5 Interleaved Rounds, Median)

Environment: Windows x86_64, `rustc --release` (`opt-level = 3`), 5 interleaved `BEFORE -> AFTER` rounds.

| Benchmark | Before Median (`µs`) | After Median (`µs`) | Change | Speedup |
|---|---:|---:|---:|---:|
| `parse_sounding_rows_oax` (106-row real OAX text) | `230.108` | `52.988` | **`-77.0%`** | **`4.34×`** |
| `parse_sounding_rows_1000` (1,000-row CSV + whitespace + CRLF) | `1,460.731` | `346.092` | **`-76.3%`** | **`4.22×`** |
| `convective_temperature_search` (pinned sounding search) | `519.996` | `268.496` | **`-48.4%`** | **`1.94×`** |
| `profile_thermodynamics_oax` (real OAX full workspace + traces) | `1,098.172` | `631.222` | **`-42.5%`** | **`1.74×`** |
| `batch_analysis_32x128_w1` (32 × 128 box/ensemble batch, 1 worker) | `51,635.963` | `35,410.488` | **`-31.4%`** | **`1.46×`** |
| `batch_analysis_32x128_w4` (32 × 128 box/ensemble batch, 4 workers) | `18,812.450` | `12,986.650` | **`-31.0%`** | **`1.45×`** |
| `profile_convective_parcels_128` (5 parcels + effective inflow) | `1,302.711` | `917.831` | **`-29.5%`** | **`1.42×`** |
| `profile_dcape_128` (128-level downdraft CAPE + trace) | `142.608` | `105.726` | **`-25.9%`** | **`1.35×`** |
| `profile_thermodynamics_hrrr` (real HRRR full workspace + traces) | `339.825` | `253.065` | **`-25.5%`** | **`1.34×`** |
| `profile_kinematics_128` (5 layers + Bunkers + streaming SRH) | `27.656` | `26.625` (`24.113` quiet) | **`-3.7%` (`-12.8%` quiet)** | **`1.04×` (`1.15×`)** |
