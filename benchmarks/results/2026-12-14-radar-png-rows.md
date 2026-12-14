# Decode numeric radar PNG rows

Windows x64, Intel Core i5-1235U, Node 24.12.0, project TypeScript targeting ES2022.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

The 4,096-pixel MF94 frame has 3,404 Up rows, 238 Sub, 107 Average and
347 Paeth. An initial profile spent about 51 ms reversing filters and 43 ms
inflating bytes. Dispatch once per row and retain only the neighbours the
filter needs. The first row uses zero for absent pixels above it. The filter
byte stays in place for gate sampling.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| mf94-1024 | 11.527 | 8.998 | -21.9% |
| mf94-1024-rows | 5.240 | 2.325 | -55.6% |
| mf94-2048 | 50.319 | 32.855 | -34.7% |
| mf94-2048-rows | 27.044 | 9.248 | -65.8% |
| mf94-4096 | 150.013 | 98.103 | -34.6% |
| mf94-4096-rows | 91.236 | 36.577 | -59.9% |

Cases ending in `-rows` measure only the reconstruction loop. The other
cases measure the entire `await decodeRadarValues(blob)`, including deflate,
metadata validation and row reconstruction. Medians are independent. SHA-256
digests of decoded rows and metadata matched for each size. The synthetic
tests also cover None, first-row predictors, edge widths, modulo arithmetic,
multi-part IDATs and malformed rows. A packed four-byte Up implementation
had inconsistent results, so the change uses simple byte operations.

## Reproduction

Transpile both revisions to ES2022 with the installed frontend TypeScript.
Time the same inputs in one Node process with performance.now(), alternating
which revision runs first each iteration. Exclude module loading, fixture setup
and output comparisons. Discard four warmups per version, then take the median
of 28 calls per version per case. Machine load varied, so absolute times can
change. These CPU-side timings exclude network, map drawing and UI work.

To make the three inputs, place the following temporary test at the bottom
of `rust/weather-core/src/nexrad_level2/tests.rs` on the base revision and
run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib export_mf94`.
The test writes the files in the weather-core crate directory.

```rust
#[test]
fn export_mf94() {
    let site = crate::radar_sites::sites().iter().find(|s| s.id == "MF94").unwrap();
    let bytes = include_bytes!("../../resources/mrrl_mf94_20261111_100933.ar2v");
    let volume = decode_volume(bytes, site, None).unwrap();
    let cut = &volume.cuts[&(MomentKind::Reflectivity, "a")];
    let palette = palette_for("reflectivity");
    for pixels in [1024, 2048, 4096] {
        let opts = RenderOptions { pixels, ..Default::default() };
        let (_, png) = render::render_with_options(&cut.sweep, site, &palette, opts).unwrap();
        std::fs::write(format!("mf94-{pixels}.png"), png).unwrap();
    }
}
```

Read each file once as `new Blob([readFileSync(file)])` and reuse it for
both decoders. Add a timer immediately around the row loop after
`await inflate(...)` for the nested measurements. Compare the arrays
after the call, including the filter bytes.

| Side | PNG bytes | File SHA-256 |
| ---: | ---: | --- |
| 1024 | 21755 | 22257182872712647e618af1f55b4cf6e6b125f4611b6aec88eee8011f47df71 |
| 2048 | 60523 | dc0b14bd4856106f0680e132102779c962b176b559a28b38519b7a4be2e43ac8 |
| 4096 | 182674 | ede489c6f1a2dcd38dfbfc71fa62c6e7cbeebbe8639fb68e9846796c813325fc |

Run `npx --no-install vitest run src/map/radarValues.test.ts src/map/pngImages.test.ts`
from the frontend directory to check the committed regression cases.

## Samples in milliseconds

```text
base mf94-1024 11.755 18.422 9.892 11.005 11.990 10.383 10.974 14.023 16.127 13.724 11.299 23.111 10.238 10.184 22.728 10.517 23.149 10.369 10.354 10.711 26.542 11.183 10.717 12.181 26.292 11.259 26.192 12.882
loops mf94-1024 24.203 10.872 11.279 9.155 7.450 8.791 9.078 14.204 9.402 9.564 7.286 11.498 14.201 9.729 10.527 10.563 7.370 8.918 7.514 7.556 8.328 7.652 7.488 6.775 8.719 8.323 8.601 9.945
base mf94-1024-rows 4.866 12.644 4.873 3.804 4.879 5.238 4.873 5.793 5.563 5.325 5.047 14.504 5.094 4.940 11.274 5.375 11.828 5.045 4.856 5.242 14.044 5.214 5.241 4.370 12.144 5.070 12.816 6.346
loops mf94-1024-rows 9.556 4.188 4.456 4.647 2.263 2.085 2.433 2.960 2.199 2.900 2.270 2.319 8.270 4.722 4.505 4.465 2.113 2.103 1.940 2.144 2.131 2.139 2.124 2.332 2.100 2.107 2.704 2.417
base mf94-2048 39.581 49.799 52.109 56.734 50.838 49.037 55.998 51.410 49.139 51.739 36.936 46.585 40.298 51.679 43.727 58.039 54.298 52.704 55.218 52.492 42.397 38.106 48.249 182.491 46.915 41.331 39.971 68.193
loops mf94-2048 34.231 30.622 39.062 30.054 34.775 26.475 32.469 34.448 34.032 29.012 33.698 26.636 30.407 32.625 33.087 34.722 35.650 27.604 33.085 34.118 34.701 28.629 28.281 30.704 38.123 33.457 31.650 32.487
base mf94-2048-rows 21.162 25.581 26.127 28.823 27.763 25.950 29.405 27.113 27.175 31.321 19.209 29.430 21.375 30.926 20.711 31.474 29.181 26.976 28.622 31.291 21.117 19.327 23.242 149.169 22.789 20.642 20.013 45.927
loops mf94-2048-rows 9.239 9.050 9.911 11.429 8.692 9.089 8.674 9.015 9.530 10.487 8.624 9.323 13.015 8.919 9.287 9.030 8.600 8.889 9.098 10.081 9.457 8.591 10.557 10.013 9.938 9.613 9.257 9.219
base mf94-4096 146.250 157.552 141.597 177.665 148.740 159.711 141.618 168.015 151.286 147.304 141.037 168.047 140.918 135.825 132.157 143.657 143.509 166.729 163.545 145.034 158.586 164.008 154.541 159.815 141.233 164.018 145.770 161.430
loops mf94-4096 99.302 110.426 87.436 100.486 106.916 113.009 106.940 130.279 139.676 97.301 90.670 100.599 95.410 90.547 86.747 97.021 100.020 110.598 103.842 94.071 116.379 98.906 93.017 95.578 86.908 93.537 87.627 86.308
base mf94-4096-rows 84.705 92.252 83.341 97.522 96.497 93.224 83.696 97.502 88.710 95.809 89.513 90.746 82.218 88.064 83.587 92.138 91.727 91.839 88.404 93.564 100.842 95.532 85.636 94.555 80.069 90.092 83.853 100.649
loops mf94-4096-rows 36.395 35.294 35.993 37.579 36.029 36.576 38.249 41.454 63.096 36.045 40.486 33.754 35.919 36.853 36.552 36.888 35.052 38.132 38.755 40.821 36.740 36.581 35.988 38.827 36.181 36.578 36.363 34.865
```
