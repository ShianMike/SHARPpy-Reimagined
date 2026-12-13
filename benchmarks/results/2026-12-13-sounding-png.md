# Sounding PNG response parsing

The desktop transport can deliver a raw buffer or a byte view. On the
bundled 746,897-byte sounding, the original parser explicitly copied every
byte immediately before the Blob constructor took a snapshot. The revised
path passes a view with the same byte offset and length. A shared buffer
still requires a copy into ordinary storage.

| Input | Base ms | Patch ms | Time change |
| --- | ---: | ---: | ---: |
| buffer | 0.7231 | 0.3241 | -55.2% |
| view | 0.8714 | 0.5305 | -39.1% |

Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3. Measurements
include PNG signature validation and Blob creation. Each call is checked
against the original image outside the timed section. The cases use an
ArrayBuffer and a view beginning nine bytes into a padded buffer. These
measurements exclude transport, base64 decoding, drawing and browser work.

## Reproduction

Run from `frontend` with the repository's locked dependencies. Copy only
`src/lib/contracts/soundingPng.benchmark.ts` into the base revision
`ae4c1ab32771b85dd21382717b7c865e3dbb014f`. Run the same benchmark on
base, patch, patch, base with fresh processes. The medians pool the two
runs per revision after five warmups and 25 samples for each input per run.

```sh
npm exec -- vitest run --mode performance --maxWorkers=1 --disableConsoleIntercept src/lib/contracts/soundingPng.benchmark.ts
```

## Samples in milliseconds

```text
buffer
before  0.7697 0.6886 0.8816 0.6793 0.8175 0.8603 0.7293 0.7950 0.6955 0.7695 0.7257 0.9941 1.5955 1.0595 0.7205 0.7194 0.8493 1.2044 0.7592 0.6664 0.7291 0.8584 0.7879 0.6368 0.8095
after  0.2602 0.2901 0.2420 0.4434 0.4079 0.4132 0.5866 0.3186 0.3610 0.3113 0.2880 0.3223 0.2764 0.2149 0.2331 0.2357 0.2463 0.3124 0.2418 0.2416 0.3067 0.3249 0.4061 0.8092 1.0079
after2  0.4900 0.5332 0.9486 0.4604 0.3562 0.3900 0.3866 0.5700 0.3950 0.3823 0.3664 0.2778 0.2903 0.2819 0.2992 0.2916 0.4033 0.3233 0.3060 0.2988 0.2972 0.3466 0.3592 0.3402 0.3358
before2  0.5859 0.5228 0.5335 0.6735 0.6204 0.5873 0.5674 0.7186 0.7163 0.9240 1.5039 0.8578 0.8182 0.4453 0.4473 0.5531 0.4817 0.4807 0.7407 0.6175 1.3331 0.8932 0.5891 0.4768 0.5930

view
before  1.6530 0.7841 0.6970 0.7665 1.1286 0.7399 0.8668 0.8496 0.9523 0.8207 0.9213 0.9276 0.7269 1.0159 1.0134 0.8394 1.0783 2.0271 0.8321 4.9367 0.8266 0.6854 0.7277 0.7355 0.5410
after  0.3510 0.4079 0.4584 0.3611 0.6410 0.6796 0.4711 0.3496 0.8755 0.5500 0.4753 0.3490 0.3909 0.7682 0.5331 0.9242 0.9052 0.7492 0.4042 0.4415 0.4796 0.3917 0.3304 0.4500 0.4788
after2  0.5799 0.4506 0.5927 0.4708 0.4679 0.4751 0.5149 0.8109 1.8117 0.6747 1.3839 0.6954 1.4929 1.0664 0.6369 0.7306 0.6628 0.6640 0.5280 0.4503 0.6412 0.5608 0.6488 0.4211 0.3433
before2  1.2538 1.7552 1.2287 0.7593 0.8760 1.0511 0.8619 0.7695 1.4615 0.8841 0.7981 0.5759 0.7295 0.9172 1.0494 0.9637 0.7061 1.3199 5.0171 0.8323 2.1634 1.0618 0.8006 0.9527 0.7132
```
