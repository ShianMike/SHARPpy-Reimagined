# Decode REFS map layers into the final grid

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The initial profile on a 1,059 × 1,799 half-precision temperature grid
showed about 1 ms in Blosc and 9 ms in conversion and copying. Decode
little-endian bytes into the output array while applying the existing
scale. This avoids one intermediate grid of 7620564 bytes for each field.
A process-wide 256 KiB lookup table widens all possible binary16 inputs.
The half crate was already locked for benchmarks and is now a direct
runtime dependency. The codec and public array shapes are unchanged.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| pressure | 6.904 | 3.449 | -50.0% |
| temperature | 9.585 | 3.364 | -64.9% |
| wind | 9.775 | 3.112 | -68.2% |
| ptype | 7.562 | 2.642 | -65.1% |

Includes decoding a real Blosc stream generated from deterministic fields,
dtype conversion and scaling. Pressure is float32, temperature and wind
are binary16, and precipitation type is unsigned byte. The wind scale
converts knots to metres per second. No HTTP or map rendering is timed.

In an additional eight fresh processes the first temperature decode
including table construction took a median of 2.786 ms. The original
decoder ran first in each process (6.710 ms median), so cache state
differed. These samples are separate from the alternating comparison.

```text
base 16.9049 10.4810 11.4181 6.0866 6.5741 6.1254 6.8132 6.6063
final 8.0698 2.6630 3.5090 3.1463 2.6110 2.5936 2.8832 2.6893
```

All 7,620,564 output cells across the four workloads matched the original
decoder bit for bit. A separate comparison exercised every binary16 and
unsigned-byte pattern, plus float32 signed zeros, infinities, NaNs and
other bit patterns. Run the regression tests with
`cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib refs_zarr`
in the project environment.

## Reproduction

Alternated which version ran first in one process for each case with
three warmups and 26 timed calls per case. Results show the median for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision. On the base revision insert `&np` between `&blosc` and `black_box(bytes)` in the decoder call. Both versions use numcodecs 0.16.6 and CPython 3.11.14.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_zresults -- --ignored --nocapture
```

```rust
// At the bottom of rust/sharpmod-rs/src/model_map_fields/refs_zarr.rs
#[test]
#[ignore]
fn measure_zresults() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..28 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let np = PyModule::import(py, "numpy")?;
        let blosc = PyModule::import(py, "numcodecs")?.call_method0("Blosc")?;
        let mut samples = Vec::new();
        for (label, dtype, scale) in [
            ("pressure", "<f4", 1.0f32),
            ("temperature", "<f2", 1.0),
            ("wind", "<f2", KT_TO_MS),
            ("ptype", "|u1", 1.0),
        ] {
            let mut bytes = Vec::new();
            for i in 0..NY * NX {
                let index = ((i % NX) / 12 + (i / NX) / 7) % 231;
                match dtype {
                    "<f4" => bytes.extend_from_slice(&(99000.0 + index as f32 * 2.5).to_le_bytes()),
                    "<f2" => bytes.extend_from_slice(&(0x4400 + index as u16 * 9).to_le_bytes()),
                    _ => bytes.push((index % 5) as u8),
                }
            }
            let payload = blosc
                .call_method1("encode", (PyBytes::new(py, &bytes),))?
                .cast_into::<PyBytes>()?;
            samples.push((label, dtype, scale, payload));
        }
        for (label, dtype, scale, payload) in &samples {
            let bytes = payload.as_bytes();
            time(label, || {
                decode_blosc_f32(py, &blosc, black_box(bytes), dtype, *scale).unwrap()
            });
        }
        Ok(())
    })
    .unwrap();
}
```

## Samples in milliseconds

```text
base pressure 9.241 6.917 6.892 8.127 7.401 6.745 6.887 6.929 6.303 7.211 7.407 6.774 6.373 6.788 6.496 7.542 6.646 8.066 7.126 7.225 7.247 7.035 6.793 6.619 6.668 6.215
final pressure 4.200 3.886 3.352 4.064 3.394 3.600 3.516 3.156 3.356 3.068 3.452 2.905 3.150 3.329 3.596 3.469 3.147 2.988 3.594 4.503 4.072 2.787 3.662 3.829 3.412 3.446
base temperature 9.273 9.635 9.600 9.488 9.864 9.302 11.551 11.376 9.063 8.815 10.155 9.774 9.335 9.571 9.208 9.319 9.137 10.062 8.924 11.758 9.688 9.425 8.052 10.226 10.550 10.262
final temperature 3.743 3.132 3.105 4.166 2.860 3.416 4.292 3.356 3.277 2.675 3.313 3.623 2.876 3.019 3.057 3.599 2.741 3.249 4.009 3.372 3.232 3.732 3.501 4.057 4.293 3.620
base wind 9.913 8.415 9.335 8.866 9.847 10.025 9.879 10.115 9.114 9.571 9.426 9.486 10.463 9.746 10.163 9.838 10.512 9.818 9.614 9.176 9.726 9.950 10.157 9.370 9.803 9.469
final wind 2.729 3.743 3.140 2.890 3.167 3.100 3.062 3.238 3.036 2.703 2.757 3.646 3.449 3.284 3.757 3.109 3.115 3.175 2.860 2.942 3.296 2.871 3.282 3.437 3.012 2.794
base ptype 7.193 6.389 6.456 6.632 6.439 7.626 7.122 6.656 8.027 11.257 15.914 7.497 6.516 7.225 7.904 8.365 7.739 8.138 6.798 7.777 8.265 6.459 7.409 8.057 7.659 8.155
final ptype 2.367 2.181 3.458 2.251 2.142 2.546 2.110 2.983 3.405 3.408 3.346 3.406 2.720 2.570 2.507 3.009 3.486 2.727 2.404 2.448 2.532 2.272 2.996 2.822 2.670 2.613
```
