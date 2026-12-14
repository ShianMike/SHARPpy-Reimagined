# Smooth field packing

Measurements on Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3,
locked dependencies, with the same fixtures on both revisions. The baseline
is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

The initial four-product Smooth profile spent 23.5 of 25.2 ms in layer
construction. Writing a single big-endian word per cell still took 21.8 ms
there. The patch instead looks up the four bytes by cell code. It retains
one 256 KiB table for the most recent missing code. In-flight preparations
keep their own reference if that code changes.

Run from `frontend/` on the base and patch in base, patch, patch, base order.

```powershell
$env:SHARPPY_FIELD_BENCHMARK = '1'
$env:SHARPPY_FIELD_ITERS = '11'
npm exec -- vitest run src/map/fieldImages.performance.test.tsx --maxWorkers=1 --reporter=verbose --disableConsoleIntercept
```

The existing test tiles the committed 256 × 128 reflectivity fixture to
2048 × 1024. Alternate products exercise palette selection on the same
cells. Each fresh process skips two warmups. Medians cover 22 samples per
revision. First measures React mount through layer construction on new,
unprepared frames. Prepare measures cancellable packing including timer
yields. They are separate paths. The Sharp control varies in both directions.

| Mode, panels, path | Base ms | Patch ms | Time change |
| --- | ---: | ---: | ---: |
| smooth one-panel first | 5.56 | 3.71 | -33.2% |
| smooth one-panel prepare | 14.73 | 8.21 | -44.2% |
| sharp four-distinct-products first | 13.88 | 14.12 | 1.7% |
| sharp four-distinct-products prepare | 17.39 | 18.51 | 6.5% |
| smooth four-distinct-products first | 22.46 | 12.88 | -42.7% |
| smooth four-distinct-products prepare | 29.52 | 13.42 | -54.5% |
| smooth four-matching-panels first | 7.16 | 3.83 | -46.4% |
| smooth four-matching-panels prepare | 14.26 | 8.68 | -39.1% |

All sampled images matched the reference bytes, with no extra image
allocations on rerender. Node and jsdom exclude fetch, GPU upload and
display. Timer waits make preparation times sensitive to system load.

## Four-product samples in ms

Each row gives 11 samples from each of two processes, rounded to 0.001 ms.

```text
sharp four-distinct-products first
base  15.935 12.533 22.444 14.503 18.428 12.700 14.621 13.796 12.778 12.389 13.931 13.646 15.653 13.779 13.824 13.046 22.067 15.261 13.102 12.332 18.872 25.316
patch 14.026 14.032 20.201 14.479 12.707 14.516 16.372 15.115 13.364 14.146 22.835 13.785 14.688 14.092 12.433 16.448 15.086 13.943 13.110 14.084 15.049 13.748
sharp four-distinct-products prepare
base  13.224 21.810 14.259 18.232 17.360 17.412 14.630 14.635 14.016 19.345 14.984 21.628 28.332 24.392 13.199 13.892 12.764 17.817 26.913 14.167 30.106 19.073
patch 14.050 20.187 19.397 22.711 18.105 22.715 23.831 15.747 13.989 16.560 23.537 22.580 15.010 13.326 15.806 21.435 22.029 16.130 18.622 20.272 18.393 16.220
smooth four-distinct-products first
base  25.648 21.389 22.478 21.989 23.210 21.689 22.227 21.223 21.573 19.739 22.234 23.377 32.573 29.728 22.449 32.817 24.391 26.431 21.525 34.373 22.083 24.544
patch 17.012 12.736 12.406 13.895 14.505 13.023 12.663 11.865 15.796 16.316 16.077 15.809 12.158 15.012 11.354 15.680 12.296 15.503 12.021 12.086 11.725 11.760
smooth four-distinct-products prepare
base  24.804 25.623 46.059 35.724 24.415 25.048 30.887 36.534 26.150 29.817 23.789 28.343 33.765 29.059 28.345 34.425 34.650 31.240 29.223 32.725 24.805 48.086
patch 18.501 23.950 15.989 11.453 11.244 10.874 12.602 27.716 11.296 12.989 20.177 13.182 11.172 11.511 14.721 10.133 16.609 13.655 10.998 18.092 24.090 25.422
```
