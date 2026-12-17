# Benchmark Results — Model Companions, GREFS, and NSSL MPAS Catalogue Plans (Wave U)

- **Date:** 2026-12-17
- **Branch:** `perf/model-companions-and-map-field-plans`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic inputs using `std::hint::black_box`, comparing `e898e956` reference logic against the optimized Wave U implementations. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired timing function stripped cleanly prior to committing.

## Results Summary (Descending Speedup)

| Benchmark | Workload | Base Median | Opt Median | Speedup | Pair Wins |
| --- | --- | ---: | ---: | ---: | ---: |
| `model_companion::companion_blob_read_8mb` | Read an 8 MiB companion GRIB file into memory (`Vec::new()` vs `metadata().len()` pre-sized allocation) | `15.1213 ms` | `4.6544 ms` | `3.25x` | `7/7` |
| `model_map_fields::nssl_mpas_catalogue_x10` | Build the NSSL MPAS product catalogue 10 times (`&str` extraction + `pyo3::intern!` keys) | `5.4573 ms` | `3.0515 ms` | `1.79x` | `7/7` |
| `model_map_fields::grefs_catalogue_x20` | Build the 6-product GREFS catalogue 20 times (shared static `PyTuple` ticks/stops + `pyo3::intern!` keys) | `1.0647 ms` | `0.8845 ms` | `1.20x` | `6/7` |

> Note: Candidate edits in `model_map_fields/{plan,acquire,inventory}.rs` measured `0.97x` (`plan_qpf24h_x8` — `base_med=38.4208 ms`, `opt_med=39.5076 ms`, dominated by HTTP inventory loopback requests) during the same paired `--release` run (`< 1.05x`), and were reverted to `e898e956` before committing.

## Raw 7-Sample Timings (ms)

- `model_companion::companion_blob_read_8mb`:
  - `base`: `[14.5858, 18.2549, 21.6248, 14.0911, 17.2642, 15.1213, 12.8547]`
  - `opt`: `[5.5975, 4.5285, 5.0960, 4.6544, 13.7398, 4.4497, 4.0275]`
- `model_map_fields::nssl_mpas_catalogue_x10`:
  - `base`: `[3.2806, 3.7946, 3.3099, 6.8958, 5.4573, 5.9706, 7.2235]`
  - `opt`: `[2.5236, 2.4849, 3.2434, 3.0515, 2.7722, 5.8789, 5.9699]`
- `model_map_fields::grefs_catalogue_x20`:
  - `base`: `[1.4276, 1.0634, 1.0647, 1.0199, 1.0510, 1.8595, 1.5588]`
  - `opt`: `[0.9286, 0.8306, 0.8250, 0.8845, 0.8309, 2.0009, 1.1622]`

## Memory & Allocation Tradeoffs

- `model_companion.rs`: Reads `File::metadata().len()` to reject files larger than `MAX_BYTES` (32 MiB) before reading and pre-allocates `Vec::with_capacity((meta_len as usize).saturating_add(1))` in a single allocation, passes `&directory` directly via `directory.as_ref()` instead of cloning `PathBuf` into Python tuple construction, and uses `pyo3::intern!` for hot attribute/kwarg strings.
- `model_map_fields/nssl_mpas.rs`: Computes `Schedule::limits` as a fixed stack `[u32; 24]` array without scanning `cycles.contains(&hour)` 24 times per call, builds `PyList` ranges directly without intermediate `Vec<_>` allocations in `nssl_mpas_forecast_models`, extracts `&str` directly when filtering/modifying HRRR templates in `catalogue`, and interns all PyO3 attribute/dictionary keys.
- `model_map_fields/grefs.rs`: Pre-builds the constant tornado and hail/wind tick and swatch `PyTuple` objects once per `catalogue` call, reuses 4-h and 24-h forecast-hour vectors across `PRODUCTS` in `grefs_forecast_hours`, and uses `pyo3::intern!` for all PyO3 attribute/dictionary keys.
