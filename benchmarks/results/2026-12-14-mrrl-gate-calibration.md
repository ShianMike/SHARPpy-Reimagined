# Australian and MRRL Archive II sweep selection

The bundled MF94 volume contains six cuts of 720 rays, each with 256
reflectivity gates. Only one cut is returned. Borrowing the packed samples
until selection avoids allocating and calibrating 921,600 unused f32 values
across 3,600 rays. The parser still validates all headers and gate ranges.

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| dense-8 | 40 | 3.619 | 2.593 | -28.3% |
| dense-16 | 40 | 4.915 | 2.656 | -46.0% |
| plain | 40 | 2.430 | 0.811 | -66.6% |
| compressed | 40 | 28.894 | 27.441 | -5.0% |

## Reproduction

Use the Australian reader on main and on this change. The release comparison
used Rust 1.99.1 with thin LTO, one codegen unit and the locked dependencies.
Keep the byte slices in memory. Alternate the two implementations within each
pair, reversing their order on successive pairs. Discard three warmup pairs,
record 40 pairs with `Instant`, and report elapsed medians. Pass inputs and
results through `std::hint::black_box` and drop each result after timing.

- For compressed, call `decode` on the bundled
  `mrrl_mf94_20261111_100933.ar2v` reflectivity volume. For plain, prepend
  the original 24-byte header to its expanded records before timing.
- For dense-8 and dense-16 use the existing Australian test builders with a
  720-ray single cut. Each 0.5 degree ray has 2,048 velocity gates at scale
  3.25 and offset 129. Use (167 × gate + 13 × ray number) modulo 256 or
  65,536, numbering rays from one and gates from zero.
- Compare all output gate bits, times, site and geometry separately. Run
  `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib australian_radar`.

The compressed case includes BZip2, which dominates its elapsed time. The
plain measurement isolates the record processing. Neither includes network
or rendering. The timings are for this change independently on main.
