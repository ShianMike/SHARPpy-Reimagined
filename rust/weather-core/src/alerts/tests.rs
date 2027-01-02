use super::*;
use serde_json::json;
use time::format_description::well_known::Rfc3339;

fn now() -> OffsetDateTime {
    OffsetDateTime::parse("2026-10-04T21:00:00Z", &Rfc3339).unwrap()
}

fn ring() -> Value {
    json!([
        [-98.0, 34.0],
        [-96.0, 34.0],
        [-96.0, 36.0],
        [-98.0, 36.0],
        [-98.0, 34.0]
    ])
}

fn feature(id: &str, sig: &str) -> Value {
    json!({"properties": {
        "cap_id": id, "sig":sig,"phenom":"TO",
        "prod_type": if sig == "W" { "Tornado Warning" } else { "Tornado Watch" },
        "issuance":"2026-10-04T15:45:00-05:00", "expiration":"2026-10-04T22:00:00Z",
        "ends":" ", "onset":"2026-10-05T00:00:00Z", "wfo":"KOUN",
        "url":"https://api.weather.gov/alerts/example"
    }, "geometry":{
        "type":"Polygon",
        "bbox":[-98.0, 34.0, -96.0, 36.0],
        "coordinates":[ring()]
    }})
}

fn colours(layer: usize) -> parse::Colours {
    parse::colours(
        json!({"drawingInfo":{"renderer":{"uniqueValueGroups":[{"classes":[
            {"symbol":{"color":[255,0,0,255],"outline":{"color":[255,0,0,255]}},
             "values":[if layer==0 {json!(["TO","W"])} else {json!(["Tornado Warning"])}]},
            {"symbol":{"color":[255,255,0,255],"outline":{"color":[255,255,0,255]}},
             "values":[if layer==0 {json!(["TO","A"])} else {json!(["Tornado Watch"])}]}
        ]}]}}}),
        layer,
    )
    .unwrap()
}

fn snapshot(storms: Vec<Value>, zones: Vec<Value>) -> Result<(Snapshot, bool), String> {
    parse::snapshot(
        now(),
        now(),
        json!({"features": storms}),
        json!({"features": zones}),
        &colours(0),
        &colours(1),
    )
}

#[test]
fn prefers_precise_polygons_and_converts_times_without_using_future_watch_onset() {
    let mut zone = feature("warning", "W");
    zone["geometry"]["coordinates"][0][1] = json!([-95, 34]);
    let mut expired = feature("expired", "W");
    expired["properties"]["expiration"] = json!("2026-10-04T21:00:00Z");
    let (result, confirm) = snapshot(
        vec![feature("warning", "W")],
        vec![
            zone,
            feature("watch", "A"),
            expired,
            feature("advisory", "Y"),
        ],
    )
    .unwrap();
    assert!(!confirm);
    assert_eq!(result.fetched_at, "2026-10-04T21:00:00Z");
    assert_eq!(result.alerts.len(), 2);
    assert_eq!(
        serde_json::to_value(&result.alerts[0].polygons).unwrap(),
        json!([[ring()]])
    );
    assert_eq!(result.alerts[0].issued, "2026-10-04T20:45:00Z");
    assert_eq!(
        (result.alerts[0].kind, result.alerts[0].colour.as_str()),
        ("warning", "#ff0000")
    );
    assert_eq!(
        (result.alerts[1].kind, result.alerts[1].colour.as_str()),
        ("watch", "#ffff00")
    );
}

#[test]
fn retains_all_multipolygon_parts_and_zone_records() {
    let mut part = feature("watch", "A");
    part["geometry"] = json!({"type":"MultiPolygon", "coordinates":[[ring()],[ring()]]});
    let (result, _) = snapshot(vec![], vec![part, feature("watch", "A")]).unwrap();
    assert_eq!(result.alerts.len(), 1);
    assert_eq!(result.alerts[0].polygons.len(), 3);
}

#[test]
fn rejects_malformed_geometry_links_and_metadata_and_filters_inactive_alerts() {
    for (pointer, value) in [
        ("/geometry/coordinates/0/1", json!([181, 34])),
        ("/geometry/coordinates/0/4", json!([-97, 34])),
        ("/geometry/coordinates", json!([])),
        ("/geometry/type", json!("Point")),
        (
            "/properties/url",
            json!("https://api.weather.gov.evil.example/alerts"),
        ),
        (
            "/properties/url",
            json!("https://user:pass@api.weather.gov/alerts"),
        ),
        ("/properties/url", json!("http://api.weather.gov/alerts")),
        (
            "/properties/url",
            json!("https://api.weather.gov:444/alerts"),
        ),
        ("/properties/issuance", json!("2026-10-04T20:45:00")),
        ("/properties/wfo", json!("")),
    ] {
        let mut item = feature("warning", "W");
        *item.pointer_mut(pointer).unwrap() = value;
        assert!(snapshot(vec![item], vec![]).is_err(), "{pointer}");
    }
    for (key, value) in [
        ("ends", "2026-10-04T20:59:00Z"),
        ("issuance", "2026-10-04T21:01:00Z"),
    ] {
        let mut item = feature("warning", "W");
        item["properties"][key] = json!(value);
        let (result, confirm) = snapshot(vec![item], vec![]).unwrap();
        assert!(result.alerts.is_empty() && confirm);
    }
}

#[test]
fn compressed_alerts_preserve_payload_and_enforce_decoded_size() {
    let payload = vec![b'x'; 4096];
    let mut zipped = crate::bridge_cache::compress_gzip_level1(&payload).unwrap();
    let gzip = header::HeaderValue::from_static("GZip");
    assert!(zipped.len() < payload.len() - 1);
    assert_eq!(
        decode_body(None, payload.clone(), payload.len()).unwrap(),
        payload
    );
    assert_eq!(
        decode_body(Some(&gzip), zipped.clone(), payload.len()).unwrap(),
        payload
    );
    assert!(decode_body(Some(&gzip), zipped.clone(), payload.len() - 1)
        .unwrap_err()
        .contains("byte budget"));
    zipped.pop();
    assert!(decode_body(Some(&gzip), zipped, payload.len()).is_err());
}

#[test]
fn nationwide_zone_layer_preserves_more_than_half_a_million_vertices() {
    let mut zone = feature("watch", "A");
    zone["geometry"]["coordinates"] = json!([["vertices"]]);
    let ring = "[-123.456789,45.123456],".repeat(556_178);
    let body = json!({"features": [zone]})
        .to_string()
        .replace("\"vertices\"", ring.trim_end_matches(','));
    assert!(body.len() > 12 * 1024 * 1024 && body.len() <= MAX_ALERT_BYTES);
    let (snapshot, _) = parse::snapshot_bytes(
        now(),
        now(),
        br#"{"features":[]}"#,
        body.as_bytes(),
        &colours(0),
        &colours(1),
    )
    .unwrap();
    assert_eq!(snapshot.alerts[0].polygons[0][0].len(), 556_178);
}

#[test]
fn rejects_incomplete_collections_and_excessive_geometry() {
    let incomplete = json!({"features":[],"exceededTransferLimit":true});
    assert!(parse::snapshot(
        now(),
        now(),
        incomplete,
        json!({"features":[]}),
        &colours(0),
        &colours(1)
    )
    .unwrap_err()
    .contains("incomplete"));
    let mut item = feature("warning", "W");
    item["geometry"]["coordinates"] = json!([vec![[-98, 34]; MAX_ALERT_POINTS + 1]]);
    assert!(snapshot(vec![item], vec![]).unwrap_err().contains("limits"));
    let too_many = json!({"features":vec![json!({"properties":{"sig":"Y"}});4001]});
    assert!(parse::snapshot(
        now(),
        now(),
        too_many,
        json!({"features":[]}),
        &colours(0),
        &colours(1)
    )
    .is_err());
}

#[test]
fn validates_colour_bytes_and_uses_outline_for_storms() {
    for rgb in [
        json!([256, 0, 0]),
        json!([-1, 0, 0]),
        json!([1.5, 0, 0]),
        json!([true, 0, 0]),
        json!([1, 2]),
    ] {
        let style = json!({"drawingInfo":{"renderer":{"uniqueValueGroups":[{"classes":[{"symbol":{"outline":{"color":rgb}},"values":[["TO","W"]]}]}]}}});
        assert!(parse::colours(style, 0).is_err());
    }
    assert!(parse::colours(json!({}), 0).is_err());
}

#[test]
fn cap_check_prevents_false_all_clear_and_rejects_pagination() {
    let active = json!({"features":[{"properties":{"event":"Tornado Watch","status":"Actual","messageType":"Alert","expires":"2026-10-04T22:00:00Z"}}]});
    assert!(parse::confirm_empty(active.clone(), now())
        .unwrap_err()
        .contains("temporarily incomplete"));
    for (key, value) in [
        ("status", "Test"),
        ("messageType", "Cancel"),
        ("expires", "2026-10-04T21:00:00Z"),
    ] {
        let mut payload = active.clone();
        payload["features"][0]["properties"][key] = json!(value);
        assert!(parse::confirm_empty(payload, now()).is_ok());
    }
    assert!(parse::confirm_empty(
        json!({"features":[{"properties":{"event":"Frost Advisory"}}]}),
        now()
    )
    .is_ok());
    assert!(parse::confirm_empty(
        json!({"features":[],"pagination":{"next":"https://api.weather.gov/next"}}),
        now()
    )
    .is_err());
    assert!(parse::confirm_empty(json!({}), now()).is_err());
    assert!(snapshot(vec![], vec![]).unwrap().1);
    assert!(snapshot(vec![feature("warning", "W")], vec![]).unwrap().1);
}

#[test]
fn streaming_alert_bytes_handles_inverted_keys_error_envelopes_and_ring_error_precedence() {
    let sc = colours(0);
    let zc = colours(1);

    // 1. ArcGIS `"error"` envelope and non-object top-level JSON are rejected cleanly.
    assert_eq!(
        parse::snapshot_bytes(
            now(),
            now(),
            br#"{"error":{"code":500,"message":"ArcGIS error"}}"#,
            br#"{"features":[]}"#,
            &sc,
            &zc,
        )
        .unwrap_err(),
        "NWS did not return a usable alert collection"
    );
    assert!(
        parse::snapshot_bytes(now(), now(), b"{broken", br#"{"features":[]}"#, &sc, &zc)
            .unwrap_err()
            .starts_with("NWS alerts could not be read:")
    );

    // 2. `"geometry"` before `"properties"` and `"coordinates"` before `"type"` succeeds on valid polygons
    //    and enforces `MAX_ALERT_POINTS` without allocating unbounded buffers.
    let inverted_valid = br#"{"features":[{
        "geometry":{
            "coordinates":[[[-98.0,34.0],[-96.0,34.0],[-96.0,36.0],[-98.0,36.0],[-98.0,34.0]]],
            "type":"Polygon"
        },
        "properties":{
            "cap_id":"inv-1","sig":"W","phenom":"TO","prod_type":"Tornado Warning",
            "issuance":"2026-10-04T20:45:00Z","expiration":"2026-10-04T22:00:00Z",
            "wfo":"KOUN","url":"https://api.weather.gov/alerts/inv-1"
        }
    }]}"#;
    let (snap, _) = parse::snapshot_bytes(
        now(),
        now(),
        inverted_valid,
        br#"{"features":[]}"#,
        &sc,
        &zc,
    )
    .unwrap();
    assert_eq!(snap.alerts.len(), 1);
    assert_eq!(snap.alerts[0].id, "inv-1");

    // 3. When ring 0 is unclosed and ring 1 exceeds the point budget, ring 0's unclosed-boundary error
    //    is reported first (preserving exact ring-by-ring error precedence).
    let unclosed = vec![[-98.0, 34.0], [-96.0, 34.0], [-96.0, 36.0], [-97.0, 34.0]];
    let huge = vec![[-98.0, 34.0]; MAX_ALERT_POINTS + 1];
    let mut item = feature("warning", "W");
    item["geometry"] = json!({"coordinates": [unclosed, huge], "type": "Polygon"});
    assert!(snapshot(vec![item], vec![])
        .unwrap_err()
        .contains("unclosed alert boundary"));
}

#[test]
fn alert_decoders_accept_rfc7946_bbox_in_both_orders_and_enforce_validated_skip_and_duplicate_keys()
{
    let sc = colours(0);
    let zc = colours(1);

    // 1. `bbox` and extra RFC 7946 geometry members succeed in both key orders, while missing
    //    `type` or `coordinates` still fails.
    let bbox_before_coords_before_type = br#"{"features":[{
        "properties":{
            "cap_id":"bbox-inv","sig":"W","phenom":"TO","prod_type":"Tornado Warning",
            "issuance":"2026-10-04T20:45:00Z","expiration":"2026-10-04T22:00:00Z",
            "wfo":"KOUN","url":"https://api.weather.gov/alerts/bbox-inv"
        },
        "geometry":{
            "bbox":[-98.0,34.0,-96.0,36.0],
            "foreign_member":{"crs":"EPSG:4326"},
            "coordinates":[[[-98.0,34.0],[-96.0,34.0],[-96.0,36.0],[-98.0,36.0],[-98.0,34.0]]],
            "type":"Polygon"
        }
    }]}"#;
    let (snap, _) = parse::snapshot_bytes(
        now(),
        now(),
        bbox_before_coords_before_type,
        br#"{"features":[]}"#,
        &sc,
        &zc,
    )
    .unwrap();
    assert_eq!(snap.alerts.len(), 1);
    assert_eq!(snap.alerts[0].id, "bbox-inv");

    let missing_type_with_bbox = br#"{"features":[{
        "properties":{
            "cap_id":"no-type","sig":"W","phenom":"TO","prod_type":"Tornado Warning",
            "issuance":"2026-10-04T20:45:00Z","expiration":"2026-10-04T22:00:00Z",
            "wfo":"KOUN","url":"https://api.weather.gov/alerts/no-type"
        },
        "geometry":{
            "bbox":[-98.0,34.0,-96.0,36.0],
            "coordinates":[[[-98.0,34.0],[-96.0,34.0],[-96.0,36.0],[-98.0,36.0],[-98.0,34.0]]]
        }
    }]}"#;
    assert_eq!(
        parse::snapshot_bytes(
            now(),
            now(),
            missing_type_with_bbox,
            br#"{"features":[]}"#,
            &sc,
            &zc
        )
        .unwrap_err(),
        "NWS supplied an invalid alert geometry"
    );

    // 2. Duplicate keys obey last-member-wins across top-level `features`, feature `properties` &
    //    `geometry`, geometry `type` & `coordinates`, and CAP `confirm_empty_bytes`.
    let dup_snapshot = br#"{
        "exceededTransferLimit": true,
        "exceededTransferLimit": false,
        "features": "overwritten",
        "features": [{
            "properties": {"sig": "W", "cap_id": ""},
            "properties": {
                "cap_id": "", "cap_id": "dup-ok",
                "sig": "Y", "sig": "W",
                "phenom": "TO",
                "prod_type": "Tornado Warning",
                "issuance": "2026-10-04T20:45:00Z",
                "expiration": "2026-10-04T22:00:00Z",
                "wfo": "KOUN",
                "url": "https://api.weather.gov/alerts/dup-ok"
            },
            "geometry": {"type": "Point", "coordinates": [0, 0]},
            "geometry": {
                "type": "Point",
                "coordinates": [],
                "type": "Polygon",
                "coordinates": [[[-98.0,34.0],[-96.0,34.0],[-96.0,36.0],[-98.0,36.0],[-98.0,34.0]]]
            }
        }]
    }"#;
    let (dup_res, _) =
        parse::snapshot_bytes(now(), now(), dup_snapshot, br#"{"features":[]}"#, &sc, &zc).unwrap();
    assert_eq!(dup_res.alerts.len(), 1);
    assert_eq!(dup_res.alerts[0].id, "dup-ok");

    assert_eq!(
        parse::snapshot_bytes(
            now(),
            now(),
            br#"{"features":[],"features":null}"#,
            br#"{"features":[]}"#,
            &sc,
            &zc,
        )
        .unwrap_err(),
        "NWS returned an incomplete alert collection"
    );

    let dup_cap = br#"{
        "pagination": {"next": "https://api.weather.gov/next"},
        "pagination": {"next": "https://api.weather.gov/next", "next": null},
        "features": [{"properties": {"event": "Tornado Warning", "status": "Actual", "messageType": "Alert", "expires": "2026-10-04T22:00:00Z"}}],
        "features": [{
            "properties": {"event": "Tornado Warning", "status": "Actual", "messageType": "Alert", "expires": "2026-10-04T22:00:00Z"},
            "properties": {"event": "Frost Advisory"}
        }]
    }"#;
    assert!(parse::confirm_empty_bytes(dup_cap, now()).is_ok());

    // 3. Up-front UTF-8, lone surrogates, `1e400`, and >128 nesting depth are rejected everywhere.
    let mut bad_utf8 = br#"{"extra":""#.to_vec();
    bad_utf8.push(0xff);
    bad_utf8.extend_from_slice(br#"","features":[]}"#);
    assert!(
        parse::snapshot_bytes(now(), now(), &bad_utf8, br#"{"features":[]}"#, &sc, &zc)
            .unwrap_err()
            .starts_with("NWS alerts could not be read:")
    );
    assert!(
        parse::snapshot_bytes(now(), now(), br#"{"features":[]}"#, &bad_utf8, &sc, &zc)
            .unwrap_err()
            .starts_with("NWS alerts could not be read:")
    );
    assert!(parse::confirm_empty_bytes(&bad_utf8, now())
        .unwrap_err()
        .starts_with("NWS alerts could not be read:"));

    let nested = |d: usize| format!("{}{}{}", "[".repeat(d), "0", "]".repeat(d));
    for bad in [
        r#"{"extra":"\uD800","features":[]}"#.to_owned(),
        r#"{"extra":1e400,"features":[]}"#.to_owned(),
        r#"{"features":["\uD800"],"features":[]}"#.to_owned(),
        r#"{"features":[{"properties":{"sig":"Y"},"geometry":{"bbox":[1e400]}}]}"#.to_owned(),
        r#"{"features":[{"properties":{"cap_id":"a","sig":"W","phenom":"TO","prod_type":"Tornado Warning","issuance":"2026-10-04T20:45:00Z","expiration":"2026-10-04T22:00:00Z","wfo":"KOUN","url":"https://api.weather.gov/alerts/a"},"geometry":{"type":"Polygon","bbox":["\uD800"],"coordinates":[[[-98.0,34.0],[-96.0,34.0],[-96.0,36.0],[-98.0,36.0],[-98.0,34.0]]]}}]}"#.to_owned(),
        format!(r#"{{"extra":{},"features":[]}}"#, nested(127)),
        format!(
            r#"{{"features":[{{"properties":{{"sig":"Y"}},"geometry":{}}}]}}"#,
            nested(125)
        ),
    ] {
        assert!(
            parse::snapshot_bytes(now(), now(), bad.as_bytes(), br#"{"features":[]}"#, &sc, &zc)
                .unwrap_err()
                .starts_with("NWS alerts could not be read:"),
            "snapshot should reject: {bad}"
        );
    }

    for bad_cap in [
        r#"{"extra":"\uD800","features":[]}"#.to_owned(),
        r#"{"extra":1e400,"features":[]}"#.to_owned(),
        r#"{"features":[1e400],"features":[]}"#.to_owned(),
        format!(r#"{{"extra":{},"features":[]}}"#, nested(127)),
    ] {
        assert!(
            parse::confirm_empty_bytes(bad_cap.as_bytes(), now())
                .unwrap_err()
                .starts_with("NWS alerts could not be read:"),
            "CAP confirm_empty should reject: {bad_cap}"
        );
    }

    // 127 total containers (root `{` + 126 nested arrays) succeeds.
    let ok_127 = format!(r#"{{"extra":{},"features":[]}}"#, nested(126));
    assert!(parse::snapshot_bytes(
        now(),
        now(),
        ok_127.as_bytes(),
        br#"{"features":[]}"#,
        &sc,
        &zc
    )
    .is_ok());
    assert!(parse::confirm_empty_bytes(ok_127.as_bytes(), now()).is_ok());
}

#[test]
fn bounds_empty_ring_and_polygon_retention_while_still_validating_trailing_coordinates() {
    use crate::alerts::parse::geometry::{AlertGeometrySeed, BoundedGeomOutcome};
    use crate::geojson_stream::skip::ROOT_DEPTH;
    use serde::de::DeserializeSeed;

    let sc = colours(0);
    let zc = colours(1);
    let valid_ring = "[[-98.0,34.0],[-96.0,34.0],[-96.0,36.0],[-98.0,36.0],[-98.0,34.0]]";
    let many_empty = vec!["[]"; 10_000].join(",");

    // (a) Thousands of empty `[]` rings and empty `[]` polygons retain only the valid prefix +
    //     the first empty component, and produce the exact expected validation error kind.
    let empty_rings_geom =
        format!(r#"{{"type":"Polygon","coordinates":[{valid_ring},{many_empty}]}}"#);
    let mut de = serde_json::Deserializer::from_str(&empty_rings_geom);
    match AlertGeometrySeed::deserialize(
        AlertGeometrySeed {
            remaining_depth: ROOT_DEPTH,
            max_store: MAX_ALERT_POINTS + 1,
        },
        &mut de,
    )
    .unwrap()
    {
        BoundedGeomOutcome::Valid(polygons) => {
            assert_eq!(polygons.len(), 1);
            assert_eq!(
                polygons[0].len(),
                2,
                "must stop retaining past first empty ring"
            );
        }
        BoundedGeomOutcome::Invalid => panic!("expected structurally valid empty rings"),
    }

    let empty_polys_geom =
        format!(r#"{{"type":"MultiPolygon","coordinates":[[{valid_ring}],{many_empty}]}}"#);
    let mut de = serde_json::Deserializer::from_str(&empty_polys_geom);
    match AlertGeometrySeed::deserialize(
        AlertGeometrySeed {
            remaining_depth: ROOT_DEPTH,
            max_store: MAX_ALERT_POINTS + 1,
        },
        &mut de,
    )
    .unwrap()
    {
        BoundedGeomOutcome::Valid(polygons) => {
            assert_eq!(
                polygons.len(),
                2,
                "must stop retaining past first empty polygon"
            );
        }
        BoundedGeomOutcome::Invalid => panic!("expected structurally valid empty polygons"),
    }

    let wrap_alert = |geom_json: &str| {
        format!(
            r#"{{"features":[{{"properties":{{"cap_id":"emp","sig":"W","phenom":"TO","prod_type":"Tornado Warning","issuance":"2026-10-04T20:45:00Z","expiration":"2026-10-04T22:00:00Z","wfo":"KOUN","url":"https://api.weather.gov/alerts/emp"}},"geometry":{geom_json}}}]}}"#
        )
    };
    assert_eq!(
        parse::snapshot_bytes(
            now(),
            now(),
            wrap_alert(&empty_rings_geom).as_bytes(),
            br#"{"features":[]}"#,
            &sc,
            &zc
        )
        .unwrap_err(),
        "NWS alert geometry exceeds the supported limits"
    );
    assert_eq!(
        parse::snapshot_bytes(
            now(),
            now(),
            wrap_alert(&empty_polys_geom).as_bytes(),
            br#"{"features":[]}"#,
            &sc,
            &zc
        )
        .unwrap_err(),
        "NWS supplied an empty alert polygon"
    );

    // (b) Trailing malformed coordinates after empty `[]` rings or empty `[]` polygons still
    //     trigger invalid-geometry rejection.
    let bad_after_empty_rings =
        format!(r#"{{"type":"Polygon","coordinates":[{many_empty},[["bad"]]]}}"#);
    let bad_ring_elem = format!(r#"{{"type":"Polygon","coordinates":[{many_empty},["bad"]]}}"#);
    let bad_after_empty_polys =
        format!(r#"{{"type":"MultiPolygon","coordinates":[{many_empty},[[["bad"]]]]}}"#);
    let bad_poly_elem =
        format!(r#"{{"type":"MultiPolygon","coordinates":[{many_empty},["bad"]]}}"#);
    for bad_geom in [
        &bad_after_empty_rings,
        &bad_ring_elem,
        &bad_after_empty_polys,
        &bad_poly_elem,
    ] {
        assert_eq!(
            parse::snapshot_bytes(
                now(),
                now(),
                wrap_alert(bad_geom).as_bytes(),
                br#"{"features":[]}"#,
                &sc,
                &zc
            )
            .unwrap_err(),
            "NWS supplied an invalid alert geometry",
            "expected invalid geometry for: {bad_geom}"
        );
    }
}

#[tokio::test]
async fn uncached_history_is_rejected_before_the_network() {
    let client = AlertsClient::default();
    for valid in [
        now() - time::Duration::minutes(1),
        now() + time::Duration::seconds(6),
    ] {
        assert_eq!(
            client.fetch(valid, now()).await.unwrap_err(),
            HISTORY_UNAVAILABLE
        );
    }
}

#[tokio::test]
async fn colour_lookup_and_snapshot_fetch_ignore_raw_value_sentinel_keys() {
    let storm_colours_raw = br#"{
        "$serde_json::private::RawValue": "not-json",
        "extra": { "$serde_json::private::RawValue": "not-json" },
        "drawingInfo": {
            "$serde_json::private::RawValue": "not-json",
            "renderer": {
                "uniqueValueGroups": [{
                    "classes": [{
                        "$serde_json::private::RawValue": "not-json",
                        "symbol": {
                            "$serde_json::private::RawValue": "not-json",
                            "outline": { "color": [255, 0, 0, 255] }
                        },
                        "values": [["TO", "W"]]
                    }]
                }]
            }
        }
    }"#;
    let zone_colours_raw = br#"{
        "$serde_json::private::RawValue": "not-json",
        "drawingInfo": {
            "renderer": {
                "uniqueValueGroups": [{
                    "classes": [{
                        "$serde_json::private::RawValue": "not-json",
                        "symbol": { "color": [255, 255, 0, 255] },
                        "values": [["Tornado Watch"]]
                    }]
                }]
            }
        }
    }"#;

    // Sanity check: ordinary `serde_json::Value` deserialization under `features = ["raw_value"]`
    // rejects this payload, whereas literal deserialization treats the reserved key as data.
    assert!(serde_json::from_slice::<Value>(storm_colours_raw).is_err());

    let mut responses = std::collections::HashMap::new();
    for (layer, body) in [
        (0usize, storm_colours_raw.as_slice()),
        (1, zone_colours_raw.as_slice()),
    ] {
        let mut colour_url = Url::parse(&format!("{BASE}/{layer}")).unwrap();
        colour_url.query_pairs_mut().append_pair("f", "json");
        responses.insert(colour_url.into(), body.to_vec());

        let mut query_url = Url::parse(&format!("{BASE}/{layer}/query")).unwrap();
        query_url.query_pairs_mut().extend_pairs([
            ("f", "geojson"),
            ("where", "sig IN ('W','A')"),
            ("outFields", "*"),
            ("outSR", "4326"),
            ("geometryPrecision", "6"),
            ("resultRecordCount", "4000"),
        ]);
        if layer == 1 {
            query_url
                .query_pairs_mut()
                .append_pair("maxAllowableOffset", "0.001");
        }
        let features = if layer == 0 {
            vec![feature("warning", "W")]
        } else {
            vec![feature("watch", "A")]
        };
        responses.insert(
            query_url.into(),
            serde_json::to_vec(&json!({ "features": features })).unwrap(),
        );
    }

    let client = AlertsClient {
        client: Err("mocked".into()),
        colours: std::array::from_fn(|_| Mutex::new(None)),
        responses: Some(responses),
    };
    let result = client.fetch(now(), now()).await.unwrap();
    assert_eq!(result.alerts.len(), 2);
    assert_eq!(result.alerts[0].colour, "#ff0000");
    assert_eq!(result.alerts[1].colour, "#ffff00");
}

#[tokio::test]
async fn detail_preserves_the_selected_bulletin_and_optional_instructions() {
    let id = "urn:oid:2.49.0.1.840.0.abc123.001.1";
    let url = format!("https://api.weather.gov/alerts/{id}");
    let mut props = json!({
        "id": id, "senderName": "NWS Norman OK", "areaDesc": "Cleveland, OK",
        "description": "First paragraph.\n\n* IMPACTS...Second paragraph.",
        "instruction": "First line.\nSecond line.",
    });
    let mut client = AlertsClient::default();
    let response = |props: &Value| {
        Some(std::collections::HashMap::from([(
            url.clone(),
            json!({ "properties": props }).to_string().into_bytes(),
        )]))
    };
    client.responses = response(&props);
    let detail = client.detail(id).await.unwrap();
    assert_eq!(serde_json::to_value(detail).unwrap(), props);
    props["instruction"] = Value::Null;
    client.responses = response(&props);
    assert_eq!(client.detail(id).await.unwrap().instruction, None);
    props["description"] = json!("  ");
    client.responses = response(&props);
    assert!(client.detail(id).await.is_err());
    props["description"] = json!("A different bulletin.");
    props["id"] = json!("urn:oid:2.49.0.1.840.0.abc123.002.1");
    client.responses = response(&props);
    assert!(client.detail(id).await.is_err());
    for bad in [
        "",
        "active",
        "https://example.org",
        "urn:oid:../active",
        "urn:oid:1?q=a",
        "urn:oid:",
    ] {
        assert_eq!(client.detail(bad).await.unwrap_err(), INVALID_ALERT_ID);
    }
}

#[tokio::test]
#[ignore = "live NWS warning/watch schemas; run explicitly"]
async fn live_nws_snapshot_has_consistent_geometry_and_times() {
    let now = OffsetDateTime::now_utc();
    let started = std::time::Instant::now();
    let client = AlertsClient::default();
    let result = client.fetch(now, now).await.unwrap();
    assert_eq!(result.valid_time, result.fetched_at);
    for alert in &result.alerts {
        assert!(!alert.polygons.is_empty());
        assert!(alert.issued <= result.fetched_at && result.fetched_at < alert.expires);
    }
    for kind in ["warning", "watch"] {
        if let Some(alert) = result.alerts.iter().find(|a| a.kind == kind) {
            let detail = client.detail(&alert.id).await.unwrap();
            assert_eq!(detail.id, alert.id);
            assert!(!detail.description.is_empty());
            println!("{}: {} characters", alert.event, detail.description.len());
        }
    }
    println!(
        "Native NWS snapshot: alerts={}, elapsed={:?}",
        result.alerts.len(),
        started.elapsed()
    );
}
