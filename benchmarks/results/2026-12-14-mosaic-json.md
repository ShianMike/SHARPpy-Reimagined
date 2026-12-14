# Radar mosaic JSON responses

The Rust web binding calls `MosaicFrame::to_json` for each mosaic response.
On a synthetic 8 MiB image the initial profile took 5.65 ms to produce the
base64 alone and 7.83 ms just to serialize that encoded string. Base64 using
the standard alphabet has no quotes, backslashes or control characters.
Serialize all metadata with Serde, then encode both binary fields directly
into the reserved response buffer. Preserve field order and null legends.

## In-memory serialization

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| real-small | 45 | 0.041 | 0.019 | -52.3% |
| frame | 45 | 1.929 | 0.711 | -63.1% |
| large | 45 | 3.957 | 1.487 | -62.4% |
| limit | 45 | 14.092 | 4.913 | -65.1% |

Median process peak at the size limit fell from 44.11 to 22.73 MiB.
This measures response serialization with resident input. It excludes
downloading, image generation, Python conversion and transport. The desktop
binary response path is unchanged.

## Reproduction

1. Compile the original and updated method together on Rust 1.99.1 with
   weather-core dependencies locked at ae4c1ab3, optimization level 3,
   thin LTO and one codegen unit. Use the same frame for both calls.
2. For real-small, frame and large use 23,155, 1,347,763 and 2,803,785 image
   bytes with no legend, an 8 KiB legend and a 32 KiB legend respectively.
   The inputs here were generated radar PNGs, including a rendered MF94
   scan for real-small. Serialization treats them as opaque bytes. For the
   limit use 8 MiB of 0x85 and a 128 KiB legend. Fill legends with 0xa9.
   Include a quoted Unicode label and a valid time.
3. Compare the complete returned strings before timing. Use `Instant` and
   `black_box`, alternating order on successive pairs. Discard three warmup
   pairs, record 45 more, and exclude destruction of the returned string.
   For the memory check run each method in three fresh processes, ten
   successive limit calls per process. Report the median Windows peak
   working set, including the input buffers.
4. Compare image lengths 0 through 1024 with bytes `(37 * index) % 256`.
   At every length test an absent legend, an empty one and one containing
   the first half of the image. All 3,075 additional cases matched the
   old response byte for byte. Run
   `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib radar_mosaic`
   for the metadata escaping, padding and optional legend regression test.
