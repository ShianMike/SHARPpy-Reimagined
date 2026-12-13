# Level III radar message buffers

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
The cases use the same synthetic NIDS builder as the native decoder tests.

In an initial profile, unpacking a zlib stream took about 1.7 ms of a
2.4 ms decode. The original function copied each completed frame to its
output and copied that output again to read the product. Buffer writes
straight into the output with a checkpoint for partial streams and borrows
raw input. Final also reads the message in place and builds the header and
expanded BZip2 body together.

| Case | Base ms | Buffer ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| zlib | 1.112 | 0.748 | 0.918 | -17.4% |
| zlib-velocity | 1.806 | 1.543 | 1.225 | -32.1% |
| bzip-velocity | 5.672 | 6.087 | 5.573 | -1.7% |
| raw-velocity | 0.819 | 0.562 | 0.244 | -70.2% |

Each synthetic product has 720 radials of 1,200 gates. The zlib case
measures just frame unpacking. Velocity includes the product parser. The
nested BZip2 case is dominated by the codec and its small timing difference
is within observed variation. The raw case bypasses compression.

The base and final decoders agreed on 117 inputs including raw messages,
concatenation, truncation, corruption and nested compression. Comparison
included gate bytes, timestamps, angle and calibration bits, metadata
and returned errors. Run the committed tests with
`cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib radar_level3`.

## Reproduction

Run order was base, buffer, final, final, buffer, base. Each process used
two warmups and 17 timed calls per case. Medians pool the repeated processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. The inputs are synthetic Level III velocity products.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run using the same CPU allocation.

```sh
cargo test --locked --release --manifest-path rust/weather-core/Cargo.toml --lib measure_nids5 -- --ignored --nocapture
```

```rust
// In the tests module at the end of rust/weather-core/src/radar_level3.rs
#[test]
#[ignore]
fn measure_nids5() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..19 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let mut vel_thr = [0_i16; 16];
    vel_thr[..3].copy_from_slice(&[-635, 5, 254]);
    let data: Vec<Vec<u8>> = (0..720)
        .map(|i| {
            (0..1200)
                .map(|j| {
                    if j > 1000 {
                        0
                    } else {
                        ((i / 6 + j / 8) % 251) as u8
                    }
                })
                .collect()
        })
        .collect();
    let rays: Vec<_> = data
        .iter()
        .enumerate()
        .map(|(i, v)| (i as i16 * 5, 5i16, v.as_slice()))
        .collect();
    let vel = build_synthetic_nids("TLX", 99, 5, (120 << 5) | 2, vel_thr, &rays, false);
    let bzip = build_synthetic_nids("TLX", 99, 5, (120 << 5) | 2, vel_thr, &rays, true);
    let (_, _, skip) = parse_wmo_header(&vel);
    let body = strip_end_bytes(&vel[skip..]);
    let raw = zlib_decompress_all_frames(body).unwrap();

    let shot = decode_level3(&vel).unwrap();
    assert_eq!(shot.radials.len(), 720);
    assert_eq!(shot.nbins, 1200);
    time("zlib", || {
        zlib_decompress_all_frames(black_box(body)).unwrap()
    });
    time("zlib-velocity", || decode_level3(black_box(&vel)).unwrap());
    time("bzip-velocity", || decode_level3(black_box(&bzip)).unwrap());
    time("raw-velocity", || decode_level3(black_box(&raw)).unwrap());
}
```

## Samples in milliseconds

```text
l3-base zlib 1.7073 1.1487 1.0840 1.0441 1.1177 1.1521 1.1078 1.0877 1.0950 1.0190 1.1677 1.1905 0.7677 1.0017 1.0983 1.1040 1.0737
l3-base zlib-velocity 1.8049 1.5613 1.6013 1.8922 1.8843 1.5674 1.5020 1.5368 1.7162 1.4981 1.5300 1.6077 1.8766 1.8203 1.8259 1.7504 1.7747
l3-base bzip-velocity 5.6860 5.4565 6.3742 5.4928 5.5074 7.9298 5.5283 5.5344 5.5453 5.4307 5.4486 5.7656 5.5985 5.6576 5.6274 5.7321 6.8132
l3-base raw-velocity 0.8648 0.7862 0.7659 0.7696 0.7733 0.7644 0.7669 0.7615 0.7486 0.7665 0.7420 0.7795 1.1685 0.7803 0.7861 0.8116 0.9460
l3-buffer zlib 0.7065 0.7910 0.6821 0.8079 0.6858 1.0279 0.7467 0.8393 0.7231 0.7779 0.7004 0.7796 0.7006 0.7966 0.6769 0.7874 0.6740
l3-buffer zlib-velocity 1.5847 1.7719 1.8477 1.8901 1.7164 1.5727 1.6088 1.5147 1.4056 1.1836 1.3427 1.4320 2.1448 2.1119 1.6142 1.4581 1.4981
l3-buffer bzip-velocity 5.5892 5.3183 6.0714 5.5270 5.3570 6.3259 5.7234 5.9402 5.1909 5.6272 6.6151 8.7277 5.7653 6.0137 5.8560 7.4544 6.3062
l3-buffer raw-velocity 0.5268 0.5784 0.4875 0.5369 0.4953 0.5129 0.4833 0.5224 0.4895 0.6115 0.5054 0.5852 0.5732 0.5928 0.6389 0.5758 0.6551
l3-view zlib 0.9394 0.9554 0.9574 1.4353 0.9699 1.0173 0.9971 1.0136 1.0349 1.0167 0.9192 0.9710 0.9471 0.9498 0.9177 0.9197 0.9367
l3-view zlib-velocity 1.4654 1.3910 1.1907 0.9994 1.3046 1.2660 1.2376 1.2103 1.2132 1.1663 0.9369 0.7768 1.2639 1.9449 1.5102 1.2490 1.2623
l3-view bzip-velocity 5.5338 5.4171 6.0660 7.8700 5.4387 6.2653 5.5551 5.3312 6.0926 5.4541 5.3877 5.8296 5.6015 5.7018 5.4817 5.7662 6.0678
l3-view raw-velocity 0.2343 0.2831 0.2818 0.2490 0.2292 0.2436 0.2475 0.2314 0.2288 0.2332 0.2261 0.2258 0.2308 0.2319 0.2289 0.2234 0.2257
l3-view zlib 0.7270 0.8503 0.7243 0.8512 0.7317 0.8459 0.7366 0.8452 0.7567 0.8663 0.7678 0.8648 0.9476 0.8571 0.7753 0.8739 0.7704
l3-view zlib-velocity 1.1493 1.2628 1.2899 1.0852 1.1481 1.2533 1.2504 1.4631 1.3469 1.1692 1.1147 1.2801 1.0122 1.0774 1.1945 1.1853 1.0115
l3-view bzip-velocity 5.5380 6.3426 5.4845 5.3881 6.2192 4.5338 5.0704 6.4349 5.5906 4.7847 5.9614 6.7138 5.9791 5.5029 4.3236 5.4632 6.4343
l3-view raw-velocity 0.3076 0.2932 0.2865 0.2569 0.2320 0.2515 0.2425 0.2442 0.2427 0.2518 0.2460 0.2593 0.2453 0.2507 0.2428 0.2473 0.2761
l3-buffer zlib 0.9051 0.6812 0.7931 0.6781 0.7885 0.6692 0.7612 0.6519 0.7817 0.7024 0.7729 0.6626 0.7615 0.6856 0.7812 0.6687 0.7491
l3-buffer zlib-velocity 1.8244 1.5918 1.5466 1.5197 1.5395 1.5737 1.5183 1.4881 1.4645 1.5764 1.4280 1.7190 1.5284 1.4934 1.5378 1.5193 1.6092
l3-buffer bzip-velocity 6.0538 6.5015 6.3032 6.5328 6.2933 5.8854 6.8245 6.3948 6.8948 5.9849 5.4864 5.8130 6.1021 6.1085 6.3419 6.1638 6.2889
l3-buffer raw-velocity 0.6634 0.5588 0.5479 0.5661 0.5720 0.9072 0.5817 0.6168 0.6282 0.5872 0.5134 0.5468 0.5469 0.5452 0.5850 0.5418 0.5090
l3-base zlib 1.1621 1.4946 1.2955 1.0022 2.1390 1.5387 1.4863 1.0781 1.1660 0.9628 1.1154 0.9816 1.3008 1.3201 1.2946 0.9569 1.1044
l3-base zlib-velocity 1.8577 1.8831 1.8838 2.4962 2.5362 1.6251 1.8065 1.7377 1.8391 1.5857 1.8472 1.9704 2.3540 1.6289 1.8473 1.7346 1.8549
l3-base bzip-velocity 5.5904 6.3789 7.2919 6.2056 5.7920 6.1150 4.5326 5.7892 5.7824 6.0283 6.1684 5.8881 5.6515 5.4638 5.5477 5.5921 6.0885
l3-base raw-velocity 0.8431 0.9272 0.9286 1.0684 1.0356 1.1160 0.9794 1.0316 0.9033 0.8917 0.7394 1.1962 0.8257 0.8421 0.7663 0.8492 0.7817
```
