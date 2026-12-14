# Outlook polygon scans

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| labels-fixture | 23 | 0.016 | 0.010 | -39.7% |
| band-fixture | 23 | 0.024 | 0.020 | -16.1% |
| point-fixture | 23 | 0.001 | 0.001 | -33.4% |
| staged-fixture | 23 | 0.016 | 0.011 | -27.6% |
| labels-4096 | 23 | 1.563 | 0.148 | -90.5% |
| band-4096 | 23 | 1.521 | 0.277 | -81.8% |
| point-4096 | 23 | 0.049 | 0.014 | -70.4% |
| staged-4096 | 23 | 1.690 | 0.325 | -80.8% |
| labels-32768 | 23 | 11.164 | 1.177 | -89.5% |
| band-32768 | 23 | 10.137 | 2.204 | -78.3% |
| point-32768 | 23 | 0.386 | 0.112 | -71.1% |
| staged-32768 | 23 | 15.800 | 2.959 | -81.3% |
| labels-131072 | 23 | 67.953 | 4.853 | -92.9% |
| band-131072 | 23 | 50.441 | 9.774 | -80.6% |
| point-131072 | 23 | 1.540 | 0.528 | -65.7% |
| staged-131072 | 23 | 102.764 | 20.284 | -80.3% |

## Profile

The layer computes seven possible badge positions on each uncached area. The original code built two arrays for every bounding box, including unused longitude extrema. Every crossing also called two coordinate functions for each edge. On the 32,768-vertex case the initial medians were 10.639 ms for labels and 1.681 ms for parsing. The latitude-only pass brought regular labels from 11.505 to 3.947 ms in an intermediate 11-pair test. The table includes both the latitude and crossing changes.

## Reproduce

Use Windows x64, Node 24.12.0 and the installed Rolldown 1.2.15 in frontend. Build the same ES module on main (`ae4c1ab3`) and on this change. Re-export `src/map/layers/outlookGeometry.ts` and `src/lib/contracts/outlooks.ts`. Keep the two outputs and import them into the same process.

Use `src-tauri/contracts/public/map/outlook.cat.json` for the small fixture. For each larger size N, set the product to `ero` and copy the first area four times, with ranks 1 to 4 and a single ring each. Generate the ring at zero-based area k with this code.

```js
const points = Array.from({ length: N / 4 - 1 }, (_, i) => {
  const t = 2 * Math.PI * i / (N / 4 - 1);
  const r = (10 - k * 2) * (1 + 0.07 * Math.sin(17 * t));
  return [Number((-99 + r * Math.cos(t)).toFixed(4)), Number((35 + r * Math.sin(t)).toFixed(4))];
});
const ring = [...points, [...points[0]]];
```

Round-trip each generated object through JSON once before timing. Use `parseWpcOutlook` on generated cases and `parseSpcOutlook` on the fixture, with path `map`. Work on the parsed areas in order. Use fractions [0.5, 0.35, 0.65, 0.2, 0.8, 0.1, 0.9].

- labels calls `labelPoint` for every fraction on each area's rings.
- band calls `bandLabelPoints` once per area with all subsequent areas' rings and the same fractions.
- point calls `containsPoint` once per area at [-99, 35].
- staged includes the contract parser on a resident object followed by labels.

Assert deep strict equality before measuring. Run four warmup pairs and 23 timed pairs, alternating order. Use `process.hrtime.bigint()`, retaining the last output. Divide batch duration by 40 on the fixture, four for 4,096 vertices and one otherwise. Report medians. Small fixture differences are measured in microseconds.

Check with `npm exec -- vitest run src/map/layers/outlookGeometry.test.ts src/map/forecastDrawing src/features/inspector/PointDetails.test.tsx` from frontend. The measurements exclude network, GPU drawing and the separate layer cache.
