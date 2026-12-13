# Forecast GIF palette lookup and frame buffers

Measurements on Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3,
locked dependencies, with the same fixtures on both revisions. The baseline
is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

A Node CPU profile recorded 670 samples in the frame encoder, 366 in
LZW writing and probing, and 118 in palette construction. The encoder now
reads RGBA as one word, extracting the three channels only on a cache miss.
After each comparison, the previous index becomes its own transparency
flag. The encoder swaps the two arrays after each frame, including repeats
and cropped updates. This saves one full-frame byte array (2,073,600 bytes
at 1920 × 1080) and the copy back to the displayed frame. The byte count
describes the allocation, not total process memory.

## Reproduce

Copy the patch's `gifEncoder.benchmark.ts` to the same path for the base
run. Use a fresh process from `frontend/` in the order below.

```sh
npm run test:performance -- src/features/forecastExport/gifEncoder.benchmark.ts --disableConsoleIntercept
```

The benchmark tiles the committed reflectivity field and palette to Full HD.
It encodes the first frame, a seven-cell shift, a cropped update and an
identical repeat. Three warmups precede each set of 11 samples. Timing
includes encoder creation, quantization, indexing and LZW. Capture, worker
transfer and hashing are excluded. These are controlled changes to one
field, not four real forecast hours.

The median of 22 samples per revision fell from **75.83 ms to 63.59 ms**
(16.1% less time). Every run produced the same complete GIF SHA-256
`07c30f2662afab2354a9b3300caad883aa0937b4362cd9bd1292a21e46621e8c`.

```text
before  76.244 87.753 75.708 74.782 77.251 77.947 75.950 76.488 77.240 78.932 75.043
after  62.702 75.907 63.399 61.532 60.637 70.916 64.427 63.774 62.604 65.521 62.269
after2  70.394 66.492 79.688 63.887 62.665 68.802 65.430 60.480 60.627 62.808 61.127
before2  73.708 82.387 76.381 72.342 72.999 74.739 76.337 73.479 71.815 73.735 70.722
```
