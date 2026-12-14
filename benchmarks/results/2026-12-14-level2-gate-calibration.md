# Level II moment calibration

14 December 2026

## Change

For rays with at least 256 gates, compute the 256 possible results once per moment and look up the samples. Use the same single-precision subtraction and division with that ray's metadata. Codes zero and one preserve missing and folded measurements.

The parser already validates a finite positive scale and finite offset. Calibration is monotone over measurement codes 2 through 255. If either endpoint overflows, use the original loop and check only the codes that occur. Short rays also use this loop. The table is local to the call and takes 1 KiB.

## Paired measurements

| Workload | Main | This branch | Time change |
| --- | ---: | ---: | ---: |
| 720 reflectivity rays of 1,840 gates | 1.339 ms | 0.316 ms | −76.4% |
| 720 correlation rays of 1,192 gates | 0.872 ms | 0.219 ms | −74.9% |
| 720 reflectivity rays of 256 gates | 0.233 ms | 0.099 ms | −57.3% |
| Same with mostly missing data | 0.122 ms | 0.096 ms | −21.9% |
| Dense dual-moment volume decode | 24.272 ms | 20.999 ms | −13.5% |
| Expanded MF94 volume decode | 4.508 ms | 4.048 ms | −10.2% |
| Compressed MF94 volume decode | 29.500 ms | 29.282 ms | −0.7% |

The first four rows cover calibration and allocation only. Dense volume decoding improved in all 31 pairs. The compressed scan difference is within measurement noise. The 8, 64 and 128 gate controls took between 0.9% less and 2.7% more time, within 0.003 ms per 720 rays.

## Checks

- Matched 20,000 generated rows with the prior loop using exact float bits or error text. Verified all selected gates and metadata in the dense and MF94 volumes.
- Added regression tests for the cutoff, every byte code for both products, and overflow with used and unused codes.
- The weather library passed 225 tests with seven ignored. Rust formatting and whitespace checks passed.

## Reproduction

Compare main at `ae4c1ab3` and the changed modules with rustc 1.99.1 on Windows x64, opt-level 3, thin LTO, one codegen unit and the locked dependencies. Use both versions of `nexrad_level2/decode.rs` with the same `polar_radar.rs`. Keep bytes in memory and use the site MF94 at -22.27611, 166.45278 with a three-degree half span.

- mf94 uses `rust/weather-core/resources/mrrl_mf94_20261111_100933.ar2v`.
- For ref and rho use the Level II unit test builders with an uncompressed AR2V0006.001 volume at Unix second 1780000000 and VCP angles 0.5, 1.3 and 2.4 degrees. Each cut has 720 half-degree rays. For zero-based ray r, use azimuth 0.25 + 0.5r and gate byte (37r + 19g) modulo 256 for zero-based gate g. Use first, middle and last ray statuses 0, 1 and 2.
- REF has 1,840 gates starting at 2,125 m with scale 2 and offset 66. RHO uses the first 1,192 bytes starting at 1,125 m with scale 300 and offset -60.5. Both have 250 m spacing.

Use `unpack` with the default 256 MiB limit on the bytes following the 24-byte MF94 header to construct the expanded control. Retain the unmodified header.

Call `decode_volume(input, site, None)` on the complete input for each measurement. Use `Instant`, three warmup pairs and 31 measured pairs alternating version order. Pass the inputs and results through `black_box`. Drop results after timing and report each column's median. Exclude file I/O, render, network and caching.

For the calibration-only measurements, alternate two non-inlined callers taking a block, scale, offset and reflectivity flag through `black_box`. Compare the former per-code loop with `calibrate_gates`. Feed 720 prebuilt rows starting after the 28-byte moment header and drop each output after passing it to `black_box`. For the sparse case set all gate bytes to zero except at multiples of 21. Use three warmup and 41 measured pairs. Both copies of the original reflectivity loop took 1.309 and 1.323 ms in the preliminary profile. Always building a table slowed the 8- and 64-gate controls, motivating the cutoff.

For differential inputs numbered i from 0 to 19,999, alternate REF and RHO. Generate i modulo 1025 gate codes with (i + 17g) modulo 256. Generate two sequential unsigned 32-bit words per row using seed 42 and the wrapping recurrence 1664525x + 1013904223. Mask the sign bit of the scale and clamp the bits to 1 through 0x7f7fffff. Reinterpret both words as f32, substituting zero for nonfinite offsets. Compare each output as bits or the original error string.

Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib nexrad_level2`.
