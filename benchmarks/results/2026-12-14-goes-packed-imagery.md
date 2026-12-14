# GOES packed satellite samples

A 5,000 × 3,000 image with 16-bit CMI and byte DQF uses 45 MB for those
two raw buffers. Two f64 arrays would take 240 MB, excluding per-read
scratch memory. Keep the raw buffers and scale at sampling time. The axes
still need all coordinates for the nearest-cell search. A profile before
this change spent roughly 80 ms expanding imagery and flags on a small
visible frame.

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| visible-260000 | 24 | 147.584 | 46.537 | -68.5% |
| visible-4000000 | 24 | 470.564 | 375.509 | -20.2% |
| infrared-1200000 | 24 | 295.519 | 255.509 | -13.5% |

These are elapsed medians from in-memory NetCDF4 payload to PNG, including
HDF5 decoding, projection, colour mapping and encoding. Labels give the
channel and the output pixel cap. Two runs of 14 and 10 pairs are pooled.
Absolute times varied under host load. Small visible frames improved by
66–69% in the individual runs, large visible frames by 20–28% and infrared
by 15–17%. The renderers used up to four workers each and ran sequentially.

## Reproduction

Generate deterministic NetCDF4 inputs with the existing fixed-grid fixture
conventions. Use a 5,000 × 3,000 uncompressed visible image and a
2,500 × 1,500 infrared image with zlib level 1. Build float x and y axes
with inclusive endpoints of −0.148 to 0.065 and 0.15 to 0.008 radians,
respectively. Set perspective height to 35,786,023 metres, projection origin
to −75 degrees and sweep axis to x.

Write CMI as signed 16-bit samples with the unsigned attribute set to true.
For zero-based row r and column c, use (7r + 13c) modulo 1001. Write 32767
as fill wherever (19r + 11c) modulo 997 is zero. Apply source scale and
offset of 0.001 and 0 for visible or 0.125 and 185 for infrared. Use unsigned
byte quality flags. For (5r + c) modulo 113 equal to 0, 1 or 2, write 255,
2 or 1 respectively. Write zero elsewhere. Set fill to 255.

Call `render_goes_frame` with `FRAME_BOUNDS` and the caps above. Alternate
the order of the main and modified function for consecutive pairs. Exclude
three warmup pairs per process. Use release optimization and time through
function return with `std::time::Instant`. Compare PNG bytes, coverage and
source resolution separately. Check float imagery, byte imagery, y sweep
and absent DQF as well.

The local differential comparison matched 38,530,716 samples including
coordinates across five files. Six full output comparisons were identical.
Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib satellite`
for packed layout, scaling, fill tolerances and mask handling.
