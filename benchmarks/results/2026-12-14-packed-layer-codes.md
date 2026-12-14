# Decoding packed wind and radar grids

A 1024 × 1024 sample with 1001 possible radar indices took 0.94 ms to
decode with atob and a further 3.66 ms to unpack and validate. Reading
an existing typed view and checking its indices took 1.35 ms. The first
prototype added a second pass on older engines. The final version keeps
unpacking and bounds checks together there.

## Native base64 enabled

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| wind-128 | 51 | 0.109 | 0.049 | -54.7% |
| wind-512 | 51 | 1.434 | 0.458 | -68.0% |
| wind-1440 | 51 | 4.632 | 1.937 | -58.2% |
| wind-1799 | 51 | 8.440 | 3.602 | -57.3% |
| radar-256 | 51 | 1.642 | 1.416 | -13.8% |
| radar-1024 | 51 | 17.206 | 13.416 | -22.0% |
| radar-1536 | 51 | 38.084 | 30.418 | -20.1% |

## Fallback

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| wind-128 | 51 | 0.103 | 0.110 | 6.6% |
| wind-512 | 51 | 1.832 | 1.724 | -5.9% |
| wind-1440 | 51 | 4.724 | 4.436 | -6.1% |
| wind-1799 | 51 | 8.423 | 8.011 | -4.9% |
| radar-256 | 51 | 1.793 | 1.697 | -5.4% |
| radar-1024 | 51 | 17.937 | 16.955 | -5.5% |
| radar-1536 | 51 | 38.156 | 37.066 | -2.9% |

These are elapsed medians for the complete frontend parsers. The smallest
fallback wind case added 0.007 ms. Small shifts varied across runs.
The wind sizes are 128 × 64, 512 × 512, 1440 × 721 and 1799 × 1059.
Radar sizes are square. Results exclude network, bitmap creation, GPU drawing
and fixture construction. The Node runtime required an experimental V8 flag
to exercise the native branch. Browser timings may differ.

## Reproduction

1. Bundle the named exports `parseContourLines` and `decodeRadarValues`
   together with the frontend's locked Rolldown 1.2.15 as ESM, once at ae4c1ab3
   and again with this change. Load both bundles into one Node 24.12.0 process.
   Run once with `--js-base-64` and once with default options.
2. For wind use `src-tauri/contracts/public/map/contours.json`, changing only
   the wind dimensions and data. Encode successive unsigned 16-bit words in
   little-endian order as base64. At zero-based index i, use 65535 every
   31st cell starting at zero and otherwise
   `(((i * 13) % 128) << 9) | (i % 360)`.
3. For radar use an indexed 8-bit PNG Blob with a 256-entry black palette,
   unfiltered rows of pixels `(x + y) % 256` and one deflated IDAT. Include
   a deflated `sharppy-radar` zTXt object. Set the first two of 1001 values
   to null and the rest to `(i - 300) / 10`. Use folded index 1, no lower
   bounds, and the base64 of little-endian words `i % 1001` as codes.
4. Verify deep equality first. Alternate which version runs first on each
   pair. Time through the parser result with `process.hrtime.bigint()`,
   including the await for both parsers. Retain each result until the next
   call, discard five warmup pairs and measure 51 more per case.

All 65,536 possible wind cells and 1,104 additional base64 cases matched
the baseline in both runtime modes, including contract errors. A separate
comparison on nine radar inputs checked padding, invalid characters and
length errors. Run the packedGrid, contours, RadarTooltip and pngImages
Vitest suites for regression coverage.
