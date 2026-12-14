# High-precision radar PNG calibration

A warm 1024-pixel profile with 1001 possible gate values spent about
2.8 ms converting the gate grid to bytes, 22 ms constructing calibration
JSON, 63 ms writing the header with compressed calibration and 5.9 ms
encoding visible pixels. These are separate medians from four instrumented
renders on a busy host.

Write each gate as a two-byte little-endian array during sampling. Base64
can read the flattened view directly. The fixed calibration fields, numeric
data and base64 use ASCII, so their bytes can go directly into the zTXt
compressor without another Latin-1 conversion. Keep a single write to the
compressor. An incremental serialization experiment changed the compressed
bytes for a large palette and was discarded. The PNG writer handles chunk
length and CRC as before.

## Warm render medians

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| render-512-65534 | 21 | 115.584 | 106.871 | -7.5% |
| render-512-1001 | 21 | 56.215 | 57.049 | 1.5% |
| render-1024-1001 | 21 | 121.511 | 102.992 | -15.2% |
| render-1536-1001 | 21 | 158.851 | 129.237 | -18.6% |
| render-1024-128 | 21 | 45.970 | 46.904 | 2.0% |
| render-512-255 | 21 | 48.200 | 47.426 | -1.6% |

A row gives the square side in pixels followed by the code modulus. The 128
case exercises the narrow path. Variability on the smallest cases and the
control was around 2% in this run. Every output matched the original PNG byte
for byte. For the 1536-pixel input the process peak working set went from
50.17 to 46.32 MiB (median of three fresh processes per version, four
successive renders each). The size of the removed gate byte copy alone is
4.5 MiB at that resolution. Working set also reflects allocator reuse.

## Reproduce

- Compile the ae4c1ab3 and updated polar renderers in a single Rust driver
  with locked dependencies, optimization level 3, one codegen unit and thin
  LTO. Use the bundled Australian velocity palette with floor -15 and folded
  RGB [128, 0, 128]. Place the synthetic sweep at -22.27611, 166.45278 with
  default bounds. Keep the sweep in memory.
- Use 360 one-degree rays at azimuths 0 through 359 with no per-ray elevation.
  Each ray has 512 gates spaced 250 m apart starting at 125 m. Set gate 0
  and gates above 300 on rays where `ray % 8 == 2` to NaN. Gate 66 is folded.
  Otherwise calculate `((code % modulus) as f32 - 129.0) / 3.25`, where code
  is `7 * gate + 3 * ray`, or `gate + 512 * ray` for the 65534 case.
- Compare the full PNG vectors before timing. With the projection cache
  populated, alternate call order within successive pairs, discard three
  warmups, then measure 21 pairs with `Instant` and `black_box`. Time the
  full `render_with_options` call. Exclude dropping the output.
- Run the weather library tests. The regression test builds all 65,534
  finite levels and compares the zTXt data and CRC to a fresh encoding by
  the original PNG text API. It checks the little-endian grid and metadata
  separately.
