# Map contour tessellation

Each solid stroke, halo and thickness dash used to recreate every point before
deck.gl flattened it. The old accessor alone took about 2 ms for 100,000
joined points. Return the validated path directly and specify two coordinates
per point. Normalization and loop detection remain enabled.

| Case | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| joined | 45 | 5.174 | 1.635 | -68.4% |
| segments | 45 | 10.585 | 5.379 | -49.2% |
| dashes | 45 | 7.373 | 3.175 | -56.9% |
| small | 45 | 0.181 | 0.059 | -67.2% |

These are CPU medians for geometry updates, including path access, normalization
and tessellation. They exclude transport, JSON validation, GPU upload and draw.
The baseline is ae4c1ab3. Results are independent of other changes.

## Reproduce

Use the locked frontend dependencies (deck.gl 9.4.0) and Node 24.12.0.
From the repository root save the following as a local `.mjs` and run it
with Node on this branch. It loads the changed accessor and recreates the
original one. Each case uses five warmup pairs and 45 timed pairs with
alternating order. The inputs include a closed loop every ninth multi-point
path. The two-point case uses individual line segments.

```js
import { pathToFileURL } from "node:url";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { deepStrictEqual } from "node:assert";

const dir = process.cwd() + "/frontend/";
const { default: T } = await import(pathToFileURL(
  dir + "node_modules/@deck.gl/layers/dist/path-layer/path-tesselator.js"
));
const source = readFileSync(dir + "src/map/layers/contourStrokes.ts", "utf8");
const chunk = source.match(/export const getPath[^;]+;/)[0];
const { getPath } = await import("data:text/javascript," + encodeURIComponent(stripTypeScriptTypes(chunk)));
const original = path => path.map(([lon, lat]) => [lon, lat]);
for (const [name, n, w] of [
  ["joined", 200, 500], ["segments", 50000, 2], ["dashes", 18000, 5], ["small", 50, 80]
]) {
  const data = Array.from({ length: n }, (_, i) =>
    Array.from({ length: w }, (_, j) =>
      [-122 + 0.033 * (i % 1200) + 0.001 * j, 30 + Math.sin(i + j * 0.03) * 3]));
  if (w > 2) for (let i = 0; i < n; i += 9) data[i][w - 1] = data[i][0];
  const draws = [original, getPath].map((getGeometry, k) => {
    const t = new T({ fp64: true });
    return () => {
      t.updateGeometry({ data, normalize: true, loop: false, getGeometry,
        positionFormat: k ? "XY" : "XYZ", wrapLongitude: false, dataChanged: true });
      return t;
    };
  });
  const output = t => [t.vertexStarts, t.get("positions").subarray(0, 3 * t.instanceCount),
    t.get("segmentTypes").subarray(0, t.instanceCount)];
  deepStrictEqual(output(draws[0]()), output(draws[1]()));
  const times = [[], []];
  for (let i = 0; i < 50; i++) {
    for (const k of [i % 2, 1 - i % 2]) {
      const start = process.hrtime.bigint();
      draws[k]();
      const ms = Number(process.hrtime.bigint() - start) / 1e6;
      if (i >= 5) times[k].push(ms);
    }
  }
  console.log(name, times.map(row => row.sort((a, b) => a - b)[22]));
}
```

Positions, segment types and vertex starts matched for every case. Eight extra
checks on frozen date-line crossings also matched with 32- and 64-bit positions,
with and without longitude wrapping, for segments and multi-point paths.
