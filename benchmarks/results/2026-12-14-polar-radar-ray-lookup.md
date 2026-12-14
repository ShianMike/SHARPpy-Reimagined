# Polar radar ray lookup

At 2,048 pixels the sampling loop took 32.7 ms of a 34.6 ms indexed
render in an initial profile. The previous search inspected the entire
sorted list of ray starts for each pixel. The new index stores insertion
positions every quarter degree. Search only the corresponding subrange
using the original double-precision starts. Preserve the previous ray
when no ray begins in that subrange and wrap to the last ray at north.
Keep the exact angular width test, including missing sectors. The 1,442
offsets take 11,536 bytes per render on a 64-bit host.

## Elapsed medians

| Case | Samples per version | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| ground-1024 | 36 | 13.486 | 8.522 | -36.8% |
| slant-1024 | 36 | 15.941 | 11.840 | -25.7% |
| indexed-1024 | 36 | 10.413 | 7.014 | -32.6% |
| ground-2048 | 36 | 44.130 | 22.726 | -48.5% |
| slant-2048 | 36 | 56.608 | 34.480 | -39.1% |
| indexed-2048 | 36 | 38.790 | 19.613 | -49.4% |

These are full cached-projection renders through PNG encoding. The driver
builds the index on every timed render. Timings exclude decompression,
cold geometry, network and browser work.

## Reproduction

1. Decode the bundled MF94 Archive II file in the Australian reader with
   the reflectivity product. Use latitude −22.27611 and longitude 166.45278.
   Load the bundled Australian reflectivity palette.
2. For ground range, use the original sweep and default bounds. For slant
   range, set each radial elevation to the sweep elevation and the palette
   floor to zero as in the MRRL provider. Render both at 1,024 and 2,048
   pixels using `render_with_options`.
3. For an irregular indexed case, remove rays where the zero-based index i
   modulo 15 equals 3. Add 0.08 sin(0.7 i) degrees to each remaining azimuth
   using radians. Keep the widths. Encode finite dBZ as twice the value plus
   66, cast to u8, and use zero for missing gates. Use `render_indexed_256`
   with the ground bounds, a uniform opaque palette and an identity lookup.
4. Use release optimization, up to four workers and an initial render to
   compare each PNG byte for byte. Alternate builds in ABBA then BAAB order,
   discarding two warmups and recording nine calls per process and case.
   Stop timing before dropping the returned buffers.

All six PNGs matched. The regression test compares against the full-list
search every 0.01 degrees through 360 inclusive and on either side of
each source start. It includes duplicate starts, several rays in one
bucket, a north-crossing gap and a single-ray sweep. Run it with
`cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib azimuth_tests`.
