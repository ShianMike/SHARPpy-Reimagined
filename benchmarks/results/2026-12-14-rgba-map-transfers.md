# Map pixel transfers for contour drawing and PNG encoding

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
The binding is unchanged by the preceding performance PRs.

The baseline reads and writes a dynamic array one byte at a time.
On a 2048 × 1024 image, profiling with the earlier contour changes
applied measured 11.51 ms to read, 23.19 ms to read and write, 3.42 ms
to draw in an existing buffer and 10.41 ms to encode an existing buffer.
This PR uses contiguous copies where possible, including cropped
scanlines. Other views retain logical channel order. The detached
drawing and PNG routines continue to use owned buffers.

The table below compares this PR independently against main. The draw
case includes reading, drawing and writing back. The PNG case includes
reading and encoding. Reverse and channel reverse one axis before the
read. All cases start with the decoded image and exclude interpreter
overhead.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| roundtrip | 16.924 | 3.219 | -81.0% |
| reverse | 138.273 | 2.293 | -98.3% |
| channel | 139.231 | 6.692 | -95.2% |
| draw | 24.089 | 10.255 | -57.4% |
| png | 15.677 | 8.037 | -48.7% |

With the earlier contour changes applied on both sides, the draw
case fell from 23.166 to 6.464 ms (72.1%) and PNG from 20.773 to
10.145 ms (51.2%). That separate comparison used four processes per
version, seven calls after two warmups per process, reversing the
order after the first four processes.

The 25 focused tests passed. A new regression checks crops, reversed
axes, empty images, and untouched padding. The same verification
fixture produced the same digest of drawn pixels and encoded PNGs
on both main and the combined version (`d756ceeeb463acff`).

For the base test only, add the original byte copies as local functions
inside the test below.

```rust
use numpy::ndarray::{ArrayViewD, ArrayViewMutD};
fn read_rgba(rgba: ArrayViewD<'_, u8>) -> Vec<u8> {
    rgba.iter().copied().collect()
}
fn write_rgba(mut rgba: ArrayViewMutD<'_, u8>, pixels: Vec<u8>) {
    for (dst, byte) in rgba.iter_mut().zip(pixels) {
        *dst = byte;
    }
}
```

## Reproduction

Run order was base, final, final, base. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 5 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_rgbamain -- --ignored --nocapture
```

```rust
// At the end of rust/sharpmod-rs/src/map_raster_bindings.rs
#[test]
#[ignore]
fn measure_rgbamain() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..7 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    use numpy::ndarray::{s, Array3};
    use sharpmod_weather::raster_png;
    let (h, w) = (1024usize, 2048usize);
    let mut img = Array3::from_shape_fn((h, w, 4), |(y, x, k)| match k {
        3 if (x + y) % 23 < 4 => 0,
        3 => 255,
        _ => ((x / 17 + y / 13) * 7 + 31 * k) as u8,
    });
    let field = numeric_grid::Buffer::Single(
        (0..w * h)
            .map(|i| 960.0 + ((i % w) / 7 + (i / w) / 9) as f32 * 0.24)
            .collect(),
    );
    let draw =
        |buf: &mut [u8]| map_raster::draw_contours(buf, &field, h, w, 4., [0x2b, 0x32, 0x43], 1.2);
    let png = |bytes: &[u8]| raster_png::encode(w as u32, h as u32, bytes, usize::MAX).unwrap();
    time("roundtrip", || {
        let pixels = read_rgba(black_box(img.view().into_dyn()));
        write_rgba(img.view_mut().into_dyn(), black_box(pixels));
        black_box(img[[10, 1, 0]])
    });
    time("reverse", || {
        read_rgba(black_box(img.slice(s![..;-1,..,..]).into_dyn()))
    });
    time("channel", || {
        read_rgba(black_box(img.slice(s![..,..,..;-1]).into_dyn()))
    });
    time("draw", || {
        let mut pixels = read_rgba(black_box(img.view().into_dyn()));
        draw(&mut pixels);
        write_rgba(img.view_mut().into_dyn(), pixels);
        black_box(img[[10, 1, 0]])
    });
    time("png", || png(&read_rgba(black_box(img.view().into_dyn()))));
}
```

## Samples in milliseconds

```text
plain-base roundtrip 19.3268 20.0849 15.9290 17.5297 17.0480
plain-base reverse 131.8405 134.3066 136.6463 139.9800 141.0419
plain-base channel 144.3126 139.4612 139.9301 143.2843 132.0774
plain-base draw 22.8515 23.5669 22.7877 24.2725 23.1612
plain-base png 16.9093 15.4314 22.4542 15.8062 14.4543
plain-fast roundtrip 4.2839 3.5122 3.4635 2.9898 3.3264
plain-fast reverse 2.9618 2.1778 2.1897 4.2321 2.4755
plain-fast channel 6.3429 6.5653 6.6934 6.9825 7.8491
plain-fast draw 10.6014 9.2707 10.2217 10.0840 10.1054
plain-fast png 8.8506 7.6922 7.7061 7.4224 8.0417
plain-fast roundtrip 2.6831 3.3907 2.9624 3.1109 2.4440
plain-fast reverse 2.5654 2.3957 1.9897 1.9175 1.7996
plain-fast channel 6.6904 6.7709 6.5851 7.7249 6.3315
plain-fast draw 10.7013 10.2889 10.1304 13.2085 11.7879
plain-fast png 7.9092 8.0370 8.0674 8.0372 8.3227
plain-base roundtrip 16.0305 17.1135 16.2668 16.8005 15.3462
plain-base reverse 127.1543 131.0808 148.4175 144.0462 139.8991
plain-base channel 140.3787 139.0009 137.4663 131.5219 128.0352
plain-base draw 26.3963 25.7751 25.6011 25.6198 23.9051
plain-base png 16.1342 15.5476 14.9648 17.4608 15.3265
```
