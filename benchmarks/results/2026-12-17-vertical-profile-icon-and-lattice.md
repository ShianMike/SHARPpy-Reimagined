# Benchmark Results — Vertical Profiles, Overlay Geometry, ICON/GDPS Fields, and Box Lattices (Wave I)

- **Date:** 2026-12-17
- **Branch:** `perf/vertical-profile-icon-and-lattice`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <bench> --nocapture --test-threads=1` with `RAYON_NUM_THREADS=4`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic synthetic inputs using `std::hint::black_box`, comparing verbatim `e898e956` reference logic against the optimized paths. Speedup ratios are computed from unrounded medians before display rounding. Notice `rings_contain_point` in `rust/sharpmod-rs/src/map_overlay_geometry.rs` and rotated-grid scaling in `rust/sharpmod-rs/src/grib/gdps_grid.rs` measured slower in earlier candidates (`0.80x` and `0.75x`) and were reverted to their `e898e956` implementations prior to committing.

## Isolated Micro-Kernels

| Kernel | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `map_overlay_geometry::overlay_looks_like_image` | `200` checks on a `1 MiB` PNG `PyByteArray` | `62.6436 ms` | `0.0014 ms` | `>10,000x` |
| `grib::gdps_grid::map_order` | `2400 × 1201` (`2,882,400` cells), `divisor = 1.0`, `missing = Some(9999.0)` | `13.9310 ms` | `4.2806 ms` | `3.25x` |
| `vertical_profile::compute_native_six_km_cape_eligible` | `5,000` calls on `80`-level masked (`NaN`) ascending profile | `1.0234 ms` | `0.5191 ms` | `1.97x` |
| `map_overlay_geometry::decode_ring` | `10` decodes of `2,000`-point `PyList` ring | `0.4071 ms` | `0.2202 ms` | `1.85x` |
| `box_grid_analysis::plan_box_lattice_impl` | `1,000` budget-coarsened `16 × 16` (`256`-node) lattice plans | `1.5219 ms` | `0.9324 ms` | `1.63x` |
| `vertical_profile::NativeVerticalInterpolator::evaluate` | `500 × 1,000` scalar lookups on `116` finite levels | `7.7653 ms` | `5.4593 ms` | `1.42x` |
| `map_products::icon::precip_type_rate` | `1,000,000` cells parallel (`RAYON_NUM_THREADS=4`, monomorphized) | `2.9909 ms` | `2.3994 ms` | `1.25x` |
| `map_products::icon::shear_sfc_500_kt` | `1,000,000` cells parallel (`RAYON_NUM_THREADS=4`, monomorphized) | `2.3209 ms` | `2.0833 ms` | `1.11x` |

## End-to-End Module Workflows

| Workflow | Workload | Base Median | Opt Median | Speedup |
| --- | --- | ---: | ---: | ---: |
| `gdps_fields::Frame::file_url` + `has_records` | `2,000 × 21` HRDPS field URL + stem lookup checks | `31.1955 ms` | `9.9672 ms` | `3.13x` |
| `icon_fields` directory URL + `listing_hours` + lookup | `100 × 26` DWD directories (`112` links/listing) | `15.9622 ms` | `7.1246 ms` | `2.24x` |
| `vertical_profile::compute_prepare_interpolator` + `64` evals | `1,000` `120`-level masked (`NaN`) profile prepare+sample passes | `1.6147 ms` | `0.9909 ms` | `1.63x` |

## Raw 7-Sample Timings (ms)

- `map_overlay_geometry::looks_like_image_1MiBx200` (sub-millisecond O(1) header check; `0.0014 ms` opt median reported conservatively as `>10,000x` due to timer resolution):
  - `base`: `[57.4036, 59.0252, 63.4522, 62.6436, 64.6209, 63.0457, 61.9813]`
  - `opt`: `[0.0017, 0.0009, 0.0015, 0.0010, 0.0014, 0.0009, 0.0014]`
- `gdps_grid::map_order_2p88M`:
  - `base`: `[13.9028, 13.9204, 13.8411, 13.9310, 14.5571, 14.0813, 14.2757]`
  - `opt`: `[4.3300, 4.2806, 3.9590, 4.4093, 4.4093, 4.1294, 4.0381]`
- `gdps_fields::urls_and_has_recordsx2000`:
  - `base`: `[29.8330, 32.2772, 31.7140, 32.2752, 31.1955, 30.0302, 30.0655]`
  - `opt`: `[10.8974, 9.7436, 10.3972, 9.7645, 10.5550, 9.7429, 9.9672]`
- `icon_fields::inventory_26dirs_and_urlsx100`:
  - `base`: `[15.5598, 16.8088, 15.6001, 15.9622, 16.5041, 16.8202, 15.6944]`
  - `opt`: `[7.0341, 6.7544, 7.8184, 7.1246, 7.5763, 7.3203, 6.8121]`
- `vertical_profile::six_km_cape_eligible_nanx5000`:
  - `base`: `[0.9088, 1.0143, 0.9118, 1.0364, 1.0635, 1.0839, 1.0234]`
  - `opt`: `[0.6234, 0.5191, 0.5187, 0.5191, 0.6251, 0.5188, 0.5253]`
- `map_overlay_geometry::decode_ring_2000x10`:
  - `base`: `[0.4071, 0.4102, 0.4026, 0.4025, 0.4066, 0.4230, 0.4995]`
  - `opt`: `[0.2389, 0.2202, 0.2084, 0.2099, 0.2090, 0.2803, 0.3791]`
- `vertical_profile::prepare_eval_e2ex1000`:
  - `base`: `[1.6147, 1.6102, 1.6331, 1.9875, 1.6191, 1.6048, 1.6045]`
  - `opt`: `[0.9849, 0.9909, 0.9972, 0.9854, 0.9888, 1.0289, 0.9926]`
- `box_grid_analysis::plan_box_lattice_256x1000`:
  - `base`: `[1.5882, 1.5219, 1.5830, 1.5477, 1.4621, 1.4898, 1.5054]`
  - `opt`: `[0.9324, 0.9101, 0.9872, 0.9810, 0.9128, 0.9161, 0.9630]`
- `vertical_profile::evaluate_1000x500`:
  - `base`: `[7.7884, 7.4279, 7.0189, 8.1842, 7.7653, 7.7016, 8.3511]`
  - `opt`: `[5.4593, 5.5085, 4.9383, 5.1897, 5.4589, 5.5350, 5.5420]`
- `icon::precip_type_rate_par_1M`:
  - `base`: `[2.4996, 3.1564, 2.8929, 3.0501, 2.8893, 3.2192, 2.9909]`
  - `opt`: `[2.4750, 2.3994, 2.0194, 2.4261, 2.4946, 2.2220, 1.9814]`
- `icon::shear_sfc_500_kt_par_1M`:
  - `base`: `[2.4104, 2.0599, 2.4722, 2.0502, 2.8311, 2.3209, 2.2737]`
  - `opt`: `[2.0833, 2.1012, 2.0347, 2.0056, 2.1812, 2.1310, 2.0684]`

## Static & Heap Memory Tradeoffs

- `map_products/icon.rs::WW_PTYPE_OFFSET`: `46 B` static `.rodata` (`std::mem::size_of_val(&WW_PTYPE_OFFSET) == 46`), eliminating per-cell `f64::fract()` (`modf`) calls.
- `icon_fields.rs::HourSet([u64; 16])`: `128 B` inline per directory (`std::mem::size_of::<HourSet>() == 128`), eliminating `29` per-directory `HashSet<u16>` heap allocations and `u16::from_str` parses per inventory refresh.
- `gdps_fields.rs::StemBuf`: `72 B` stack buffer (`std::mem::size_of::<StemBuf>() == 72`), eliminating per-record `String` allocations in `Frame::has_records` and collapsing `Frame::file_url` from `5`–`6` `String` allocations to `1` (pre-allocated capacity raised from `144 B` at benchmark time to `160 B` so `145 B` HRDPS `qpf12h`/`qpf24h` URLs also fit without reallocating).
- `gdps_grid.rs::map_order`: pre-sizes exact output capacity `Vec::with_capacity((values.len() / width) * width)` (`~11.00 MiB` / `11.53 MB` for `2400 × 1201`), eliminating intermediate `Vec` growth reallocations across the `Chain` iterator.
- `map_overlay_geometry.rs::overlay_looks_like_image` & `decode_ring`: borrows `PyBytes`/`PyByteArray` payload slices in `O(1)` (`0` bytes copied instead of cloning multi-MiB payloads) and eliminates the intermediate `Vec<RawPoint>` (`up to 3.05 MiB` / `3.20 MB` for `100,000`-point rings).
- `vertical_profile.rs` & `box_grid_analysis/lattice.rs`: eliminates temporary `Vec<(f64, f64)>` (`pairs`), `Vec<f64>` (`levels`, `lats`), and redundant per-cell `normalize_lon180`/`round6` work while preserving exact IEEE-754 `to_bits()` parity.
