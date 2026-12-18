# Benchmark: ECAPE Integration, Bunkers Inflow, and Bolton `theta_e`

Date: 2026-12-16
Branch: `perf/ecape-integration`
Base: `main` (`e898e95`)
Profile: `cargo test --locked --release --lib` (Windows x86_64, Rust 1.99.1)

## Bottlenecks Identified

1. **Duplicate RK4 Ascents & Redundant LCL Lambert-W Solves (`rust/sharpmod-rs/src/ecape/{mod,buoyancy}.rs`)**:
   - `building_blocks` ran a full 0.005-`ln(p)` RK4 parcel ascent inside `buoyancy::cape`, recomputed `lcl` immediately after `parcel_profile`, ran two identical 40-iteration Lambert-W `lcl` solves inside `lfc_el` when `trace[0] == t[0]`, and then ran a **second** identical RK4 ascent in `building_blocks` whenever `start == 0` (the common surface-rooted most-unstable parcel).
   - `buoyancy::most_unstable` also re-evaluated `theta_e(p[best], t[best], td[best])` on every candidate level instead of retaining `best_te`.
2. **RK4 Serial Latency Chain & Transcendental Overhead (`rust/sharpmod-rs/src/ecape/thermodynamics.rs`)**:
   - `moist_gradient` called `log_p.exp()` 4 times per RK4 substep, `vapor_pressure` evaluated both `.powf(...)` (`ln` + `exp`) and `.exp()`, and `moist_gradient` chained five sequential floating-point divisions across dependent RK4 stages (`k1 -> k2 -> k3 -> k4`).
   - `theta_e` (also shared by `map_diagnostics::Diagnostic::ThetaE` across 1.9M-cell map grids) evaluated `vapor_pressure(td)` twice and three separate `.powf()`/`.exp()` powers (`5 ln + 7 exp = 12` transcendentals per call).
3. **Bunkers Inflow Reversals & Stratospheric Analytic ECAPE Work (`rust/sharpmod-rs/src/ecape/{inflow,parcel}.rs`)**:
   - `inflow::storm_relative` reversed and took `.ln()` of the entire pressure/wind profile 3 separate times (`18` heap `Vec` allocations).
   - `parcel::parcel_values` constructed the full thermo + Bunkers inflow workspace even when all input parcels had `cape == 0.0`, evaluated liquid saturation and dilution into the upper stratosphere above the highest parcel EL, and scanned all height windows linearly per parcel.

## Optimizations

- **Thermodynamics & RK4 Critical Path (`thermodynamics.rs`)**:
  - Fused `vapor_pressure` into a single `ln` + `exp` with concurrent `1.0 / t` and `t.ln()` dispatch, folded `r = EPSILON * e / (p - e)` into `moist_gradient_at_p` numerator/denominator (`LV^2 * EPSILON^2 / RD`) to collapse sequential divisions per RK4 stage from 5 to 2, and stepped pressure multiplicatively within each observed pressure interval (resynchronizing `p_cur = pressure` at every observed boundary).
  - Fused `theta_e` to compute `vapor_pressure(td)` once and combine the dry-pressure, temperature-ratio, and moisture exponential terms into `4 ln + 2 exp` (`6` transcendentals vs `12`).
- **Workspace Deduplication (`mod.rs`, `buoyancy.rs`)**:
  - Cached `best_te` in `most_unstable`, precomputed `log_p` once for `lfc_el_prepared` / `crossings_logp`, deduplicated `lcl` when `trace[0] == t[0]`, and returned the unmutated `raw_trace` from `cape_and_surface_trace` when `start == 0` so `building_blocks` skips the second RK4 integration completely.
- **Zero-Reversal Inflow & EL-Bounded Analytic ECAPE (`inflow.rs`, `parcel.rs`)**:
  - Precomputed descending `logp` once up to the 6 km pressure bound in `inflow::storm_relative` with exact duplicate-pressure tie-breaking and single-pass `(u, v)` trapezoidal integration.
  - Short-circuited `parcel_values` when all parcels have zero CAPE, truncated `specific_humidity` and `dilution_profile` above the highest valid parcel EL, and binary-searched `[bottom, top]` in `ParcelEnvironment::ecape`.

## Paired Alternating `--release` Benchmarks & Equivalence

All MetPy 1.7.1 reference workspace cases (`ecape_metpy171.json`) and `map_diagnostics::Diagnostic::ThetaE` tests pass within their strict reference bounds (`max_rk4_trace_diff = 0.000e0 K`, `max_theta_e_diff = 5.116e-13 K`, bit-exact `parcel_values` and `storm_relative`):

| Workload | Baseline Median | Optimized Median | Delta | Speedup | Precision vs `main` |
| --- | ---: | ---: | ---: | ---: | --- |
| `ecape::building_blocks` (deep profile × 400) | `251.043 ms` | `92.902 ms` | `-63.0%` | `2.70×` | MetPy 1.7.1 verified |
| `thermodynamics::theta_e` (500k evals) | `47.303 ms` | `32.231 ms` | `-31.9%` | `1.47×` | `<= 5.12e-13 K` |
| `thermodynamics::parcel_profile` (RK4 × 500) | `155.369 ms` | `116.089 ms` | `-25.3%` | `1.34×` | `0.000e0 K` (exact) |
| `ecape::parcel_values` (active deep × 2,000) | `4.882 ms` | `3.575 ms` | `-26.8%` | `1.37×` | Bit-exact |
| `ecape::parcel_values` (zero-CAPE × 2,000) | `5.861 ms` | `0.111 ms` | `-98.1%` | `52.61×` | Bit-exact |
