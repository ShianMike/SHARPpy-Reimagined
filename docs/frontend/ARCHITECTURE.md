# Frontend architecture

Weather values belong to the backend. Keep scientific interpolation, provider
data, and profile calculations in the Rust backend. MapLibre and deck.gl
resample fields for display. Point readouts use the underlying field cell so
changing projection or display interpolation preserves the reported value.

The desktop connects the React [backend client](../../frontend/src/lib/backend/)
to [Tauri commands](../../src-tauri/src/commands/) and the shared scientific
backend. [Scientific crates](../../rust/) own native computation. Existing
[Python bridge](../../sharpmod/bridge/) and [headless rendering](../../sharpmod/rendering/)
support compatibility. The render worker isolates Qt failures from the
desktop and model work. Keep public Python imports stable through
[the compatibility modules](../../sharpmod/_compat/).

Use the [contract fixtures](../../src-tauri/contracts/README.md) to change the
bridge or public DTOs together. The [native encoder](../../src-tauri/src/backend/convert.rs)
and [TypeScript parser](../../frontend/src/lib/contracts/frames.ts) define the
SHRF binary frame. Binary payloads keep large grids out of JSON arrays and
make it possible to read cells without copying the whole grid in the UI.

Keep motion brief for weather work. Prefer opacity and transforms for large
surfaces. Keep pointer readings and the map layout responsive throughout
transitions. Honor reduced motion, including when a preference changes
during a transition. Use the existing [styles](../../frontend/src/styles/)
and [motion checks](../../frontend/scripts/check-motion.mjs).

## Running the interface

See the [source setup](../../README.md#run-v3-from-source) for the scientific
environment and the [user guide](../USAGE.md) for interface behavior. From
the frontend directory, install dependencies with `npm ci`.

| Purpose | Command |
| --- | --- |
| Desktop development | `npm run tauri -- dev` |
| Offline browser preview on localhost:5174 | `npm run dev:fixture` |
| Local browser preview with real providers on localhost:5174 | `npm run dev:browser` |
| Desktop debug build without an installer | `npm run tauri -- build --debug --no-bundle` |

Debug desktop builds discover the repo's .gribenv or .venv. Set
`SHARPPY_PYTHON` to an absolute interpreter path when using a different
environment. Use separate test data for browser previews.

## Run, test, and build

Use `npm run typecheck`, `npm run lint`, and `npm test` in the frontend
directory. For browser E2E, run `npm run build:fixture` then `npm run e2e`.
See the [frontend workflow](../../.github/workflows/frontend.yml) for
the browser smoke checks, and the [Tauri config](../../src-tauri/tauri.conf.json) and
[capabilities](../../src-tauri/capabilities/main.json) for the desktop's
permissions and updater configuration.

### Test the code you are editing

From `frontend/`, pass one or more source files to Vitest to find tests
that import them, including through other modules.

```sh
npm run test:related -- src/map/radarValues.ts
```

This runs once and fails if no tests match. For a known test file, use
`npm exec -- vitest run src/map/radarValues.test.ts` directly. Indirect file
reads, runtime-generated imports and configuration changes can fall outside
the import graph. Keep `npm test` for the complete suite and release policy.

## Windows update signing

Preserve the signing key across releases. Installed versions trust its
configured public key. See the [release workflow](../../.github/workflows/release.yml)
and [Windows release build guide](../WINDOWS_RELEASE_BUILD.md).
