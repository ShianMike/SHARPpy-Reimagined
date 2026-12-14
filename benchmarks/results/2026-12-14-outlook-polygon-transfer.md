# WPC polygon response conversion

The original response path rounded every point, constructed nested JSON
values, serialized all of the geometry to text and parsed it back to native
lists. With 131,072 synthetic points the initial profile took 58.7 ms to
build the JSON values alone and 131.9 ms for the full response conversion.
An intermediate prototype moved the JSON arrays into the enclosing objects.
That saved about 30% on this large input but still converted every coordinate
to and from text.

The final Rust binding serializes metadata with the original keys and empty
ring arrays. It fills the rings directly through PyO3 in area order using the
existing four-decimal rounding rule. The provider parser still owns the
coordinate and geometry limits.

## Complete response conversion

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| full-256 | 19 | 0.158 | 0.026 | -83.2% |
| full-4096 | 19 | 2.462 | 0.172 | -93.0% |
| full-32768 | 19 | 34.494 | 3.256 | -90.6% |
| full-131072 | 19 | 125.711 | 31.916 | -74.6% |

The number after full is the total point count. These medians cover the
conversion of a resident layer into the object returned by the binding.
They exclude fetch, GeoJSON parsing, downstream transport and map rendering.
For three successive conversions of the largest layer, median Windows
process peak working set across three fresh processes per version fell
from 60.29 to 45.98 MiB.

## Reproduction

- In a Rust release driver with the locked dependencies, CPython 3.11.14,
  one codegen unit and thin LTO, run the original conversion at ae4c1ab3
  and `wpc_outlook_response` in the same interpreter. Use the same shared
  `OutlookLayer` and imported JSON module. Pass ero, Unix epoch and no day
  or discussion for the timed inputs.
- Create four synthetic areas indexed 0 through 3, one ring per area.
  For N total points each ring has M = N / 4 points. For zero-based
  i below M - 1, set t = 2π i / (M - 1). Use longitude
  -92 + (area + 1) cos(t) and latitude 36 + 3 sin(t). Repeat the first
  point at the end to exercise the transfer as provided.
- Compare the returned dictionaries directly and compare their JSON dumps.
  Time with `Instant` and `black_box` through returning the object, excluding
  its destruction. Alternate order in each successive pair. Discard three
  warmup pairs, then report the medians of 19 pairs.
- Four additional comparisons covered negative zero, rounding boundaries,
  multiple rings, hatch flags, discussion text, affected states, an empty
  layer and an absent layer. Returned objects serialized identically.
  The Rust test `outlook_response_preserves_rings_and_optional_fields`
  exercises the provider parser, a polygon with a hole and optional metadata.
