# Level II gate ownership

14 December 2026

## Change

Take each moment from its parsed radial on its own pass. The second pass can still take the other product. Both geometry and calibrated samples move into the candidate sweep, preserving tilt selection, validation order and all floating-point operations.

## Paired volume decoding

| Input | Main | This branch | Time saved | Allocations avoided | Buffer bytes avoided |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dense dual moment | 26.033 ms | 13.768 ms | 47.1% | 4,320 | 26,196,480 |
| MF94 expanded | 4.548 ms | 3.321 ms | 27.0% | 4,320 | 4,423,680 |
| MF94 compressed | 30.722 ms | 28.805 ms | 6.2% | 4,320 | 4,423,680 |

The table shows the repeat run of 31 alternating pairs. Initial reductions were 48.0%, 35.1% and 4.9%. The allocator counts include candidates later dropped by tilt selection. Peak process memory was outside the measurement.

## Checks

- Compared gate bits on 6,549,120 synthetic and 552,960 retained MF94 samples, including missing and folded values. Cut counts, timestamps, elevations, site, gate geometry and ray angles matched.
- Extended the existing two-tilt test to verify both correlation radials and the second reflectivity cut after the first pass.
- Weather library passed 223 tests with seven ignored. Rust formatting and whitespace checks passed.

## Reproduction

Compare main at `ae4c1ab3` and the changed modules with rustc 1.99.1 on Windows x64, opt-level 3, thin LTO, one codegen unit and the locked dependencies. Use both versions of `nexrad_level2/decode.rs` with the same `polar_radar.rs`. Keep bytes in memory and use the site MF94 at -22.27611, 166.45278 with a three-degree half span.

- mf94 uses `rust/weather-core/resources/mrrl_mf94_20261111_100933.ar2v`.
- For ref and rho use the Level II unit test builders with an uncompressed AR2V0006.001 volume at Unix second 1780000000 and VCP angles 0.5, 1.3 and 2.4 degrees. Each cut has 720 half-degree rays. For zero-based ray r, use azimuth 0.25 + 0.5r and gate byte (37r + 19g) modulo 256 for zero-based gate g. Use first, middle and last ray statuses 0, 1 and 2.
- REF has 1,840 gates starting at 2,125 m with scale 2 and offset 66. RHO uses the first 1,192 bytes starting at 1,125 m with scale 300 and offset -60.5. Both have 250 m spacing.

Use `unpack` with the default 256 MiB limit on the bytes following the 24-byte MF94 header to construct the expanded control. Retain the unmodified header.

Call `decode_volume(input, site, None)` on the complete input for each measurement. Use `Instant`, three warmup pairs and 31 measured pairs alternating version order. Pass the inputs and results through `black_box`. Drop results after timing and report each column's median. Exclude file I/O, render, network and caching.

A separate profile of the original dense input spent a median 13.226 ms parsing records and 10.153 ms constructing candidate sweeps. Before the change two copies of the same decoder measured 24.304 and 24.872 ms on the dense input.

In a separate single-threaded driver, count `System.alloc` calls and requested bytes during the warmed decode, excluding reallocations. Check the difference against the number and lengths of the original candidate vectors. MF94 has 4,320 candidate rays and 2,160 selected rays. This distinction accounts for the extra buffers released before the decoder returns.

Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib nexrad_level2`.
