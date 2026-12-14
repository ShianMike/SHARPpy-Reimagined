# Contour layer coordinate parsing

Windows x64, Intel Core i5-1235U, Node 24.12.0, project TypeScript targeting ES2022.
Base `ae4c1ab32771b85dd21382717b7c865e3dbb014f` (3.11.2).

The contour parser built error paths and coordinate ranges for every point
in a valid response. The numeric guard now accepts a path supplier evaluated
only on failure. The layer reuses the two ranges and still creates a fresh
pair for each point. This preserves validation order and the full nested
location of bad data.

| Case | Base ms | Final ms | Time change |
| --- | ---: | ---: | ---: |
| contract | 0.294 | 0.255 | -13.2% |
| paths | 18.126 | 4.594 | -74.7% |
| segments | 60.667 | 39.442 | -35.0% |
| thickness | 10.664 | 3.746 | -64.9% |
| wind | 13.553 | 11.982 | -11.6% |
| combined | 32.890 | 25.442 | -22.6% |

Paths and thickness each contain 100,000 points. Segments has 99,800
pairs of endpoints. Combined includes 30,000 segments, the paths and a
1,440 × 721 wind grid. Wind alone is an unchanged control and its difference
reflects timing noise. The mixed case includes the cost of decoding the
unchanged wind data. The contract case uses the small bundled export.

The parsed fields and wind bytes matched across versions. A separate
comparison checked 525 nested inputs including malformed tuples, non-finite
values, exact bounds and invalid types. Outputs or the error name, path,
reason and message matched in every case.

## Reproduction

Transpile both revisions to ES2022 with the installed frontend TypeScript.
Time the same inputs in one Node process with performance.now(), alternating
which revision runs first each iteration. Exclude module loading, fixture setup
and output comparisons. Discard four warmups per version, then take the median
of 26 calls per version per case. Machine load varied, so absolute times can
change. These CPU-side timings exclude network, map drawing and UI work.

Use the following setup from the repository root. Call
`parseContourLines(data)` for each timed operation after the JSON round trip.
Keep all input generation outside the timer.

```js
import fs from "node:fs";
const original=JSON.parse(fs.readFileSync("src-tauri/contracts/public/map/contours.json","utf8"));
const common={product:"hgt-wind-500",runTime:original.runTime,forecastHour:12,unit:"dam",interval:6,wind:null,segments:[]};
const point=i=>[(i%35000)/100-175,(i*37%17000)/100-85];
const paths=Array.from({length:200},(_,j)=>Array.from({length:500},(_,i)=>point(i+500*j)));
const segments=paths.flatMap(p=>p.slice(1).map((v,i)=>[p[i],v]));
const width=1440,height=721;
const raw=Buffer.alloc(width*height*2);
for(let i=0;i<width*height;i++)raw.writeUInt16LE(i%23===0?65535:(i%100)*512+i%360,2*i);
const wind={width,height,bounds:{west:-180,east:180,north:90,south:-90},dataBase64:raw.toString("base64")};
const cases=[["contract",original],["paths",{...common,paths}],["segments",{...common,segments}],["thickness",{...common,thickness:{unit:"dam",interval:6,labels:[],paths:paths.map(points=>({value:540,points}))}}],["wind",{...common,wind}],["combined",{...common,segments:segments.slice(0,30000),paths,wind}]];
for(const [name,input] of cases){
 const data=JSON.parse(JSON.stringify(input));
 // Time parseContourLines(data) here.
}
```

Run `npx --no-install vitest run src/lib/contracts` from the frontend directory.
The added tests pin error locations for labels, segments, paths and thickness,
and verify that a decoded point survives mutation of the input.

## Samples in milliseconds

```text
base contract 0.316 0.295 0.328 0.284 0.529 0.740 0.523 0.368 0.205 0.591 1.045 0.809 0.196 0.659 0.586 1.255 0.262 0.265 0.264 0.293 0.232 0.216 0.233 0.219 0.210 0.286
pair contract 0.270 0.241 0.217 0.506 0.458 0.618 0.726 0.216 0.152 0.155 0.811 0.553 0.113 0.445 0.440 0.499 0.283 0.540 0.179 0.142 0.192 0.528 0.138 0.116 0.128 0.129
base paths 22.343 25.285 19.002 9.232 12.525 22.521 19.744 21.457 12.565 23.824 13.493 11.562 22.058 13.311 22.018 10.389 15.073 17.031 17.249 21.043 15.653 20.342 14.721 27.940 20.861 13.569
pair paths 3.274 4.094 12.897 3.529 2.969 11.519 3.755 5.248 4.424 3.964 5.149 5.407 5.094 3.837 4.670 3.455 15.872 4.518 4.133 12.288 4.369 6.351 6.495 3.190 6.180 5.708
base segments 29.354 65.286 56.926 71.528 37.003 68.789 72.710 70.965 33.568 60.892 59.014 27.355 50.358 63.728 60.443 27.436 57.106 61.423 74.450 36.085 64.959 128.881 31.573 70.180 68.509 37.591
pair segments 66.189 18.380 25.638 66.222 69.360 18.351 31.056 62.417 54.701 17.730 35.828 79.932 62.964 22.052 17.428 50.077 43.055 19.313 23.915 64.684 51.658 19.768 22.567 50.930 19.924 53.976
base thickness 9.909 12.366 19.230 10.783 21.041 10.611 10.799 10.716 10.363 9.642 9.893 18.891 9.971 21.698 10.000 11.404 17.832 9.760 20.661 6.121 5.694 13.222 5.364 5.775 5.900 10.930
pair thickness 3.717 5.432 3.851 4.472 3.356 3.878 10.019 4.595 3.413 9.803 3.462 3.293 3.852 3.402 4.146 3.737 3.632 3.421 3.756 3.645 3.003 4.022 3.046 3.923 4.195 3.147
base wind 15.729 12.805 12.784 11.859 11.578 16.473 13.383 13.798 12.554 13.129 25.843 14.515 13.010 15.984 13.512 14.619 13.593 23.443 25.824 23.316 12.202 11.642 11.612 12.189 15.047 14.377
pair wind 14.566 10.829 10.616 10.712 10.065 11.320 13.700 12.232 11.158 11.969 12.698 11.940 13.034 13.262 13.120 12.267 14.701 11.716 16.147 11.404 11.994 10.702 10.012 12.421 12.305 10.867
base combined 26.630 31.382 53.617 50.078 25.120 34.053 28.619 33.993 25.620 27.594 49.389 56.154 32.334 29.313 31.366 27.522 53.321 79.838 30.141 34.291 30.794 34.097 80.093 64.887 33.132 32.648
pair combined 46.959 20.508 25.912 19.377 18.561 56.468 19.136 42.158 38.846 16.476 24.971 16.983 20.729 43.130 58.453 23.435 21.505 22.219 19.736 66.675 47.254 23.623 30.236 29.029 30.463 41.932
```
