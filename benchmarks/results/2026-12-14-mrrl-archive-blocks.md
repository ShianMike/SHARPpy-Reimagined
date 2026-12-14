# Australian and MRRL radar decoding

Use the bundled `rust/weather-core/resources/mrrl_mf94_20261111_100933.ar2v`
scan. Its 37 independent BZip2 blocks take 208,121 bytes after the header and
expand to 3,609,088 bytes. The Australian decoder returns a 720-ray sweep
with 184,320 gates. The initial profile spent about 27 ms expanding blocks
and 3 ms processing plain records.

## Release measurements

| Case | Samples per version | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| unpack | 36 | 26.295 | 11.232 | -57.3% |
| plain | 36 | 3.451 | 3.192 | -7.5% |
| full | 36 | 29.389 | 14.150 | -51.9% |

Times are elapsed medians. The test host allowed four workers. This change
only targets compressed inputs. Treat the plain row as a noise control.

## Reproduction

Use release optimization and the same toolchain on both revisions. Load
the file once before timing. Exercise the private functions from the
Australian decoder's test module with the following inputs.

- Measure `unpack(&bytes[24..], MAX_DECOMPRESSED_BYTES)` for block expansion.
- Append the expanded records to the original 24-byte header before timing
  the plain control. Call `decode(&plain, "reflectivity")`.
- Call `decode(&bytes, "reflectivity")` for the complete compressed scan.

Alternate unmodified and changed builds in ABBA then BAAB order. Each process
discards two warmups per case and records nine calls with the input and
returned value passed through `std::hint::black_box`. Stop timing before
dropping the returned buffers. Verify the raw bytes, sweep metadata, radial
geometry and gate bits separately. Run the regression tests with
`cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib australian_radar`.

The worker count is capped at four including the calling thread. Concurrent
BZip2 state and temporary group buffers increase peak memory. The existing
expansion limit applies across all groups, with serial retry for skewed
archives and errors. A single stream, small volumes and one-core hosts should
see little change.
