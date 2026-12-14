# Numeric grid copies and NumPy broadcasting

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).
These paths are unchanged by the preceding performance PRs.

The original dynamic iterator spent 34–38 ms expanding a single
row or column to a 2048 × 1024 field in the initial profile. The
middle version copies dense arrays directly and visits strided inputs
in logical rows. The final version reuses that code for broadcast
views, including zero-stride rows. Both versions keep scalar buffers
compact and preserve the existing ownership boundary.

| Case | Base ms | Row copies ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| contiguous | 8.732 | 1.670 | 1.860 | -78.7% |
| transposed | 67.870 | 18.349 | 17.202 | -74.7% |
| row | 33.426 | 35.318 | 1.903 | -94.3% |
| column | 34.095 | 34.959 | 1.751 | -94.9% |
| batch | 35.122 | 34.219 | 1.813 | -94.8% |

All timings use f32. The batch expands a 256-element column to
64 × 256 × 128. Expansion includes cloning the small input vector.
Scalar pass-through took about one clock tick and is omitted from the
table. The cases are single-threaded. This measures the owned-buffer
preparation step, excluding the interpreter and subsequent diagnostics.

Three Rust tests cover logical row order, shape semantics, nested
broadcasts, empty axes and preservation of negative zero and a NaN
payload. A separate comparison matched f64 bits for 3,200 layouts
including reversed axes, transposes, stepped views and broadcasts.

## Reproduction

Run order was base, rows, final, final, rows, base. Each process used `RAYON_NUM_THREADS=4`,
two warmups and 9 timed calls per case. Medians pool both processes for
each version. Timing includes internal allocations and excludes fixture setup
and output drop. These are synthetic CPU measurements.

The measurements used an isolated Rust driver compiled with the crate's
locked release dependencies, optimization level 3, one codegen unit and thin
LTO. To repeat through Cargo, place this test in the indicated module on
each revision and run with `RAYON_NUM_THREADS=4` and the same environment.

```sh
cargo test --locked --release --manifest-path rust/sharpmod-rs/Cargo.toml --lib measure_layout -- --ignored --nocapture
```

```rust
// In rust/sharpmod-rs/src/numeric_grid.rs
#[test]
#[ignore]
fn measure_layout() {
    use std::{hint::black_box, time::Instant};
    fn time<T>(name: &str, mut run: impl FnMut() -> T) {
        for i in 0..11 {
            let t = Instant::now();
            let output = black_box(run());
            let elapsed = t.elapsed();
            if i >= 2 { eprintln!("{name} {elapsed:?}"); }
            drop(output);
        }
    }
    let (w,h)=(2048,1024);
    let data:Vec<_>=(0..w*h).map(|i|(i%961) as f32/3.).collect();
    let view=ArrayViewD::from_shape(IxDyn(&[h,w]),&data).unwrap();
    time("contiguous",||materialize(black_box(view.view())));
    time("transposed",||materialize(black_box(view.t())));
    let vector:Vec<_>=data[..w].to_vec();
    time("row",||expand(&[h,w],&[w],black_box(vector.clone())));
    time("column",||expand(&[h,w],&[h,1],black_box(vector[..h].to_vec())));
    time("batch",||expand(&[64,256,128],&[1,256,1],black_box(vector[..256].to_vec())));
    time("scalar",||expand(&[h,w],&[],black_box(vec![3.0f32])));
}
```

## Samples in milliseconds

```text
buffer-base contiguous 7.4215 13.9979 15.7335 14.3128 11.2613 11.3397 10.1916 10.7851 10.5701
buffer-base transposed 74.4353 72.0923 72.2754 93.8792 76.1308 83.0785 61.4763 56.1279 46.0455
buffer-base row 35.7442 35.9902 33.2051 33.1084 32.6169 32.1488 32.0468 32.7800 32.1661
buffer-base column 35.3563 36.2253 34.5701 35.9124 34.2781 33.1652 33.5677 35.5415 33.2845
buffer-base batch 36.5034 34.1784 35.0259 36.3877 34.6604 34.2978 35.2187 34.4129 34.1758
buffer-rows contiguous 1.9896 1.5603 1.4308 1.3893 1.4008 1.5950 2.1273 1.6707 1.5415
buffer-rows transposed 19.2040 16.9458 19.4227 20.2753 21.8037 20.4543 16.0513 21.6840 23.4364
buffer-rows row 39.3218 36.2239 34.6481 35.5217 36.2686 35.2488 36.7208 33.9135 35.3874
buffer-rows column 34.1733 33.9936 35.9745 34.7032 34.4781 33.3187 32.7094 33.6477 33.1497
buffer-rows batch 32.1498 32.2564 33.2874 34.3129 32.7981 34.0530 33.4530 34.1248 36.2407
buffer-final contiguous 1.5845 1.4367 1.4155 1.9759 1.5390 1.4884 1.3985 1.2811 1.7442
buffer-final transposed 18.5137 18.5926 16.4614 16.3782 19.4855 16.2011 19.3124 16.5086 20.9862
buffer-final row 1.9004 2.0262 1.8496 1.7367 1.7393 2.0094 2.0028 2.0736 2.4232
buffer-final column 2.8363 2.6807 2.8320 1.8288 1.6723 1.5651 1.5728 1.8729 1.8550
buffer-final batch 1.6202 1.7013 1.5861 1.5880 1.9872 2.1198 2.0316 2.1294 2.6082
buffer-final contiguous 2.1015 1.9899 2.2915 2.0494 2.1760 3.5983 2.8336 2.3019 1.6033
buffer-final transposed 17.4306 16.9725 15.0682 16.6611 16.2888 17.7931 18.3058 15.0634 19.8324
buffer-final row 1.9057 1.8405 1.8803 1.8459 1.9877 1.9216 1.8563 2.1092 1.8637
buffer-final column 1.5292 1.5493 1.6028 2.0664 1.8393 1.8785 1.5760 1.5552 1.5647
buffer-final batch 1.8082 2.2060 1.8175 1.6136 1.7703 1.6124 1.6225 1.8799 1.8338
buffer-rows contiguous 2.0465 1.7314 1.8877 1.4337 1.7969 1.6696 1.6755 1.7870 1.4721
buffer-rows transposed 16.3052 17.8748 15.4816 15.8174 16.0054 19.2250 17.6905 17.8546 18.8241
buffer-rows row 34.1186 37.0192 34.1231 34.6123 37.1481 34.4784 36.9000 32.9460 34.3645
buffer-rows column 35.6991 33.9618 35.2151 37.1919 37.8879 37.6136 36.7374 38.7286 35.6434
buffer-rows batch 35.3139 34.5987 33.9109 34.3737 38.8610 34.8081 32.5548 38.1417 36.3959
buffer-base contiguous 7.4497 6.6683 8.5245 7.6539 8.4091 7.0836 7.5469 6.5503 8.9395
buffer-base transposed 89.6483 65.0576 63.3098 59.9379 57.6810 49.7588 67.6874 71.6797 68.0522
buffer-base row 32.2282 33.7357 34.3707 33.8676 33.6271 35.3548 39.9355 33.8415 33.2259
buffer-base column 32.5332 33.4750 33.3851 34.9413 32.8783 33.9114 32.3558 34.4593 36.6587
buffer-base batch 34.4119 34.9407 34.2773 36.4126 62.0576 54.2619 50.2994 39.5868 37.0468
```
