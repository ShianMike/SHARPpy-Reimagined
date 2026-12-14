# Level II compression block decoding

14 December 2026 · Windows x64 · `rustc 1.99.1` · main `ae4c1ab3`

## Change

Expand up to 128 independent Archive II BZip2 streams at a time. The calling thread participates alongside at most three scoped workers. Each group can expand to at most 8 MiB including the overflow probe, subject to its share of the remaining archive budget. Append groups in file order only after the entire batch succeeds.

Uncompressed scans still borrow their input. Small inputs and single-core hosts stay serial. Invalid headers, expansion failures, uneven groups that exceed their share and thread creation failures retry from the untouched batch in serial order. This preserves the first diagnostic and the 256 MiB volume limit.

## Measured on the bundled MF94 scan

| Stage | Main | This branch | Time change |
| --- | ---: | ---: | ---: |
| Expand 37 blocks | 25.233 ms | 11.073 ms | −56.1% |
| Decode the complete compressed volume | 30.674 ms | 15.887 ms | −48.2% |
| Already expanded records | 4.522 ms | 4.606 ms | +1.9% |

Expansion and full volume decoding were faster in all 31 paired samples. The uncompressed control bypasses the new work. Results measure wall time on one multicore Windows host. Parallel decoding spends more concurrent CPU and temporary memory. A failed speculative batch can be decoded twice.

## Checks

- All 3,609,088 expanded bytes matched the serial reader. Another 110 comparisons covered exact limits, repeated groups, corrupted blocks, invalid controls and truncation with matching bytes or error text.
- Added regression tests for ordered output across a 129-block archive, the last negative control, the exact byte budget, replay of an oversized group and error precedence.
- Weather library passed 225 tests with seven ignored. Rust formatting and whitespace checks passed.

## Reproduction

Use the versioned `rust/weather-core/resources/mrrl_mf94_20261111_100933.ar2v` on both revisions. It contains a 24-byte header and 37 length-prefixed streams. The host reported 12 logical processors and the decoder used four including the caller.

1. In a local benchmark build, load the two revisions of `nexrad_level2/decode.rs` as sibling modules sharing the same radar types. Expose `unpack` only inside the driver. Use the locked libraries, optimization level 3, one codegen unit and thin LTO.
2. Read the file once. For expansion, call `unpack(&bytes[24..], 256 * 1024 * 1024)`. Compare every output byte. For full decoding, call `decode_volume(&bytes, site, None)` for the bundled MF94 site. For the control, append the expanded bytes to the initial 24 bytes before calling the decoder.
3. Use `Instant` on in-memory inputs. Alternate which version runs first, discard three warmup pairs and take the median of 31 pairs. Use `black_box` on the input and returned result, dropping the result after timing. No network, rendering or persistent caches enter the measurements.
4. Before the change two serial copies measured 27.202 and 27.709 ms for expansion, 30.897 and 31.249 ms for full decoding and 4.765 and 4.740 ms for the control. Use the paired main column in the table to compare under the same CPU load.

Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib nexrad_level2`. The multi-block test invokes the batch logic explicitly even on a single-core machine.
