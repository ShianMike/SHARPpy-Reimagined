# SARS, Lambert Bounds, and Wind Integral Optimizations (`perf/batch-sars-ensemble-and-wind-grids`)

## Scope
- `rust/sharpmod-rs/src/lambert.rs`: cache `x1`/`y1` grid extents on `Grid` construction and fold `Grid::bounds` min/max longitude and latitude directly across boundary projections instead of allocating and scanning an intermediate `Grid::outline` `Vec`.
- `rust/sharpmod-rs/src/sars.rs`: reuse a single preallocated whitespace-token `Vec<&str>` scratch buffer across rows inside `sars::parse` instead of allocating a fresh `Vec` per line.
- `rust/sharpmod-rs/src/sars_bindings.rs`: intern Python attribute, method (`"array"`), and dictionary keys, borrow `&str` classification prefixes directly via `char_indices` without per-record `String` allocations, avoid intermediate `Vec<String>` clones in `match_sars_hail` / `match_sars_supercell`, and eliminate `format!` key allocations and duplicate path joins in `profile_sars`.
- `rust/sharpmod-rs/src/wind_integrals.rs`: iterate zipped `u`/`v` profile slices directly inside `PressureWinds::helicity` and specialize the knot-to-m/s conversion without constructing intermediate `[0, 1].map(...)` closures or `Option` arrays per level.

Non-winning experiments (`wind.rs`, `wind_grid.rs`, `wind_integrals::mean` branch splitting, and `sars::select` const unrolling) measured `< 1.0x` under `--release` paired benchmarking and were reverted cleanly to baseline.

## Paired `--release` Timing Summary
Protocol: `--release` single-threaded paired alternating `AB`/`BA` runs (`--test-threads=1`), 2 warmup iterations + 7 measured pairs per benchmark; reported values use sample medians.

| Benchmark | Base median (ns) | New median (ns) | Speedup | Pair wins |
| --- | ---: | ---: | ---: | ---: |
| `lambert_bounds_128_x500` | 14,778,100 | 10,088,300 | **1.465x** | 7/7 |
| `sars_parse_800_x10` | 3,926,100 | 3,126,800 | **1.256x** | 6/7 |
| `wind_integrals_helicity_x2000` | 684,000 | 631,700 | **1.083x** | 7/7 |
| `sars_supercell_100_x100` | 5,423,800 | 4,469,300 | **1.214x** | 6/7 |

### Raw Sample Arrays (ns)
- `lambert_bounds_128_x500`
  - `base`: `[14778100, 14222100, 14182800, 15627200, 14672700, 15115500, 15407500]`
  - `new`: `[9749100, 10523100, 10071100, 11406800, 9661600, 10420700, 10088300]`
- `sars_parse_800_x10`
  - `base`: `[4359400, 3926100, 3589500, 3925800, 3852300, 4039200, 4266000]`
  - `new`: `[2786900, 2784300, 4008100, 2881300, 3242400, 3405200, 3126800]`
- `wind_integrals_helicity_x2000`
  - `base`: `[688900, 683000, 684000, 683500, 697100, 683100, 686100]`
  - `new`: `[598600, 631700, 610100, 635200, 600900, 637100, 638600]`
- `sars_supercell_100_x100`
  - `base`: `[5303100, 6835800, 5025300, 5498300, 5386000, 5423800, 7725100]`
  - `new`: `[4247900, 4180500, 4322800, 5494000, 4469300, 7435900, 5483900]`

## Verification
- `cargo fmt --manifest-path rust/sharpmod-rs/Cargo.toml --all -- --check`
- `cargo clippy --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- -D warnings`
- `cargo clippy --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib --tests -- -D warnings`
- `cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- --test-threads=1`
- `node packaging/change-policy.mjs e898e9560bbdb97a6bf94d10964e04495029618a`
