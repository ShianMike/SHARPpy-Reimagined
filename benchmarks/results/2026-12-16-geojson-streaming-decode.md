# Streaming Bounded GeoJSON Decoding for NWS Alerts, SPC Outlooks, and WPC Outlooks (`2026-12-16`)

## Summary

Eliminated whole-document `serde_json::Value` DOM construction and double-pass `serde_json::from_value` tree walks across all four native GeoJSON hazard decoders in `rust/weather-core`:

1. **NWS Active Alerts & CAP Empty-Zone Verification (`alerts.rs`, `alerts/parse.rs`)**:
   - Replaced `AlertsClient::collection` -> `serde_json::from_slice::<Value>` + `serde_json::from_value::<Collection>` + per-feature `from_value::<Properties>` / `from_value::<Geometry>` with single-pass streaming `parse::snapshot_bytes` and `parse::confirm_empty_bytes` (`serde_json::Deserializer::from_slice`).
   - Evaluated `sig IN ('W', 'A')`, issuance/expiration/ends windows, and `layer == 1` storm-polygon supersession (`preferred.contains(&id)`) immediately when `"properties"` is read so `"geometry"` on advisories, inactive/expired alerts, and superseded zone alerts is skipped in zero allocations via `serde::de::IgnoredAny`.
   - Enforced `MAX_FEATURES = 4_000` and `MAX_ALERT_POINTS = 250_000` strictly during coordinate streaming (including inverted `"coordinates"`-before-`"type"` geometries without falling back to `Value`), capping initial ring capacities and preserving exact per-ring error precedence and error messages.
   - Streamed CAP `api.weather.gov/alerts/active` checks in `confirm_empty_bytes`, extracting only `pagination.next`, `exceededTransferLimit`, and `properties.{event, status, messageType, expires}` while skipping polygon geometries and multi-kilobyte CAP text descriptions via `IgnoredAny`.
2. **SPC Convective Outlooks, WPC ERO, and WPC WSSI (`geojson_stream.rs`, `spc_outlook.rs`, `wpc_outlook.rs`, `wpc_winter_outlook.rs`)**:
   - Added `geojson_stream::stream_feature_collection` with lightweight typed property extractors (`SpcProps`, `WpcEroProps`, `WssiProps`) and bounded streaming `StreamedGeometry` (`MAX_POINTS_PER_RING = 100_000`, `MAX_RINGS_PER_SHAPE = 512`).
   - Skipped `"geometry"` parsing via `IgnoredAny` whenever `FeatureProperties::wants_geometry()` disqualifies a feature (such as `DN == 0` background polygons) or after `MAX_SHAPES_PER_LAYER` / `MAX_POINTS_PER_LAYER` truncation, while still extracting `VALID`/`EXPIRE`/`ISSUE` timestamps and validating full-payload UTF-8 and JSON syntax.

## Equivalence Verification

- Verified byte-for-byte serialized JSON equivalence (`serde_json::to_vec`) on two-layer NWS `Snapshot` payloads (storms + advisories + expired + superseded zones + active watches), exact vertex/ring/area parity on SPC, WPC ERO, and WPC WSSI layers, and all 50 unit tests across `alerts`, `geojson_stream`, `spc_outlook`, `wpc_outlook`, and `wpc_winter_outlook` (including inverted key ordering, 3D coordinates, `>100,000`-point rings, `>250,000`-point alert limits, and ring-by-ring error precedence).

## Paired `--release` Benchmark Results (5 Interleaved Rounds, Median)

Environment: Windows x86_64, `rustc --release`, 5 interleaved `BEFORE (Value DOM) -> AFTER (Streaming)` rounds.

| Workload | Payload Size | Before Median (`ms`) | After Median (`ms`) | Change | Speedup |
|---|---:|---:|---:|---:|---:|
| NWS Active Alerts 2-layer `snapshot` (500 features, ~100k coords) | `2,330 KiB` | `34.535` | `6.630` | **`-80.8%`** | **`5.21×`** |
| NWS CAP `confirm_empty` status check (200 CAP features + descriptions) | `960 KiB` | `7.350` | `0.856` | **`-88.4%`** | **`8.59×`** |
| WPC Excessive Rainfall Outlook `parse_wpc_geojson` (~30k coords) | `611 KiB` | `4.345` | `1.622` | **`-62.7%`** | **`2.68×`** |
| SPC Convective Outlook `parse_outlook` (incl. `DN=0` + holes, ~36k coords) | `740 KiB` | `4.511` | `1.833` | **`-59.4%`** | **`2.46×`** |
| WPC Winter Outlook `parse_wssi_geojson` (250 fragmented shapes, ~30k coords) | `661 KiB` | `4.153` | `2.149` | **`-48.3%`** | **`1.93×`** |
