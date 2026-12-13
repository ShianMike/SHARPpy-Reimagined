# Level II radar archive decompression

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The 208,145-byte MF94 volume has 37 independent BZip2 streams. Profiling
put most of the time in unpacking the 3,609,088 record bytes. The decoder now
uses up to four contiguous groups, counting the calling thread. Each group
has a share of the existing limit. When it is too small the decoder drops
partial results and retries with the original shared limit. Plain data stays
borrowed and small inputs stay serial. The block index holds at most 1,024
slices. The parallel path trades temporary decompression buffers and more
CPU concurrency for lower latency.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| mf94-bzip2 | 31.026 | 13.767 | -55.6% |
| mf94-plain | 8.024 | 6.528 | -18.7% |
| mf94-full | 41.672 | 21.387 | -48.7% |

The plain control skips decompression. No change was made to parsing, so
its timing difference indicates run-to-run variation. The full case includes
decompression and parsing but excludes downloading, rendering and caching.
All 3,609,088 bytes and the three cuts with 552,960 returned gates matched
the base revision bit for bit on compressed and plain inputs. Truncation
and corruption checks also matched. Run the committed tests with
`cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib nexrad_level2`.

## Reproduction

Run order was base, final, final, base, final, base, base, final. Each process used
two warmups and 11 timed calls per case. Medians pool the repeated processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. The MF94 input is the bundled real Archive II volume.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run using the same CPU allocation.

```sh
cargo test --locked --release --manifest-path rust/weather-core/Cargo.toml --lib measure_archive5 -- --ignored --nocapture
```

```rust
// At the bottom of rust/weather-core/src/nexrad_level2/decode.rs
#[test]
#[ignore]
fn measure_archive5() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..13 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let bytes = include_bytes!("../../resources/mrrl_mf94_20261111_100933.ar2v").as_slice();
    let site = crate::radar_sites::sites()
        .iter()
        .find(|site| site.id == "MF94")
        .unwrap();
    let limit = 256 * 1024 * 1024;
    let expanded = unpack(&bytes[24..], limit).unwrap();
    let mut plain = bytes[..24].to_vec();
    plain.extend_from_slice(&expanded);
    let baseline = decode_volume(bytes, site, None).unwrap();
    let cut = &baseline.cuts[&(MomentKind::Reflectivity, "a")];
    assert_eq!(cut.sweep.radials.len(), 720);
    assert_eq!(cut.sweep.radials[0].values[3], 11.5);
    time("mf94-bzip2", || {
        unpack(black_box(&bytes[24..]), limit).unwrap()
    });
    time("mf94-plain", || {
        decode_volume(black_box(&plain), site, None).unwrap()
    });
    time("mf94-full", || {
        decode_volume(black_box(bytes), site, None).unwrap()
    });
}
```

## Samples in milliseconds

```text
mf94-base mf94-bzip2 33.8414 37.0019 39.5308 37.9175 37.1470 34.4938 31.8039 38.1284 29.5006 28.6431 30.7279
mf94-base mf94-plain 7.4017 7.1736 7.2224 7.9045 6.1881 6.9703 5.1961 6.0577 6.4305 6.2818 6.2542
mf94-base mf94-full 44.0941 36.7088 42.3638 47.3808 44.7754 38.7291 39.1940 42.7468 43.2409 40.9187 38.0228
mf94-par mf94-bzip2 13.5313 13.3095 14.7297 14.9259 17.5888 15.6440 14.6394 15.6244 16.5207 18.2836 18.4435
mf94-par mf94-plain 11.4684 7.4591 10.3306 10.0224 7.0069 11.1993 12.7649 12.1147 7.6828 7.8858 6.8423
mf94-par mf94-full 21.2642 24.0720 21.2827 21.4922 23.0868 21.8555 21.9159 24.7535 25.8533 25.6066 21.7931
mf94-par mf94-bzip2 14.0027 15.4215 16.6297 15.2344 15.5175 18.4056 19.4703 18.6817 16.2574 15.7201 16.7143
mf94-par mf94-plain 8.9660 7.7390 6.8394 7.2716 5.5513 6.1950 6.0636 6.6032 5.9927 5.8870 6.4572
mf94-par mf94-full 21.5862 20.5056 18.8887 19.5830 17.7328 18.2352 19.8965 20.1987 19.6708 22.1690 23.6999
mf94-base mf94-bzip2 28.7230 28.6701 32.1608 34.8262 30.6007 31.3051 29.5782 30.2686 30.3803 32.0200 31.9188
mf94-base mf94-plain 9.3540 8.3402 7.4316 8.4162 10.0998 13.4430 9.9946 15.3408 14.2637 12.3364 9.5541
mf94-base mf94-full 39.6471 39.5363 42.6709 52.5169 47.4242 46.3561 40.9795 35.6026 37.4532 36.9371 35.4618
mf94-par mf94-bzip2 12.1203 12.1166 13.1636 14.1788 14.5818 12.8197 13.0779 12.8210 12.6853 11.9840 13.0760
mf94-par mf94-plain 6.6428 5.8989 8.2385 5.5412 6.5979 6.6636 6.0987 6.6901 5.9580 5.6011 6.6997
mf94-par mf94-full 25.9899 20.2058 20.5428 27.8939 26.8346 23.9885 27.8234 30.7367 29.1728 27.0903 24.9025
mf94-base mf94-bzip2 30.4809 30.7473 28.4692 27.9688 27.8791 27.2798 27.6843 26.0531 25.5489 27.8448 27.7781
mf94-base mf94-plain 9.4678 5.2532 12.1571 13.4021 9.8385 7.1688 7.5838 9.1502 8.5454 7.0194 8.1823
mf94-base mf94-full 56.1443 52.0258 55.7435 51.9979 51.9215 51.1951 54.1670 59.6800 66.7521 68.0200 67.5611
mf94-base mf94-bzip2 37.8620 32.6937 32.7302 33.2731 32.4675 30.7007 29.2833 33.8448 35.8869 35.9928 37.8728
mf94-base mf94-plain 7.1556 8.8770 7.5791 8.5080 9.8744 7.7934 5.8779 9.5703 8.1443 6.3854 6.3682
mf94-base mf94-full 34.9353 34.4681 36.3531 32.3643 34.8512 39.2664 36.1201 38.3532 37.7752 40.8832 43.1962
mf94-par mf94-bzip2 11.7453 11.9811 12.1717 11.5854 12.4003 13.3512 12.2089 11.7222 12.0120 12.3135 12.0450
mf94-par mf94-plain 5.4987 5.0011 4.9743 6.2627 5.8326 4.9569 5.8644 4.9609 4.9081 5.9223 4.8866
mf94-par mf94-full 17.7262 16.9997 16.7049 17.9560 17.2149 17.5803 18.1355 18.9786 23.7851 20.2487 20.3469
```
