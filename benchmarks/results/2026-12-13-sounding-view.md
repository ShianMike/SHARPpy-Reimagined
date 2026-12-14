# Interactive sounding response parsing

Measurements on Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3,
locked dependencies, with the same fixtures on both revisions. The baseline
is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

The initial breakdown of the 746,897-byte PNG took a median 0.93 ms for
`atob`, 57.62 ms for `Uint8Array.from` with a per-character callback and
0.67 ms for copying and constructing the Blob. These isolated timings
identified the conversion bottleneck. The patch fills a single typed array
with an indexed loop and keeps the same PNG signature and view validation.

## Reproduce

Use the same `soundingView.benchmark.ts` from this patch on both revisions.
From `frontend/`, run each in a fresh process in the order below.

```sh
npm run test:performance -- src/lib/contracts/soundingView.benchmark.ts --disableConsoleIntercept
```

The benchmark pairs the committed `render.example.png` and `view.example.json`
as the fixture transport does. It measures the full `parseSoundingView` call,
including validation and Blob construction. Input setup and byte comparison
are outside timing. All 72 Blobs matched the file, including three warmups
per process. This excludes the bridge, chart rendering, image decoding and
display.

The median of 30 measured calls per revision fell from **50.51 ms to
3.09 ms** (93.9% less time). Raw samples in ms follow.

```text
before  64.665 58.183 60.144 56.723 51.247 54.140 60.982 54.307 65.219 58.329 53.379 60.933 50.637 70.066 50.856
after  3.041 2.918 3.486 3.377 2.554 2.534 6.065 2.543 1.879 2.289 2.454 2.009 2.851 2.532 2.344
after2  3.559 3.425 3.222 3.978 3.265 2.928 5.811 3.241 3.137 2.969 3.376 2.670 3.280 4.027 3.680
before2  43.893 46.883 44.556 41.727 42.358 42.982 48.395 47.220 50.386 43.736 42.731 47.861 40.384 44.151 44.471
```
