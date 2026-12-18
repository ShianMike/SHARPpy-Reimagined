# Frontend Map Layer & Contract Parser Optimization (`perf/frontend-layer-contracts`)

Date: 2026-12-16  
Branch: `perf/frontend-layer-contracts`  
Files changed:
- `frontend/src/map/labels/declutter.ts` & `declutter.test.ts`
- `frontend/src/map/layers/outlookGeometry.ts`
- `frontend/src/map/field/colourize.ts` & `colourize.test.ts`
- `frontend/src/lib/contracts/guards.ts`
- `frontend/src/lib/contracts/contours.ts`
- `frontend/src/lib/contracts/weatherAlerts.ts`
- `frontend/src/lib/contracts/packedGrid.ts` & `packedGrid.test.ts`
- `frontend/src/map/radarValues.ts`

## Summary of Optimizations

1. **Label decluttering (`declutter.ts`)**: Replaced nested `Map<number, Map<number, ScreenPoint>>` with a flat `Int32Array` spatial grid and parallel `keptX`/`keptY` coordinate arrays (checking the candidate's own cell first to reject crowded labels in a single load), with a flat numeric-key `Map` fallback when `cols * rows > 262,144`.
2. **Outlook point-in-polygon & label placement (`outlookGeometry.ts`)**: Replaced `crossings(rings, lat).filter(x < lon).length % 2 === 1` (which allocated, sorted, and filtered an array per query) with a zero-allocation ray-parity loop that skips longitude reads on non-crossing edges and skips division when both endpoints lie east of `lon`; removed `flatMap` churn in `bandLabelPoints` and `labelPoint`.
3. **Field LUT & colourisation (`colourize.ts`)**: Made `buildLut` monotonic (`O(LUT_SIZE + stops)`) with direct byte writes (zero temporary arrays, zero `Uint8Array.set` calls). In `cellColours`, avoided building unused colour arrays on continuous palettes, skipped out-of-range cells for `scale > 0` (with ±1 cell rounding margin), and cleared `table[nodata]` once outside the 65,536-cell loop.
4. **Contract parsing (`guards.ts`, `contours.ts`, `weatherAlerts.ts`, `packedGrid.ts`)**: Replaced `.map` closures and per-point `() => at(...)` error-path closures with direct `for` loops and lazy error-path construction (preserving identical `ContractError` locations/messages), hoisted `Date.parse(fetchedAt)` outside the alerts loop, and specialized `decodePackedGrid` for unmasked wide-radar grids (`mask === 0xffff && missing < 0`) with 4-cell unrolling on the `atob` path.
5. **Radar PNG value extraction (`radarValues.ts`)**: Replaced per-chunk `TextDecoder.decode` with `uint32` chunk-type matching, validated wide `values` arrays without per-entry path-string allocation, and specialized PNG row unfiltering (register-kept `left`, hoisted `row === 0`, inlined Paeth).

## Paired Benchmark Results

Measured in Node.js v24.12.0 on Windows x86-64 using paired alternating baseline-vs-optimized runs in the same process (warmed up, reporting medians) with exact output equivalence verified on every benchmark.

| Workload | Baseline (ms) | Optimized (ms) | Delta | Output |
| --- | ---: | ---: | ---: | --- |
| `declutterPoints` (53,650 place labels, 1920×1080) | 6.79 | 1.71 | **-74.9%** | exact |
| `buildLut` (100× continuous 1024-entry LUT) | 17.95 | 2.05 | **-88.6%** | byte-exact |
| `cellColours` continuous (20× 65,536-entry LUT) | 20.96 | 9.14 | **-56.4%** | byte-exact |
| `cellColours` stepped (20× 65,536-entry LUT) | 14.03 | 8.09 | **-42.4%** | byte-exact |
| `colourize` continuous (1200×800 frame) | 3.57 | 2.91 | **-18.6%** | byte-exact |
| `colourize` stepped (1200×800 frame) | 3.19 | 2.69 | **-15.5%** | byte-exact |
| `parseContourLines` (40k segments + 120k path pts) | 11.29 | 6.50 | **-42.5%** | exact |
| `containsPoint` (10,000 queries × 800 edges) | 58.31 | 36.11 | **-38.1%** | exact |
| `bandLabelPoints` (200× multi-ring holed bands) | 10.88 | 9.73 | **-10.5%** | exact |
| `parseWeatherAlerts` (400 alerts / 40k vertices) | 4.07 | 3.27 | **-19.6%** | exact |
| `decodePackedGrid` (4.2M wide radar cells) | 39.87 | 33.51 | **-15.9%** | byte-exact |
| `decodeRadarValues` (wide 32k values + 512² PNG) | 20.62 | 17.57 | **-14.8%** | byte-exact |

## Verification

- Targeted Vitest suites (`declutter`, `outlookGeometry`, `colourize`, `contours`, `weatherAlerts`, `packedGrid`, `radarValues`, `contracts`, `map`)
- `npm run typecheck`
- `npx eslint` on all modified files
- `node packaging/change-policy.mjs main .`
