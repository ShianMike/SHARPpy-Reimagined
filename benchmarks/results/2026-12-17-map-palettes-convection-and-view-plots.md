# Map Palettes, Hodograph Traces, Chart Bindings, and Winter Panel Optimizations (`perf/map-palettes-convection-and-view-plots`)

## Scope
- `rust/sharpmod-rs/src/map_products/convection.rs`: cache constructed frozen `Palette` objects for `CAPE03` and `LCL` keyed by identity check against `hrrr_products.Palette` (with lock released before Python execution), and intern attribute/dictionary keys.
- `rust/sharpmod-rs/src/winter_view/value_colors.rs`: replace `format!("#{r:02x}{g:02x}{b:02x}")` in `hex` with a fixed-length stack `[u8; 7]` hex lookup buffer.
- `rust/sharpmod-rs/src/hodograph/trace.rs`: preallocate `clip_at_pressure` / `band_paths` buffers, collect segment boundary crossings onto a fixed stack `[_; 5]` array instead of heap `Vec` allocations/reversals while iterating the fixed `BAND_HEIGHTS` array, and intern Qt/attribute names in `draw_hodograph_trace`.
- `rust/sharpmod-rs/src/winter_view/panels.rs`: add single-pass slice-pushing `write_escaped` for direct SVG emission in `text` and `wrap_svg_text` (reusing a scratch buffer) plus a fast-path `escape` returning plain inputs without chained `String::replace` scans.
- `rust/sharpmod-rs/src/map_products/surface_wind.rs`: intern Python attribute and `PyDict` keys in `extend_catalogue`.
- `rust/sharpmod-rs/src/chart_profiles/bindings.rs`: pass positional arguments instead of allocating a per-call `PyDict` to `_finite_vector`, use contiguous slice fast-copy via `as_slice().to_vec()`, intern keys/attributes, evaluate `<= 4096`-element contiguous `height_chart_interpolate` calls directly without intermediate `Vec` clones or GIL detach overhead, and skip `py.detach` for `<= 4096`-element `height_chart_kelvin` calls while allocating the output `Vec<f64>`.

## Paired `--release` Timing Summary
Protocol: `--release` single-threaded paired alternating `AB`/`BA` runs (`--test-threads=1`), 2 warmup iterations + 7 measured pairs per benchmark; reported values use sample medians.

| Benchmark | Base median (ns) | New median (ns) | Speedup | Pair wins |
| --- | ---: | ---: | ---: | ---: |
| `convection_extend_hrrr_x25` | 1,208,900 | 335,500 | **3.603x** | 7/7 |
| `value_colors_401_x200` | 11,760,600 | 4,114,400 | **2.858x** | 7/7 |
| `hodograph_band_paths_120_x2000` | 4,612,100 | 2,338,900 | **1.972x** | 7/7 |
| `panels_text_3000` | 1,576,800 | 944,300 | **1.670x** | 7/7 |
| `surface_wind_extend_hrrr_x50` | 1,025,500 | 900,500 | **1.139x** | 6/7 |
| `chart_profiles_interp_61_x100` | 890,400 | 829,200 | **1.074x** | 7/7 |

### Raw Sample Arrays (ns)
- `convection_extend_hrrr_x25`
  - `base`: `[1873500, 1283200, 1164900, 1107200, 1134100, 1208900, 1399000]`
  - `new`: `[650300, 585800, 319200, 305300, 335500, 322600, 424500]`
- `value_colors_401_x200`
  - `base`: `[12573300, 11760600, 12461900, 10589500, 11613900, 12894600, 11374700]`
  - `new`: `[4114400, 5144900, 3692600, 3775100, 4286200, 4303200, 3616900]`
- `hodograph_band_paths_120_x2000`
  - `base`: `[4436800, 5151900, 4612100, 4658500, 4568500, 4402200, 4991500]`
  - `new`: `[2369800, 2389800, 2369800, 2338900, 2253400, 2255200, 2215000]`
- `panels_text_3000`
  - `base`: `[1784600, 1686300, 2673000, 1553700, 1530500, 1576800, 1573300]`
  - `new`: `[1035700, 982700, 930100, 943300, 950000, 944300, 941800]`
- `surface_wind_extend_hrrr_x50`
  - `base`: `[1068400, 1025500, 1608100, 1215300, 990900, 941900, 947200]`
  - `new`: `[917900, 900500, 1717300, 1041300, 876000, 864900, 850700]`
- `chart_profiles_interp_61_x100`
  - `base`: `[945400, 885100, 890400, 947100, 910700, 883600, 868800]`
  - `new`: `[833800, 835100, 822400, 825800, 826000, 829200, 845100]`

## Verification
- `cargo fmt --manifest-path rust/sharpmod-rs/Cargo.toml --all -- --check`
- `cargo clippy --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib`
- `cargo clippy --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib --tests`
- `cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- --test-threads=1`
- `node packaging/change-policy.mjs e898e9560bbdb97a6bf94d10964e04495029618a`
