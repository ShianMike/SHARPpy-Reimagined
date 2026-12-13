# Radar frame parsing with a PNG legend

Measurements on Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3,
locked dependencies, with the same fixtures on both revisions. The baseline
is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

The parser used to allocate a byte array and a Blob from an already decoded
string to check eight PNG signature bytes. It now checks those bytes directly.
The full Base64 string is still decoded so malformed trailing input fails.
The body PNG and the original legend data URL must match on every sample.

From `frontend`, use the same benchmark file on both revisions and run
`npm run test:performance -- src/lib/contracts/radarLegend.benchmark.ts --disableConsoleIntercept`.
Four warmups precede 15 timed parses in each process. Medians pool two
processes per revision in base, patch, patch, base order.

| Legend bytes | Base ms | Patch ms | Time change |
| ---: | ---: | ---: | ---: |
| 0 | 0.0233 | 0.0278 | 19.1% |
| 479 | 0.0478 | 0.0141 | -70.5% |
| 16384 | 1.1431 | 0.0303 | -97.3% |
| 131072 | 9.3046 | 0.2999 | -96.8% |

The zero-byte control omits the legend and follows the unchanged path. Its
median increased by about 4 microseconds. The smallest legend uses the
committed radar fixture's PNG. The larger inputs repeat those bytes to test
transport sizes near the contract limit. These are parser inputs only.
The timings exclude download, PNG decoding and rendering.

## Samples in milliseconds

```text
0 bytes
before  0.0370 0.0432 0.0494 0.0415 0.0511 0.0563 0.0267 0.0210 0.0232 0.0184 0.0145 0.0129 0.0109 0.0139 0.0136
after  0.0361 0.0426 0.0379 0.0373 0.0426 0.0576 0.0354 0.0211 0.0225 0.0177 0.0129 0.0121 0.0177 0.0149 0.0128
after2  0.0304 0.0370 0.0346 0.0402 0.0415 0.0516 0.0292 0.0267 0.0207 0.0179 0.0188 0.0149 0.0247 0.0279 0.0276
before2  0.0308 0.1201 0.0543 0.0419 0.0566 0.0519 0.0267 0.0178 0.0123 0.0127 0.0118 0.0111 0.0226 0.0234 0.0126

479 bytes
before  0.0546 0.0698 0.0603 1.2295 0.0978 0.0636 0.0613 0.0528 0.0385 0.0395 0.0383 0.0381 0.0407 0.0484 0.0371
after  0.0247 0.0665 0.0357 0.0343 0.0486 0.0224 0.0137 0.0134 0.0114 0.0113 0.0112 0.0109 0.0111 0.0116 0.0114
after2  0.0172 0.0477 0.0195 0.0182 0.0155 0.0154 0.0145 0.0238 0.0162 0.0136 0.0109 0.0119 0.0112 0.0111 0.0122
before2  0.0469 0.0592 0.0657 0.0552 0.0568 0.0684 0.0464 0.0425 0.0446 0.0447 0.0447 0.0473 0.0408 0.0535 0.0462

16384 bytes
before  0.9917 1.0208 1.1667 1.1625 1.1558 1.6004 1.0974 0.9984 0.9641 1.1092 1.1092 1.1534 1.4847 0.9303 0.9942
after  0.0322 0.0293 0.0288 0.0259 0.0270 0.0291 0.0246 0.0235 0.0342 0.0246 0.0309 0.0272 0.0632 0.0457 0.7994
after2  0.0346 0.1779 0.0470 0.0297 0.0255 0.0259 0.0241 0.0263 0.0248 0.0374 0.0835 0.0574 0.0397 0.0646 0.0471
before2  1.0584 1.1378 1.1485 1.2201 1.7475 1.2453 1.0495 1.1583 1.3413 1.1583 1.2407 1.6306 0.8958 1.0423 0.9412

131072 bytes
before  7.8162 8.4199 8.2870 7.4076 11.0356 8.4008 8.7842 9.4290 11.7997 16.2493 15.4700 10.3012 8.4812 9.5389 8.0245
after  0.3135 0.2469 0.3362 0.2551 0.2321 0.4276 0.3160 0.2959 0.2515 0.2862 0.2834 0.2379 0.2424 0.3502 0.4063
after2  0.5707 0.5365 0.3506 0.3383 0.2405 0.2892 0.3038 0.2686 0.2504 2.2495 0.5155 0.4855 0.3221 0.2657 0.2452
before2  11.0134 7.8908 8.1604 9.2075 7.9769 10.3385 9.7711 10.0124 10.3302 7.4757 9.5867 9.3718 9.2374 8.3790 11.7859
```
