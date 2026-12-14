# NEXRAD Level II render inputs

The client used to duplicate the decoded radial vectors before queuing a blocking render. The initial seven-sample profile on the dense reflectivity case spent a median 1.96 ms on those inputs and 47.66 ms drawing the PNG. Tight repetitions in the paired benchmark below reused hotter allocations. Timing of short memory copies depends on cache state and allocator reuse.

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| mf94-prepare | 61 | 0.040 | 0.002 | -94.5% |
| mf94-render | 23 | 11.328 | 11.309 | -0.2% |
| mf94-decode | 21 | 30.019 | 29.726 | -1.0% |
| ref-prepare | 61 | 0.289 | 0.004 | -98.8% |
| ref-render | 23 | 39.655 | 39.044 | -1.5% |
| ref-decode | 21 | 19.342 | 18.986 | -1.8% |
| rho-prepare | 61 | 0.142 | 0.001 | -99.0% |
| rho-render | 23 | 28.538 | 27.861 | -2.4% |

## Allocation effects

All three selected cuts contain 720 rays. The old render input held copies of 737,280 bytes of MF94 gates, 5,299,200 bytes of dense reflectivity gates and 3,432,960 bytes of correlation gates. Counts are rays × gates × four bytes. They exclude the radial structs, allocation overhead, strings and palette. The new decoder adds one shared allocation per inserted cut. The renderer holds a reference to only its own cut. There is no additional cache.

## Reproduction

Compare main at `ae4c1ab3` and the changed modules with rustc 1.99.1 on Windows x64, opt-level 3, thin LTO, one codegen unit and the locked dependencies. Use both versions of `nexrad_level2/decode.rs` with the same `polar_radar.rs`. Keep bytes in memory and use the site MF94 at -22.27611, 166.45278 with a three-degree half span.

- mf94 uses `rust/weather-core/resources/mrrl_mf94_20261111_100933.ar2v`, reflectivity tilt a.
- For ref and rho use the Level II unit test builders with an uncompressed AR2V0006.001 volume at Unix second 1780000000 and VCP angles 0.5, 1.3 and 2.4 degrees. Each cut has 720 half-degree rays. For zero-based ray r, use azimuth 0.25 + 0.5r and gate byte (37r + 19g) modulo 256 for zero-based gate g. Use first, middle and last ray statuses 0, 1 and 2.
- REF has 1,840 gates starting at 2,125 m with scale 2 and offset 66. RHO uses the first 1,192 bytes starting at 1,125 m with scale 300 and offset -60.5. Both have 250 m spacing. Render reflectivity tilt 0 and correlation tilt 1.

Measure with `Instant`, alternating order within each pair. Discard three warmup pairs and take the median of the listed sample counts. Pass results through `black_box` and drop them after timing.

- prepare starts with a selected decoded cut. Build the palette and construct the worker inputs as in `fetch_site_with_pixels`. Compare the original owned sweep, site and copied palette with a shared cut, static site and owned palette.
- render includes preparation and `render_with_options` through PNG output, using the cached projection, 1024 pixels, site bounds and the provider's range-folded colour. It excludes task scheduling, network, base64 and frame caching.
- decode calls `decode_volume` with no expected timestamp. The dual-moment input is decoded once per sample, including both products. Small differences here and in the full renders should be treated as noise.

Compare selected gate bits, time, angle and PNG bytes. Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib nexrad_level2`.
