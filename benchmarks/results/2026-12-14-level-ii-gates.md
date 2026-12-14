# Level II gate calibration and ownership

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
The compression code is the base version in every case.

The archive parser originally cloned each gate vector into the selected
moment. Move transfers that vector exactly once per moment. Final also maps
8-bit codes through a 256-entry table for long rays. The positive scale
makes calibration monotone. If a finite code could overflow at either end,
the scalar loop checks only codes that occur. Short rays stay scalar.

| Case | Base ms | Move ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| mf94-plain | 4.733 | 3.410 | 3.428 | -27.6% |
| synthetic-dual | 25.722 | 13.931 | 10.123 | -60.6% |
| mf94-full | 30.609 | 29.489 | 29.285 | -4.3% |

The uncompressed synthetic case has three elevations of 720 radials each
with 1,840 reflectivity and 1,192 correlation gates per ray. The eliminated
copies account for 26,196,480 gate bytes in that case. The real MF94 file
has fewer gates. The full case also includes serial BZip2 decompression,
which dominates that measurement. No network or image rendering is timed.

Comparisons with the base revision matched all metadata and the bit
patterns of 552,960 returned MF94 gates on compressed and plain inputs and
6,549,120 synthetic gates. Tests cover both moments, exact sentinel values,
255 and 256 gates, longer rays and unused versus observed overflow codes.

## Reproduction

In one process, rotate the starting revision on each iteration with
three warmups and 24 timed calls per case. The table reports medians for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. MF94 uses the bundled real Archive II volume.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision, temporarily make `unpack` in `decode.rs` visible with `pub(super)` for fixture setup, and run with the same CPU allocation. For the move-only column retain the ownership changes and restore the base calibration loop.

```sh
cargo test --locked --release --manifest-path rust/weather-core/Cargo.toml --lib measure_gatefast5 -- --ignored --nocapture
```

```rust
// In rust/weather-core/src/nexrad_level2/tests.rs
#[test]
#[ignore]
fn measure_gatefast5() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..26 {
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
    let expanded = decode::unpack(&bytes[24..], limit).unwrap();
    let mut plain = bytes[..24].to_vec();
    plain.extend_from_slice(&expanded);
    let baseline = decode::decode_volume(bytes, site, None).unwrap();
    let cut = &baseline.cuts[&(decode::MomentKind::Reflectivity, "a")];
    assert_eq!(cut.sweep.radials.len(), 720);
    assert_eq!(cut.sweep.radials[0].values[3], 11.5);
    let when = OffsetDateTime::from_unix_timestamp(1_780_000_000).unwrap();
    let (day, millis) = volume_time_fields(when);
    let mut multi = b"AR2V0006.001".to_vec();
    multi.extend(day.to_be_bytes());
    multi.extend(millis.to_be_bytes());
    multi.extend(b"MF94");
    let angles = [0.5, 1.3, 2.4];
    multi.extend(build_vcp_record(&angles));
    for (el, &angle) in angles.iter().enumerate() {
        for ray in 0..720 {
            let data = (0..1840)
                .map(|i| ((ray * 37 + i * 19) % 256) as u8)
                .collect::<Vec<_>>();
            let moments = [
                build_moment_block(b"REF", 2125, 250, 2.0, 66.0, &data),
                build_moment_block(b"RHO", 1125, 250, 300.0, -60.5, &data[..1192]),
            ];
            multi.extend(build_msg31_record(
                &Msg31Spec {
                    site: b"MF94",
                    when,
                    el_num: el as u8 + 1,
                    status: if ray == 0 {
                        0
                    } else if ray == 719 {
                        2
                    } else {
                        1
                    },
                    az_num: ray as u16 + 1,
                    azimuth: 0.25 + ray as f32 * 0.5,
                    wobbly_el_angle: angle as f32,
                    lat: site.lat as f32,
                    lon: site.lon as f32,
                },
                &moments,
            ));
        }
    }

    time("mf94-plain", || {
        decode::decode_volume(black_box(&plain), site, None).unwrap()
    });
    time("synthetic-dual", || {
        decode_volume(black_box(&multi), site, None).unwrap()
    });
    time("mf94-full", || {
        decode::decode_volume(black_box(bytes), site, None).unwrap()
    });
}
```

## Samples in milliseconds

```text
base mf94-plain 4.247 6.431 4.514 6.165 5.250 5.830 4.780 5.158 4.686 5.671 4.582 4.983 4.370 5.876 4.605 4.866 5.989 4.301 5.436 4.443 4.380 4.527 3.992 4.685
move mf94-plain 3.550 3.042 2.982 4.425 3.993 3.413 4.605 3.049 3.160 3.815 3.406 3.625 3.120 3.987 3.284 3.750 2.957 3.035 3.533 2.882 4.052 3.225 4.063 2.761
final mf94-plain 3.431 3.272 3.727 4.243 4.153 3.530 3.613 3.424 3.271 3.727 4.252 3.642 3.240 3.420 4.562 3.079 3.302 3.651 2.967 3.967 2.938 3.127 2.793 3.016
base synthetic-dual 25.675 27.198 26.473 30.530 26.175 28.037 28.622 26.536 26.381 24.482 23.364 25.768 24.279 24.355 25.074 25.021 25.807 24.036 24.971 27.354 24.320 25.009 24.305 26.066
move synthetic-dual 14.186 14.082 19.239 19.968 14.869 17.087 14.694 14.072 13.301 12.315 13.306 14.822 13.201 13.117 13.776 13.786 12.257 13.033 13.930 12.775 13.931 14.856 13.754 14.443
final synthetic-dual 10.187 9.765 10.494 10.384 9.848 11.450 11.020 9.508 10.331 9.797 10.175 11.142 9.321 10.070 11.828 9.670 9.910 10.035 9.520 9.736 10.482 11.091 10.181 9.180
base mf94-full 31.067 31.677 30.157 28.701 30.549 29.582 31.944 31.797 28.375 31.629 28.182 30.944 29.664 48.054 48.324 37.231 32.116 29.803 30.669 30.961 28.360 28.349 29.845 28.957
move mf94-full 28.877 29.588 30.310 30.717 27.519 29.543 29.613 29.308 31.315 29.645 29.965 28.259 29.583 31.820 36.981 28.700 25.922 30.309 28.110 25.443 27.952 27.471 26.944 29.434
final mf94-full 28.490 30.271 27.718 29.023 30.147 30.461 29.377 29.558 28.745 29.081 27.464 28.988 29.758 28.211 45.086 27.196 29.829 30.121 29.193 27.008 31.895 28.529 29.673 32.446
```
