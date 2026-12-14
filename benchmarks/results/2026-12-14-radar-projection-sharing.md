# Concurrent radar projections

The renderer stores one bearing and one range per pixel. The original cache
unlocked before projecting, so a second request could compute the entire grid
while the first request was still working. A counter at the grid allocation
confirmed one, two and four builds for one, two and four concurrent cold
requests in all three profiling runs at 768 pixels. In the four-request case
the median cold batch took 238 ms versus 20 ms warm.

Use one initialization slot per exact site, bounds and dimensions. Neither the
calculation nor the wait holds the shared cache lock. Clearing drops pending
slots as well as ready entries. A detached build can still serve its original
callers but cannot publish over a newer build. Completed entries keep the
two-entry limit and the 128 MiB buffer budget.

## Elapsed time per batch

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| cold-1x1024 | 15 | 191.858 | 189.029 | -1.5% |
| warm-1x1024 | 15 | 21.202 | 20.897 | -1.4% |
| cold-2x1024 | 15 | 245.802 | 206.476 | -16.0% |
| warm-2x1024 | 15 | 20.110 | 20.643 | 2.7% |
| cold-4x1024 | 15 | 451.084 | 247.928 | -45.0% |
| warm-4x1024 | 15 | 42.782 | 42.313 | -1.1% |
| cold-1x768 | 13 | 107.739 | 108.616 | 0.8% |
| warm-1x768 | 13 | 8.293 | 8.104 | -2.3% |
| cold-2x768 | 13 | 129.385 | 107.502 | -16.9% |
| warm-2x768 | 13 | 11.309 | 11.305 | -0.0% |
| cold-4x768 | 13 | 224.810 | 126.008 | -43.9% |
| warm-4x768 | 13 | 19.831 | 20.663 | 4.2% |

Here `cold-4x1024` is a batch of four simultaneous 1024 × 1024 renders starting
with an empty projection cache. It needs one 8 MiB pair of geography arrays
instead of four pairs totalling 32 MiB. This is a buffer calculation only.
PNG output, palette mapping and gate sampling remain separate for each request.
Single requests and warm batches showed small changes in both directions.
Concurrency depends on the caller. These measurements do not predict a gain
for sequential or cross-process requests.

## Reproduction

- Build the baseline (ae4c1ab3) and this revision as separate Rust modules in a
  single release driver with the locked weather dependencies, optimization
  level 3, one codegen unit and thin LTO. Run on the same host.
- Decode the repository fixture `mrrl_mf94_20261111_100933.ar2v` for reflectivity
  before timing. Set each radial elevation to the sweep elevation. Use MF94
  at -22.27611, 166.45278 and `australian_reflectivity.palette.json` with a
  zero floor. Use default bounds and a square side of 768 or 1024 pixels.
- For each batch spawn one, two or four scoped threads. Release them together
  using a barrier. Each calls `polar_radar::render_with_options` on the shared
  input. Time through joining the last thread with `Instant`. Include thread
  creation. Clear the projection cache before each cold batch and leave it
  populated for warm batches. Alternate the order of the two implementations
  each pair. Discard three warmups then report the medians above.
- Compare every returned PNG byte for both cold and warm batches outside
  timing. Both sizes matched. Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib polar_radar`
  to check shared ownership, independent keys, invalidation, eviction and the
  byte cap.
