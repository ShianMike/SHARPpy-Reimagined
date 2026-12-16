# GIF LZW & Frame Encoder Optimization (`perf/frontend-gif-encoder`)

Date: 2026-12-16  
Branch: `perf/frontend-gif-encoder`  
Files changed:
- `frontend/src/features/forecastExport/gifLzw.ts`
- `frontend/src/features/forecastExport/gifEncoder.ts`
- `frontend/src/features/forecastExport/gifLzw.test.ts`
- `frontend/src/features/forecastExport/gifEncoder.test.ts`

## Summary of Optimizations

1. **LZW encoder (`gifLzw.ts`)**:
   - Split `GifLzwEncoder.writeFrame` into specialized `encodeOpaque` and `encodeTransparent` paths with zero closure-captured variables (keeping bit-buffer and dictionary state in local registers).
   - Added a 32 KiB L1-resident direct `rootPairs` lookup table for `(root < min(clearCode, 128), sym < 128)` pairs, eliminating hash computation and probing on root transitions while preserving exact duplicate-insert semantics.
   - Added an 8 KiB `transChild` direct lookup table mapping any code to its `transparentIndex` child in one array load, turning unchanged-pixel runs in delta frames into zero-hash traversals.
   - Added a 4 KiB `hasHashChild` leaf-exit table, `HASH_BITS = 14` open-addressed dictionary for deeper transitions, `usedSlots` tracking for O(used) resets, duplicate-key skipping on insert to keep probe chains short, unrolled 2-byte bit packing when `blockLen < 253`, and `ByteStream.writeSubBlock` to avoid per-sub-block `subarray()` allocations.

2. **Frame mapping & delta detection (`gifEncoder.ts`)**:
   - Upgraded `rgbCache` (still 65,536 `Int32` entries / 256 KiB) to 2-way set-associative probing to curb collision thrashing on high-color scenes.
   - Added exact Cauchy-Schwarz channel-sum pruning (`(dr + dg + db)^2 <= 3 * (dr^2 + dg^2 + db^2)`) in `nearestPaletteIndex` using integer distance arithmetic and lowest-original-index tie breaking, mathematically identical to linear search across all 24-bit RGB inputs.
   - Kept a private `Int32Array` copy of the previous frame's packed RGBA pixels on little-endian hosts (`prevRgba32`) with a 4-pixel XOR-OR fast-skip over unchanged runs and dirty-rect-only resets of `unchangedBuf`, avoiding re-hashing, palette lookups, and buffer swaps on unchanged pixels and repeat frames while remaining isolated from in-place caller buffer mutations.

## Paired Benchmark Results

Measured in Node.js v24.12.0 on Windows x86-64 using paired alternating baseline-vs-optimized runs in the same process (warmed up, reporting medians) with SHA-256 bit-exactness verified on every case.

### 1. LZW Sub-Block Compression (`1920 × 1080`, exact `gifLzw.benchmark.ts` workloads, 11 paired rounds)

| Mode | Baseline (ms) | Optimized (ms) | Delta | Output SHA-256 |
| --- | ---: | ---: | ---: | --- |
| `opaque` | 38.38 | 26.45 | **-31.1%** | `40854367ad6b…` (bit-exact) |
| `delta` | 48.18 | 29.77 | **-38.2%** | `319b49280e97…` (bit-exact) |
| `noise` | 96.76 | 44.17 | **-54.4%** | `63d8587ce939…` (bit-exact) |

### 2. Full GIF Frame Encoder (`1920 × 1080`, 9 paired rounds for 4-frame scenes, 5 paired rounds for 12-frame loop)

| Workload | Baseline (ms) | Optimized (ms) | Delta | Output |
| --- | ---: | ---: | ---: | --- |
| High-color 4f (full / shift / patch / repeat) | 337.96 | 248.88 | **-26.4%** | bit-exact SHA-256 |
| &nbsp;&nbsp;`f0` (quantize + initial opaque) | 208.27 | 184.67 | -11.3% | |
| &nbsp;&nbsp;`f1` (full shifted delta) | 76.13 | 56.88 | -25.3% | |
| &nbsp;&nbsp;`f2` (200×100 cropped patch) | 25.78 | 3.51 | **-86.4%** | |
| &nbsp;&nbsp;`f3` (repeat frame) | 25.32 | 2.92 | **-88.5%** | |
| Weather-map 4f (full / shift / patch / repeat) | 188.62 | 130.07 | **-31.0%** | bit-exact SHA-256 |
| &nbsp;&nbsp;`f0` (quantize + initial opaque) | 70.84 | 57.54 | -18.8% | |
| &nbsp;&nbsp;`f1` (full shifted delta) | 72.86 | 64.11 | -12.0% | |
| &nbsp;&nbsp;`f2` (200×100 cropped patch) | 22.48 | 3.45 | **-84.7%** | |
| &nbsp;&nbsp;`f3` (repeat frame) | 20.86 | 2.83 | **-86.4%** | |
| Radar-loop 12f (moving storm on basemap) | 293.72 | 134.30 | **-54.3%** | bit-exact SHA-256 |

### 3. Existing Repo Benchmark Digest Checks (`vitest --mode performance`)

- `gifLzw.benchmark.ts`: all 3 modes (`opaque`, `delta`, `noise`) matched reference SHA-256 digests (`40854367…`, `319b4928…`, `63d8587c…`).
- `gifEncoder.benchmark.ts` (`field.shrf` colourized 1920×1080 4-frame sequence): matched exact reference SHA-256 `07c30f2662afab2354a9b3300caad883aa0937b4362cd9bd1292a21e46621e8c`.

## Verification

- `npx vitest run src/features/forecastExport/` (12 test files, 84 tests, including new LZW `minCodeSize` 2..8 / repeated root-pair tests, in-place buffer reuse / narrow width / trailing-byte tests, and exhaustive brute-force nearest-palette tie-breaking tests)
- `npm run typecheck`
- `npx eslint src/features/forecastExport/gifLzw.ts src/features/forecastExport/gifEncoder.ts src/features/forecastExport/gifLzw.test.ts src/features/forecastExport/gifEncoder.test.ts`
- `node packaging/change-policy.mjs main .`
