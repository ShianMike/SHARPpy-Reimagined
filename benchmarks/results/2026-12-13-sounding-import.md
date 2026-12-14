# Encoding sounding imports

Measurements on Windows x64, Intel Core i5-1235U, Node 24.12.0, Vitest 5.0.3,
locked dependencies, with the same fixtures on both revisions. The baseline
is `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

A profile of `fileToBase64` showed that building the binary string in JavaScript
and calling `btoa` together took hundreds of milliseconds at the upload limit.
Use `FileReader.readAsDataURL` to encode the file and strip its metadata.

From `frontend`, run the same benchmark file on each revision with
`npm run test:performance -- src/features/sounding/FileForm.benchmark.ts --disableConsoleIntercept`.
Each fresh process takes two warmups and nine measurements per size. The table
shows medians across two processes per revision, run in base, patch, patch,
base order. The small input is the bundled HRRR KBVO BUFR file. The large
input repeats those bytes up to the 5 MiB limit. Each sample checks the
entire payload against Node's Base64 encoder outside the timed section.

| Bytes | Base ms | Patch ms | Time change |
| ---: | ---: | ---: | ---: |
| 195799 | 6.1075 | 0.3564 | -94.2% |
| 5242880 | 191.4064 | 5.5208 | -97.1% |

These measurements include reading an in-memory File in jsdom. Disk access,
browser-specific encoding speeds, bridge transport and forecast processing
are outside the scope of this comparison.

## Samples in milliseconds

```text
195799 bytes
before  15.7101 5.7840 5.6130 5.5394 6.3337 13.5633 5.7383 5.9157 6.6052
after  0.4062 0.3676 0.3586 0.3271 0.2986 0.2916 0.4260 0.3970 0.3042
after2  0.4118 0.3825 0.3543 0.3361 0.3079 0.2956 0.3663 0.3850 0.3066
before2  16.3285 6.1754 5.7252 5.8744 6.7255 15.0033 6.0332 6.0396 6.9578

5242880 bytes
before  177.0356 196.0371 212.4539 182.4628 199.9427 194.7537 186.8802 193.0846 178.0165
after  4.9666 4.9063 7.1005 5.1060 7.6245 5.6639 6.2665 7.1399 21.5624
after2  5.0064 4.8731 4.8862 4.8755 5.6521 5.2613 5.9440 5.3896 20.7658
before2  180.2273 242.5288 254.8207 234.6881 227.9555 189.7282 181.2217 174.2872 175.0871
```
