# Pressure contours and pressure centers

The global frame took 154.4 ms in the initial profile. Pressure line generation
took 36.1 ms, including 15.2 ms smoothing. Center detection with conversion
took 84.1 ms and thickness lines took 22.7 ms. These stage medians were
measured separately over eight calls after two warmups.

The two pressure computations read the original grid independently. Run them
in the existing Rayon pool while detached from the interpreter. Preserve
sequential evaluation for non-pressure fields, grids below 65,536 cells and
single-worker pools. Only the calling thread builds the returned dictionaries.
If a large pressure frame fails during contour generation, its parallel center
calculation can still run to completion before the same error is returned.

## Full frame time with four workers

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| gfs-pressure | 14 | 119.895 | 93.312 | -22.2% |
| gfs-pressure-and-thickness | 14 | 158.952 | 122.984 | -22.6% |
| regional-pressure | 14 | 26.556 | 21.514 | -19.0% |
| regional-pressure-and-thickness | 14 | 33.736 | 27.736 | -17.8% |
| small-pressure | 14 | 2.455 | 2.345 | -4.5% |
| small-pressure-and-thickness | 14 | 2.952 | 2.949 | -0.1% |

Small cases run sequentially on both sides. A separate one-worker run on all
six inputs showed median changes between -1.6% and +4.9%. No speedup is
claimed on that path.

## Memory and concurrency

Concurrent processing can overlap temporary allocations. For eight successive
global pressure-and-thickness calls in each fresh process, the median Windows
peak working set across three processes per version was 112.30 MiB before
and 112.63 MiB after. In a separate local experiment that also included
earlier smoothing, path and center optimizations, the same change reduced
time from 62.19 to 48.97 ms and increased the peak from 73.23 to 83.73 MiB.
These process-level measurements include the runtime and input arrays.
Actual memory cost depends on the grid and available workers.

## Reproduction

- Build both versions of `map_contour_bindings` as modules in one Rust
  release driver using the locked dependencies from ae4c1ab3, thin LTO and
  one codegen unit. Register each module with PyO3 and invoke
  `map_contour_frame` with the same arrays. Set `RAYON_NUM_THREADS=4` and
  `OPENBLAS_NUM_THREADS=1`.
- Use row-major f64 grids of 721 × 1440, 360 × 720 and 128 × 240 cells for
  gfs, regional and small respectively. These are synthetic cases. Use
  `1010 + 9 sin(0.011 x) + 5 cos(0.007 y)` for pressure and optionally
  `540 + 12 sin(0.009 x) + 14 cos(0.013 y)` for thickness using zero-based
  column x and row y. Use global bounds (-180, 180, -90, 90), mslp, hPa,
  forecast hour zero and a 4 hPa interval. Keep the default thickness interval.
- Check equality of the complete returned dictionaries. Alternate call order
  within successive pairs. Time each call with `Instant` through the return
  of the dictionary, excluding input generation and output destruction.
  Discard two warmup pairs and report medians of 14 more pairs.
- Run the Rust `map_contour_bindings` tests, including the one- and two-worker
  comparison with a missing-data region and a closed high. The focused test
  build also included contours, pressure smoothing, centers and isobar paths.
