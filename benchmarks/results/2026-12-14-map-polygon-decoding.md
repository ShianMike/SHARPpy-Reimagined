# Weather alert and outlook polygon decoding

The initial 32,768-point profile took 6.811 ms for weather alerts and 1.681 ms for outlooks. Both paths built three indexed strings per valid point. The alert parser also built an intermediate number array. Valid coordinates now need just the returned tuple. Each contract retains its original error path and messages on bad input.

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| parse-fixture | 27 | 0.007 | 0.005 | -32.2% |
| full-fixture | 27 | 0.008 | 0.008 | 1.3% |
| alerts-fixture | 27 | 0.008 | 0.005 | -30.3% |
| alertFull-fixture | 27 | 0.010 | 0.008 | -18.6% |
| parse-4096 | 27 | 0.211 | 0.052 | -75.4% |
| full-4096 | 27 | 0.575 | 0.455 | -20.9% |
| alerts-4096 | 27 | 0.666 | 0.058 | -91.4% |
| alertFull-4096 | 27 | 1.060 | 0.421 | -60.3% |
| parse-32768 | 27 | 1.655 | 0.406 | -75.5% |
| full-32768 | 27 | 4.363 | 3.514 | -19.5% |
| alerts-32768 | 27 | 4.809 | 0.432 | -91.0% |
| alertFull-32768 | 27 | 9.582 | 3.181 | -66.8% |
| parse-131072 | 27 | 7.422 | 2.243 | -69.8% |
| full-131072 | 27 | 35.149 | 15.832 | -55.0% |
| alerts-131072 | 27 | 30.799 | 2.029 | -93.4% |
| alertFull-131072 | 27 | 52.818 | 20.743 | -60.7% |

## Measurement procedure

Use Node 24.12.0 on Windows x64. Bundle the `frontend/src/lib/contracts/outlooks.ts` and `weatherAlerts.ts` exports together with the installed Rolldown 1.2.15, once on main (`ae4c1ab3`) and once on this branch. Import both ES modules in one process. The small fixtures are `outlook.cat.json` and `alerts.json` from `src-tauri/contracts/public/map`.

For each N of 4,096, 32,768 and 131,072, build four synthetic closed rings, one per area. For zero-based area k and vertex i from zero through N/4 − 2, calculate the following in JavaScript.

```js
const t = 2 * Math.PI * i / (N / 4 - 1);
const r = (10 - k * 2) * (1 + 0.07 * Math.sin(17 * t));
const point = [Number((-99 + r * Math.cos(t)).toFixed(4)), Number((35 + r * Math.sin(t)).toFixed(4))];
```

Append a copy of the first vertex. For the outlook, change the product to `ero` and replace the areas with copies of the first area with rank k + 1 and `rings: [ring]`. For alerts, replace the collection with copies of the first alert with ID `case-` plus k and `polygons: [[ring]]`. Serialize with JSON.stringify once per workload.

- parse calls `parseSpcOutlook` for the small fixture and `parseWpcOutlook` for generated cases, with path `map`, on an already parsed object.
- full also times JSON.parse on the same serialized outlook.
- alerts calls `parseWeatherAlerts` on a resident object, using the default path.
- alertFull also times JSON.parse on the serialized alerts.

Check deep strict equality of both versions before timing. Measure four warmup pairs followed by 27 timed pairs with alternating order. Use process.hrtime.bigint and retain the last output. Report medians per call using batches of 40 for fixtures, four for 4,096 points and one for larger sizes. Garbage collection and JSON parsing add variability. The table excludes transport, drawing and provider access.

Run `npm exec -- vitest run src/lib/contracts/map.test.ts src/lib/contracts/weatherAlerts.test.ts src/map/layers/WeatherAlertLayer.test.ts src/map/layers/outlookGeometry.test.ts src/map/forecastDrawing` from frontend.
