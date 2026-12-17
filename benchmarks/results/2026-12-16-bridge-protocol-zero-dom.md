# Zero-DOM Bridge Framing, Borrowed Payload Views, and SIMD Base64 Validation

- **Date**: 2026-12-16
- **Branch**: `perf/bridge-protocol-zero-dom`
- **Subsystem**: Desktop Tauri bridge protocol (`src-tauri/src/python/protocol.rs`, `src-tauri/src/python/supervisor/*`) and DTO/backend validation (`src-tauri/src/backend/{convert.rs,map_ops.rs,sounding_ops.rs}`, `src-tauri/src/dto/{checks.rs,contours.rs,map.rs,soundings.rs}`, `src-tauri/src/diagnostics.rs`)
- **Profile**: `cargo test --manifest-path src-tauri/Cargo.toml --locked --release` (7 paired alternating rounds per workload on Windows x86_64, `CountedSystem` global allocator instrumentation for exact heap allocation counts and peak live bytes)

## Motivation

Every JSON-RPC frame arriving from the Python sidecar over stdout (`fields.contours`, `fields.grid`, `stations.catalog`, `soundings.analysis`, `soundings.render`, `soundings.view`, `models.catalog`) previously passed through two full DOM stages:

1. `decode_envelope` parsed the entire frame into `serde_json::Map<String, Value>`, allocating tens of thousands of intermediate `Value` nodes on geometry/station frames and copying multi-megabyte base64 strings onto the heap.
2. `decode_payload` ran `serde_json::from_value(value)`, walking the `Value` tree a second time to construct the typed Rust DTO.
3. Outbound requests cloned `params: Value` inside the supervisor gate loop and built an intermediate `json!({"id", "method", "params"})` `Value` map before serializing without an incremental byte-cap writer.
4. Several validation and sounding-render paths (`WindBarbGrid::validate`, `OpenSoundingRequest::File::validate`, `render_sounding`, `render_sounding_view`, `check_radar_legend`, `diagnostics::view_png`) still decoded base64 via scalar `base64` instead of `base64-simd`.

## Changes

1. **Zero-DOM Stage-1 Envelope Validation (`protocol.rs`, `supervisor/*`)**:
   - Enabled `serde_json`'s built-in `raw_value` feature (no new dependencies or `Cargo.lock` changes).
   - Added `RawPayload` (retaining the validated UTF-8 `String` buffer and payload byte range, compacting sparse whitespace-padded buffers so oversized frame capacity is never retained for small payloads) and `decode_envelope_owned(Vec<u8>)` using a zero-DOM `BorrowedEnvelope<'de>` (`&'de RawValue`) visitor that rejects unexpected envelope keys immediately and enforces `serde_json`'s exact 128-level recursion limit via 32-byte SWAR string/plain-byte skipping.
   - Added `decode_payload_borrowed<'a, T>` and `Supervisor::request_with` / `Router::call_with` so callers can borrow string slices (`#[serde(borrow)] Cow<'a, str>`) directly out of `RawPayload` without allocating intermediate multi-megabyte `String` copies (`BorrowedFieldGridResult<'a>`, `BorrowedRenderResult<'a>`).
2. **Zero-Clone Bounded Outbound Serialization (`protocol.rs`, `supervisor/requests.rs`)**:
   - Added `encode_request_ref` using a typed `OutboundRequest<'a, P>` serializer and `CappedVec` writer that aborts serialization immediately when an outbound frame exceeds `MAX_FRAME_BYTES` (`8 MiB`), and updated `Supervisor::send_on_child` to take `&Value` instead of cloning `params`.
3. **SIMD Base64 Decoding Across Remaining Trust Boundaries**:
   - Added `decode_standard_base64` (`base64_simd::STANDARD.decode_to_vec` with scalar `base64` fallback solely on malformed inputs to preserve exact `base64::DecodeError` offset diagnostics) for `render_sounding`, `render_sounding_view`, and `diagnostics::view_png`, and switched `WindBarbGrid::validate`, `OpenSoundingRequest::File::validate`, and `check_radar_legend` to `base64_simd::STANDARD`.

## Paired `--release` Benchmark Results

| Workload | Baseline Median | Optimized Median | Wall-Time Delta | Speedup | Heap Allocations (Before → After) | Peak Live Heap (Before → After) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `fields.contours` (`24k` segments + `120` paths + `256×256` wind + `validate`) | `15,870.5 µs` | `6,227.7 µs` | **`-60.8%`** | **`2.55×`** | `83,299 → 757` (`-99.1%`) | `13.42 MB → 2.57 MB` (`-80.8%`) |
| `stations.catalog` (`2,500` global radiosonde stations) | `2,630.0 µs` | `1,209.1 µs` | **`-54.0%`** | **`2.18×`** | `22,521 → 7,516` (`-66.6%`) | `2.05 MB → 0.66 MB` (`-67.9%`) |
| `WindBarbGrid::validate` (`512×512` packed wind grid) | `387.6 µs` | `205.6 µs` | **`-47.0%`** | **`1.89×`** | `1 → 1` | `524.3 KB → 524.3 KB` |
| `OpenSoundingRequest::File::validate` (`4 MiB` sounding upload) | `4,025.6 µs` | `2,136.4 µs` | **`-46.9%`** | **`1.88×`** | `1 → 1` | `4.19 MB → 4.19 MB` |
| `soundings.analysis` (`SoundingAnalysis` contract fixture) | `102.8 µs` | `56.6 µs` | **`-44.9%`** | **`1.82×`** | `846 → 252` (`-70.2%`) | `70.3 KB → 21.1 KB` (`-70.1%`) |
| `encode_request_ref` (`256 KiB` outbound upload request) | `176.5 µs` | `114.0 µs` | **`-35.4%`** | **`1.55×`** | `22 → 3` (`-86.4%`) | `1,050.8 KB → 524.4 KB` (`-50.1%`) |
| `soundings.render` (`1.5 MiB` PNG frame + base64 decode) | `3,312.6 µs` | `2,819.4 µs` | **`-14.9%`** | **`1.17×`** | `17 → 5` (`-70.6%`) | `4.20 MB → 3.67 MB` (`-12.5%`) |
| `fields.grid` (`2048×1024` `5.33 MiB` base64 → SHRF frame, memory optimization) | `7,468.5 µs` | `8,450 µs` | `+13%` (~`+1.0 ms` on a `120 s` budget) | `0.88×` | `45 → 15` (`-66.7%`) | `11.19 MB → 9.79 MB` (`-1.40 MB` / `-12.5%`) |

*(Note on `fields.grid`: `shrf_frame` already used `base64-simd` prior to this change; validating the 5.33 MiB raw JSON string at stage 1 before borrowing `Cow<'_, str>` at stage 2 eliminates the intermediate 5.33 MiB heap `String` allocation and drops 30 allocations at a sub-millisecond stage-1 scan trade-off.)*

## Correctness & Contract Verification

- Exact stage-1 `serde_json` recursion-limit parity verified across depths `124..=130` against `serde_json::from_slice::<Map<String, Value>>`.
- Escaped envelope keys (`"\u0069d"`, `"\u0072esult"`), invalid UTF-8 inside skipped payloads, non-integer/out-of-range frame IDs (`0`, `-1`, `-0`, `1.0`, `1e2`, `MAX_REQUEST_ID + 1`), trailing tokens, and sparse buffer compaction covered by unit tests in `src-tauri/src/python/protocol.rs`.
- Canonical and non-canonical base64 parity (`"AB=="`, `"AAB="`, `"AQ==="`, interior corruption offsets) verified against `base64::engine::general_purpose::STANDARD` in `src-tauri/src/backend/convert.rs` and `src-tauri/src/dto/contours.rs`.
- Full `src-tauri` unit, `supervisor`, and `contracts` test suites pass (`91/91`).
