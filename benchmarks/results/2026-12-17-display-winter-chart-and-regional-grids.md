# Wave H: SharpTab display, wind layers, winter diagnostics, height charts, and HRDPS bounds

- **Environment:** Windows x86_64, `12th Gen Intel(R) Core(TM) i5-1235U`, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `--locked --release`.
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`).
- **Methodology:** Paired alternating `AB` / `BA` harness inside `cargo test --locked --release --lib -- --nocapture --test-threads=1` with `RAYON_NUM_THREADS=4`, `2` unmeasured warmup pairs followed by `7` measured pairs per benchmark, `std::hint::black_box` on inputs and outputs, and pre-timing `.to_bits()` parity assertions verifying exact IEEE-754 equivalence (including `-0.0` signed-zero additive identity and NaN preservation) between the `origin/main` baseline algorithm and the optimized implementation.

## Summary of Changes

1. **`rust/sharpmod-rs/src/parcels/display.rs`:** Reversed `logp` once and reused one scratch reversal buffer in `Display::new`; hoisted `p.log10()` across field lookups inside `mean_wind`, `humidity`, `advection`, and `mmp`; carried adjacent 100-hPa layer boundaries in `advection`; eliminated heap `Vec` allocation in `freezing_height` via single-pass zero/crossing tracking; precomputed finite `6–10 km` upper-wind vectors outside the `<= 1 km` loop in `mmp`; deferred `mean_wind(3000..12000)` evaluation until `inputs[1]` is `None`.
2. **`rust/sharpmod-rs/src/wind_layers.rs` & `rust/sharpmod-rs/src/wind_layer_bindings.rs`:** Hoisted `pressure.log10()` once per pressure query via `components_at_logp`; added `WindProfile::layers` to validate and sort requested `(bottom, top)` bounds lexicographically by `(bottom.to_bits(), sample_count)` in a single `Vec`, reusing the lower-bound interpolation and one running 1-hPa pressure-weighted prefix loop per shared `bottom` (matching `profile_wind_layers`'s 10–12 bounds without redundant passes).
3. **`rust/sharpmod-rs/src/winter.rs`, `winter/diagnostics.rs`, & `winter/precipitation.rs`:** Hoisted `t.ln()` inside liquid `vapor` and avoided duplicate `vapor(t, false)` calls for `t > 0` in `rh_and_rhi`; removed the heap `Vec` allocation in `snow_ratio`; added `fold_section_pairs` with exact `section()` coordinate validation and `-0.0_f64` sum accumulators to stream `mean`, fuse `pbl_wind` + `gust`, fuse `(0, 2000)` `mean_rh` + `mean_speed` + `max_wind` + `theta_change` (`2000 m`), fuse `dgz_wind` + `dgz_pw` per DGZ layer, stream `inversion` peak tracking, carry `a_tv` across the PBL crossing loop, and pass the single `section(0., source.z)` slice into `precipitation::phase`.
4. **`rust/sharpmod-rs/src/chart_profiles/mod.rs`:** Merged `height_grid` into one pass with pre-sized buffers; replaced unconditional per-sample binary search in `linear_sample` with a monotonic cursor + galloping/fallback search (`advance_upper`); eliminated both intermediate `Vec<(f64, f64)>` projections and knot buffers in `streamwiseness` via joint single-pass `(u, v)` sampling; reused `u` in-place in `storm_relative_wind`; replaced `sort_by` in `kelvin` with `O(N)` `select_nth_unstable_by` median selection.
5. **`rust/sharpmod-rs/src/regional_grids.rs`:** Cached the constant `hrdps_domain_bounds_tuple()` result in a `OnceLock<(f64, f64, f64, f64)>` (`40 B` static footprint on x86_64: `32 B` payload + `8 B` `Once` state/padding) so repeat domain-bounds queries avoid recomputing the 513-point perimeter projection.

## Isolated Micro-Kernels

| Benchmark | Workload | Base med (ms) | Opt med (ms) | Speedup | Time delta |
| --- | --- | ---: | ---: | ---: | ---: |
| `linear_sample + kelvin` | 120 levels, 481 samples, 400 calls | 4.990 | 1.474 | 3.38x | -70.5% |
| `Display::mmp` | 180 levels, `inputs=[None, None]`, 20 calls | 1.719 | 0.780 | 2.20x | -54.6% |
| `WindProfile::layers` | 12-layer batch, 180 levels, 40 calls | 9.810 | 6.460 | 1.52x | -34.1% |
| `WinterProfile::diagnostics` | 160 levels, 2 DGZs, 40 calls | 1.804 | 1.070 | 1.69x | -40.7% |
| `hrdps_domain_bounds_tuple` (warm cache hit vs uncached baseline) | 2,000 calls | 77.711 | 0.002 | >10,000x | -99.997% |

*Notes:* Speedup ratios in the tables above are computed from unrounded median durations prior to `{:.3}` ms display formatting. For `hrdps_domain_bounds_tuple`, the cold first call initializes the `OnceLock` with the exact same one-time 513-point perimeter calculation as the baseline; the table reports warm repeat lookups (where `~1 ns/call` vs OS timer granularity and a `0.122 ms` sample make exact multi-digit ratios noisy beyond `>10,000x`).

## End-to-End Pipelines

| Pipeline | Workload | Base med (ms) | Opt med (ms) | Speedup | Time delta |
| --- | --- | ---: | ---: | ---: | ---: |
| `Display` pipeline (`new` + thermo/lapse/advection/freeze/MMP) | 180 levels, 20 calls | 5.208 | 4.289 | 1.21x | -17.6% |
| `WinterProfile` pipeline (`new` + `diagnostics` + `snow_ratio`) | 160 levels, 40 calls | 2.926 | 2.186 | 1.34x | -25.3% |
| `chart_profiles` pipeline (`height_grid` + `srw` + `streamwiseness` + `kelvin`) | 120 levels, 200 calls | 4.051 | 2.944 | 1.38x | -27.3% |

## Raw Timed Samples (ms)

- `linear_sample + kelvin` (x400)
  - `base`: `[4.107, 5.693, 4.916, 5.268, 4.990, 4.050, 5.239]` (med `4.990`)
  - `opt`: `[1.457, 1.609, 1.779, 1.474, 1.329, 1.299, 2.110]` (med `1.474`)
- `chart_profiles e2e` (x200)
  - `base`: `[4.506, 3.577, 4.429, 4.051, 4.297, 3.730, 3.855]` (med `4.051`)
  - `opt`: `[2.564, 2.514, 3.529, 3.141, 3.584, 2.870, 2.944]` (med `2.944`)
- `Display::mmp` (x20)
  - `base`: `[1.700, 2.045, 1.958, 1.719, 1.740, 1.695, 1.693]` (med `1.719`)
  - `opt`: `[0.765, 0.946, 0.982, 0.780, 0.767, 0.747, 0.781]` (med `0.780`)
- `Display e2e` (x20)
  - `base`: `[5.208, 5.159, 4.937, 5.239, 4.944, 5.806, 6.184]` (med `5.208`)
  - `opt`: `[4.037, 4.063, 4.179, 4.705, 4.650, 5.141, 4.289]` (med `4.289`)
- `WindProfile::layers` (12 layers x40)
  - `base`: `[9.810, 10.588, 10.598, 9.759, 10.201, 7.455, 9.615]` (med `9.810`)
  - `opt`: `[6.433, 6.210, 6.460, 6.071, 6.665, 6.558, 6.597]` (med `6.460`)
- `WinterProfile::diagnostics` (x40)
  - `base`: `[1.956, 1.813, 1.799, 1.799, 2.251, 1.804, 1.804]` (med `1.804`)
  - `opt`: `[1.076, 1.036, 1.038, 1.044, 1.368, 1.070, 1.083]` (med `1.070`)
- `Winter e2e new+diag+snow` (x40)
  - `base`: `[2.950, 2.882, 2.871, 3.134, 2.982, 2.926, 2.871]` (med `2.926`)
  - `opt`: `[2.523, 2.162, 2.270, 2.280, 2.186, 2.170, 2.166]` (med `2.186`)
- `hrdps_domain_bounds_tuple` (warm cache hit vs uncached, x2000)
  - `base`: `[66.913, 64.893, 64.778, 77.711, 82.118, 85.270, 79.571]` (med `77.711`)
  - `opt`: `[0.002, 0.002, 0.003, 0.122, 0.002, 0.002, 0.003]` (med `0.002`)

## Allocation & Memory Tradeoffs

- **Heap savings:**
  - `Display::new` eliminates 5 temporary reversed `logp` `Vec<f64>` allocations per profile (and reuses one scratch value `Vec<f64>` across columns); `Display::freezing_height` eliminates a `Vec<(f64, f64)>` per call; `Display::mmp` allocates one bounded `upper_winds: Vec<(f64, f64)>` (typically a few dozen `6–10 km` levels) to replace `O(L * U)` inner interpolation work.
  - `WindProfile::layers` replaces 12 per-layer integration passes sharing `surface` / `4 km` / `ebottom` bounds with one small `entries` `Vec` (sized to `bounds.len()`).
  - `WinterProfile::snow_ratio` and `WinterProfile::diagnostics` eliminate per-call temporary `Vec<Level>` / `Vec<&Level>` heap allocations across `mean`, `pbl_wind` + `gust`, `(0, 2000)` diagnostics, DGZ wind + PW, `inversion`, and duplicate `(0, source.z)` section allocation in `precipitation::phase`.
  - `chart_profiles` eliminates two `Vec<(f64, f64)>` projections and two knot-unit temporary `Vec<f64>`s in `streamwiseness`, one output `Vec<f64>` in `storm_relative_wind`, and stable-sort merge scratch in `kelvin`.
- **Static memory:** `hrdps_domain_bounds_tuple()` adds one `OnceLock<(f64, f64, f64, f64)>` (`40` bytes statically on x86_64: `32`-byte tuple plus `Once` state/alignment padding). All other paths add zero persistent state or caches.
