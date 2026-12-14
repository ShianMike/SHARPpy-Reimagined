# GIF dictionary probing

Measurements on Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3,
locked dependencies, with the same fixtures on both revisions. The baseline
is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

A CPU profile of forecast GIF creation recorded 366 samples in LZW writing
and probing. The original dictionary probed two arrays with a modulus and
a secondary step. Packing the key and its 12-bit code in one word permits
an 8,192-slot table with linear probing and less than 50% occupancy.
Dictionary storage per encoder grows from 30,018 to 32,768 bytes.
The encoder preserves code assignment, duplicate insertion, reset timing
and transparency choices.

## Reproduction

Run from `frontend` with the same benchmark files on both revisions.
The full encoder comparison uses the benchmark alone from commit
`b8311af` with the original frame indexing on both revisions.
It measures a full frame, a shifted field, a cropped update and a repeat.

```sh
npm run test:performance -- src/features/forecastExport/gifLzw.benchmark.ts --disableConsoleIntercept
npm run test:performance -- src/features/forecastExport/gifEncoder.benchmark.ts --disableConsoleIntercept
```

The first three cases time compression alone for fixed 1920 × 1080
indexed images. The opaque case uses bands with scattered variations,
the delta case adds an unchanged-pixel mask, and noise uses seeded random
indices. Each process warms up four times for compression and three times
for the full encoder. Medians pool two runs of 11 samples for each revision
in base, patch, patch, base order. The SHA-256 digests match for every
run. Hashing and input construction are outside the timer.

| Workload | Base ms | Patch ms | Time change |
| --- | ---: | ---: | ---: |
| opaque | 49.00 | 25.56 | -47.8% |
| delta | 47.95 | 32.79 | -31.6% |
| noise | 98.99 | 64.62 | -34.7% |
| Four-frame encoder | 75.92 | 63.25 | -16.7% |

## Output SHA-256 and samples in milliseconds

```text
opaque 40854367ad6b115ade95abfffe378ee0c6d2ebf0b6b5ee02eed092cd41ac5e9c
before 50.523 49.459 50.066 50.387 48.772 48.324 50.457 48.482 48.984 49.014 48.392
after 25.394 24.484 24.829 25.760 25.726 27.479 25.902 25.226 27.622 24.454 25.040
after2 25.969 26.826 26.486 26.339 25.275 24.757 25.255 24.918 26.498 26.577 24.560
before2 50.954 48.405 49.045 52.168 54.275 50.705 48.796 48.280 47.844 46.183 48.633

delta 319b49280e9771e658bbd8828777263b026c2b0464cdc129e4eea533f5bf61e6
before 49.795 49.737 47.774 47.044 46.231 47.471 48.708 48.593 48.875 47.733 47.832
after 29.115 31.475 30.037 31.348 30.812 29.728 30.651 29.920 29.159 30.937 32.996
after2 35.422 36.460 36.893 35.657 33.812 33.523 35.767 32.574 34.757 35.650 34.459
before2 47.298 51.698 47.893 45.831 48.622 45.640 50.729 48.003 51.385 48.844 46.524

noise 63d8587ce939e950e73e3f73ec9e96438c1cc34ff597508d2b6acc847863debe
before 98.642 97.063 100.586 99.097 97.309 97.948 98.100 98.888 100.736 96.625 99.677
after 67.007 65.050 63.798 60.991 63.186 61.517 64.822 61.907 63.384 64.723 65.891
after2 68.616 66.784 67.682 65.524 66.591 63.328 63.738 64.519 63.741 63.974 65.134
before2 104.711 99.214 108.208 103.136 101.414 94.878 97.811 97.773 93.009 102.822 106.859

Four-frame encoder 07c30f2662afab2354a9b3300caad883aa0937b4362cd9bd1292a21e46621e8c
before 77.686 71.820 88.861 74.441 74.672 77.161 74.981 72.791 73.906 75.032 72.828
after 62.588 61.770 74.462 68.849 85.859 60.401 57.073 59.386 59.234 65.324 56.124
after2 61.880 59.922 72.854 61.790 75.086 70.190 65.828 65.077 63.196 64.051 63.297
before2 74.723 86.359 88.876 77.810 75.623 78.057 76.210 76.333 75.631 77.505 76.494
```
