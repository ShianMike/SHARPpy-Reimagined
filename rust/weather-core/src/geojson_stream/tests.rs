use crate::spc_outlook::parse_outlook;
use crate::wpc_outlook::parse_wpc_geojson;
use crate::wpc_winter_outlook::parse_wssi_geojson;
use serde_json::json;

fn small_box_ring(lon: f64, lat: f64, size: f64) -> [[f64; 2]; 5] {
    [
        [lon, lat],
        [lon + size, lat],
        [lon + size, lat + size],
        [lon, lat + size],
        [lon, lat],
    ]
}

fn nested_arrays(depth: usize) -> String {
    format!("{}{}{}", "[".repeat(depth), "0", "]".repeat(depth))
}

#[test]
fn streaming_decoders_preserve_inverted_keys_3d_coords_and_skipped_feature_timestamps() {
    let raw = br#"{
        "type": "FeatureCollection",
        "features": [
            {
                "properties": {
                    "DN": 0,
                    "VALID": "202605141200",
                    "EXPIRE": "202605151200",
                    "ISSUE": "202605141130"
                },
                "geometry": {
                    "type": "Polygon",
                    "coordinates": [[[-98.0, 35.0], [-95.0, 35.0], [-95.0, 37.0], [-98.0, 35.0]]]
                }
            },
            null,
            {
                "geometry": {
                    "coordinates": [[[
                        [-99.0, 34.0, 150.0],
                        [-99.0, 34.0, 200.0],
                        [-94.0, 34.0, 150.0],
                        [-94.0, 38.0],
                        [-99.0, 38.0],
                        [-99.0, 34.0]
                    ]]],
                    "type": "MultiPolygon"
                },
                "properties": {
                    "DN": 15,
                    "LABEL": 0.15
                }
            }
        ]
    }"#;
    let layer = parse_outlook(raw, "https://example.com/spc", 1, "Day 1", "torn").unwrap();
    assert_eq!(layer.valid_from.as_deref(), Some("2026-05-14T12:00:00Z"));
    assert_eq!(layer.valid_to.as_deref(), Some("2026-05-15T12:00:00Z"));
    assert_eq!(layer.issued.as_deref(), Some("2026-05-14T11:30:00Z"));
    assert_eq!(layer.areas.len(), 1);
    assert_eq!(layer.areas[0].label, "15%");
    assert_eq!(layer.areas[0].rings.len(), 1);
    assert_eq!(layer.areas[0].rings[0].len(), 4);
}

#[test]
fn streaming_decoders_preserve_exact_top_level_and_ring_bound_errors() {
    assert!(parse_outlook(&[0xff, 0xfe], "u", 1, "d", "cat")
        .unwrap_err()
        .starts_with("outlook payload is not UTF-8:"));
    assert!(parse_outlook(b"[1, 2", "u", 1, "d", "cat")
        .unwrap_err()
        .starts_with("outlook payload is not valid JSON:"));
    assert_eq!(
        parse_outlook(b"[1, 2]", "u", 1, "d", "cat").unwrap_err(),
        "outlook payload is not a GeoJSON object"
    );
    assert_eq!(
        parse_wpc_geojson(br#"{"features":null}"#, 1, "u").unwrap_err(),
        "WPC outlook payload has no feature list"
    );
    assert_eq!(
        parse_wssi_geojson(br#"{"type":"FeatureCollection"}"#, 1, "Overall impact").unwrap_err(),
        "WPC WSSI payload has no feature list"
    );

    let big_ring: Vec<[f64; 2]> = (0..100_001)
        .map(|i| [-100.0 + (i % 50) as f64 * 0.1, 35.0 + (i % 30) as f64 * 0.1])
        .collect();
    let small_ring = small_box_ring(-98.0, 35.0, 2.0);
    let payload = json!({
        "type": "FeatureCollection",
        "features": [{
            "properties": {
                "DN": 3, "LABEL": "MRGL",
                "VALID": "202605141200", "EXPIRE": "202605151200", "ISSUE": "202605141130"
            },
            "geometry": {
                "coordinates": [big_ring, small_ring],
                "type": "Polygon"
            }
        }]
    })
    .to_string();
    let layer = parse_outlook(payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
    assert_eq!(layer.areas.len(), 1);
    assert_eq!(layer.areas[0].rings.len(), 1);
    assert_eq!(layer.areas[0].rings[0].len(), 4);
}

#[test]
fn validated_skip_rejects_surrogates_invalid_utf8_overflow_floats_and_deep_nesting() {
    // Invalid UTF-8 inside an otherwise skipped top-level string field.
    let mut bad_utf8 = br#"{"extra":""#.to_vec();
    bad_utf8.push(0xff);
    bad_utf8.extend_from_slice(br#"","features":[]}"#);
    assert!(parse_outlook(&bad_utf8, "u", 1, "d", "cat")
        .unwrap_err()
        .starts_with("outlook payload is not UTF-8:"));

    // Lone surrogates and out-of-range floats across skipped fields and overwritten RawValues.
    let bad_json_cases: Vec<String> = vec![
        r#"{"extra":"\uD800","features":[]}"#.into(),
        r#"{"extra":1e400,"features":[]}"#.into(),
        r#"{"features":["\uD800"],"features":[]}"#.into(),
        r#"{"features":[{"properties":{"DN":0,"extra":"\uD800"},"geometry":null}]}"#.into(),
        r#"{"features":[{"properties":{"DN":0},"geometry":{"extra":1e400}}]}"#.into(),
        r#"{"features":[{"properties":{"DN":3,"LABEL":"MRGL"},"geometry":{"type":"Polygon","coordinates":["\uD800"],"coordinates":[]}}]}"#.into(),
        r#"{"features":[{"properties":{"DN":3,"LABEL":"MRGL"},"geometry":{"type":"Point","coordinates":[1e400]}}]}"#.into(),
        // Root `{` is depth 1: 127 nested arrays inside `"extra"` hits total container depth 128 -> error!
        format!(r#"{{"extra":{},"features":[]}}"#, nested_arrays(127)),
        // Root `{` (1) + `"features": [` (2) + Feature `{` (3) + `"geometry": {` (4):
        // 124 nested arrays inside `"coordinates"` hits total container depth 128 -> error!
        format!(
            r#"{{"features":[{{"properties":{{"DN":3,"LABEL":"MRGL"}},"geometry":{{"type":"Point","coordinates":{}}}}}]}}"#,
            nested_arrays(124)
        ),
    ];
    for (idx, case) in bad_json_cases.iter().enumerate() {
        let err = parse_outlook(case.as_bytes(), "u", 1, "d", "cat").unwrap_err();
        assert!(
            err.starts_with("outlook payload is not valid JSON:"),
            "case {idx} expected JSON error, got: {err}"
        );
    }

    // Exactly 127 total containers (root `{` + 126 nested arrays) is valid in serde_json.
    let ok_depth = format!(r#"{{"extra":{},"features":[]}}"#, nested_arrays(126));
    assert!(parse_outlook(ok_depth.as_bytes(), "u", 1, "d", "cat").is_ok());
}

#[test]
fn duplicate_keys_follow_last_member_wins_and_recover_null_ring_in_both_orders() {
    // Duplicate top-level `"features"`: final member wins.
    assert_eq!(
        parse_outlook(
            br#"{"features":[],"features":null}"#,
            "u",
            1,
            "Day 1",
            "cat"
        )
        .unwrap_err(),
        "outlook payload has no feature list"
    );

    // Duplicate `features`, `properties`, `geometry`, `type`, `coordinates`, and `SpcProps` keys,
    // plus `[null, validRing]` recovery in BOTH key orders (`type` first and `coordinates` first).
    let spc_dup = br#"{
        "features": null,
        "features": [
            {
                "properties": {"DN": 8, "LABEL": "HIGH"},
                "properties": {
                    "DN": 0,
                    "DN": 3,
                    "LABEL": "HIGH",
                    "LABEL": "MRGL",
                    "VALID": "bad",
                    "VALID": "202605141200",
                    "EXPIRE": "202605151200",
                    "ISSUE": "202605141130"
                },
                "geometry": {"type": "Polygon", "coordinates": []},
                "geometry": {
                    "coordinates": "ignored",
                    "coordinates": [null, [[-98.0, 35.0], [-95.0, 35.0], [-95.0, 37.0], [-98.0, 37.0], [-98.0, 35.0]]],
                    "type": "Point",
                    "type": "Polygon"
                }
            },
            {
                "properties": {"DN": 4, "LABEL": "SLGT"},
                "geometry": {
                    "type": "Polygon",
                    "coordinates": [null, [[-94.0, 35.0], [-92.0, 35.0], [-92.0, 37.0], [-94.0, 37.0], [-94.0, 35.0]]]
                }
            }
        ]
    }"#;
    let spc_layer = parse_outlook(spc_dup, "u", 1, "Day 1", "cat").unwrap();
    assert_eq!(
        spc_layer.valid_from.as_deref(),
        Some("2026-05-14T12:00:00Z")
    );
    assert_eq!(spc_layer.areas.len(), 2);
    assert_eq!(spc_layer.areas[0].label, "MRGL");
    assert_eq!(spc_layer.areas[1].label, "SLGT");

    // Duplicate keys in `WpcEroProps` and `WssiProps`.
    let ero_dup = br#"{
        "features": [{
            "properties": {
                "dn": 0, "dn": 2,
                "outlook": "Ignored", "outlook": "Slight (At Least 15%)",
                "start_time": "bad", "start_time": "2026-11-25 12:00:00",
                "end_time": "2026-11-26 12:00:00",
                "issue_time": "2026-11-25 00:50:00"
            },
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[-78.0, 34.0], [-75.0, 34.0], [-75.0, 36.0], [-78.0, 36.0], [-78.0, 34.0]]]
            }
        }]
    }"#;
    let ero_layer = parse_wpc_geojson(ero_dup, 1, "u").unwrap().unwrap();
    assert_eq!(ero_layer.areas.len(), 1);
    assert_eq!(ero_layer.areas[0].label, "SLGT");

    let wssi_dup = br#"{
        "features": [{
            "properties": {
                "impact": "NONE", "impact": "MAJOR",
                "start_time": "bad", "start_time": "00Z 11/25/26",
                "end_time": "00Z 11/26/26",
                "issue_time": "2026-11-25 0515Z"
            },
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[-105.0, 38.0], [-103.0, 38.0], [-103.0, 40.0], [-105.0, 40.0], [-105.0, 38.0]]]
            }
        }]
    }"#;
    let wssi_layer = parse_wssi_geojson(wssi_dup, 1, "Overall impact")
        .unwrap()
        .unwrap();
    assert_eq!(wssi_layer.areas.len(), 1);
    assert_eq!(wssi_layer.areas[0].label, "MAJOR");
}

#[test]
fn spc_numeric_label_preserves_json_number_formatting() {
    let payload = br#"{
        "type": "FeatureCollection",
        "features": [
            {
                "properties": {
                    "DN": 3,
                    "LABEL": 0.0,
                    "VALID": "202605141200",
                    "EXPIRE": "202605151200",
                    "ISSUE": "202605141130"
                },
                "geometry": {
                    "type": "Polygon",
                    "coordinates": [[[-98.0, 35.0], [-96.0, 35.0], [-96.0, 37.0], [-98.0, 37.0], [-98.0, 35.0]]]
                }
            },
            {
                "properties": {
                    "DN": 3,
                    "LABEL": 0
                },
                "geometry": {
                    "type": "Polygon",
                    "coordinates": [[[-94.0, 35.0], [-92.0, 35.0], [-92.0, 37.0], [-94.0, 37.0], [-94.0, 35.0]]]
                }
            }
        ]
    }"#;
    let layer = parse_outlook(payload, "u", 1, "Day 1", "cat").unwrap();
    assert_eq!(layer.areas.len(), 2);
    assert_eq!(layer.areas[0].label, "0.0");
    assert_eq!(layer.areas[1].label, "0");
}

#[test]
fn multipolygon_streams_past_4096_children_in_spc_ero_and_wssi() {
    let mut children: Vec<Vec<[[f64; 2]; 5]>> = (0..4_097)
        .map(|idx| {
            let lon = -120.0 + (idx % 64) as f64 * 0.5;
            let lat = 25.0 + (idx / 64) as f64 * 0.3;
            vec![small_box_ring(lon, lat, 0.1)]
        })
        .collect();

    let spc_payload = json!({
        "type": "FeatureCollection",
        "features": [{
            "properties": {
                "DN": 3, "LABEL": "MRGL",
                "VALID": "202605141200", "EXPIRE": "202605151200", "ISSUE": "202605141130"
            },
            "geometry": {
                "type": "MultiPolygon",
                "coordinates": children
            }
        }]
    })
    .to_string();
    let spc_layer = parse_outlook(spc_payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
    assert_eq!(spc_layer.areas.len(), 4_097);

    let ero_payload = json!({
        "type": "FeatureCollection",
        "features": [{
            "properties": {
                "dn": 1,
                "outlook": "Marginal (At Least 5%)",
                "start_time": "2026-11-25 12:00:00",
                "end_time": "2026-11-26 12:00:00",
                "issue_time": "2026-11-25 00:50:00"
            },
            "geometry": {
                "type": "MultiPolygon",
                "coordinates": children
            }
        }]
    })
    .to_string();
    let ero_layer = parse_wpc_geojson(ero_payload.as_bytes(), 1, "u")
        .unwrap()
        .unwrap();
    assert_eq!(ero_layer.areas.len(), 4_097);

    // Make child #4,097 (index 4,096) in WSSI a huge 10x10-degree polygon so it must outrank
    // all 4,096 earlier 0.1x0.1-degree polygons.
    children[4_096] = vec![small_box_ring(-85.0, 30.0, 10.0)];
    let wssi_payload = json!({
        "type": "FeatureCollection",
        "features": [{
            "properties": {
                "impact": "MODERATE",
                "start_time": "00Z 11/25/26",
                "end_time": "00Z 11/26/26",
                "issue_time": "2026-11-25 0515Z"
            },
            "geometry": {
                "type": "MultiPolygon",
                "coordinates": children
            }
        }]
    })
    .to_string();
    let wssi_layer = parse_wssi_geojson(wssi_payload.as_bytes(), 1, "Overall impact")
        .unwrap()
        .unwrap();
    assert_eq!(wssi_layer.areas.len(), 200);
    assert!(
        wssi_layer
            .areas
            .iter()
            .any(|area| area.bounds == [-85.0, -75.0, 30.0, 40.0]),
        "expected large 4,097th MultiPolygon child to be selected in WSSI"
    );
}

#[test]
fn timestamps_are_scanned_after_256_feature_cap_and_point_budget_truncation() {
    // 256 features without timestamps, followed by feature #257 (index 256) carrying the valid window.
    let ring = small_box_ring(-98.0, 35.0, 1.0);
    let mut spc_features: Vec<serde_json::Value> = (0..256)
        .map(|_| {
            json!({
                "properties": { "DN": 3, "LABEL": "MRGL" },
                "geometry": { "type": "Polygon", "coordinates": [ring] }
            })
        })
        .collect();
    spc_features.push(json!({
        "properties": {
            "DN": 8,
            "LABEL": "HIGH",
            "VALID": "202605141200",
            "EXPIRE": "202605151200",
            "ISSUE": "202605141130"
        },
        "geometry": {
            "type": "Polygon",
            "coordinates": [small_box_ring(-90.0, 35.0, 2.0)]
        }
    }));
    let spc_257 = json!({ "type": "FeatureCollection", "features": spc_features }).to_string();
    let spc_layer = parse_outlook(spc_257.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
    assert_eq!(spc_layer.areas.len(), 256);
    assert!(spc_layer.areas.iter().all(|a| a.label == "MRGL"));
    assert_eq!(
        spc_layer.valid_from.as_deref(),
        Some("2026-05-14T12:00:00Z")
    );
    assert_eq!(spc_layer.valid_to.as_deref(), Some("2026-05-15T12:00:00Z"));
    assert_eq!(spc_layer.issued.as_deref(), Some("2026-05-14T11:30:00Z"));

    // Invalid JSON inside feature #257's skipped geometry must still be rejected by ValidatedSkip.
    let mut bad_257 = spc_257[..spc_257.len() - 2].to_owned();
    bad_257.push_str(
        r#",{"properties":{"DN":8,"LABEL":"HIGH"},"geometry":{"type":"Polygon","extra":"\uD800","coordinates":[]}}]}"#,
    );
    assert!(parse_outlook(bad_257.as_bytes(), "u", 1, "Day 1", "cat")
        .unwrap_err()
        .starts_with("outlook payload is not valid JSON:"));

    // WPC ERO: 256 features without timestamps followed by feature #257 supplying valid window.
    let mut ero_features: Vec<serde_json::Value> = (0..256)
        .map(|_| {
            json!({
                "properties": { "dn": 1, "outlook": "Marginal (At Least 5%)" },
                "geometry": { "type": "Polygon", "coordinates": [ring] }
            })
        })
        .collect();
    ero_features.push(json!({
        "properties": {
            "dn": 4,
            "outlook": "High (At Least 70%)",
            "start_time": "2026-11-25 12:00:00",
            "end_time": "2026-11-26 12:00:00",
            "issue_time": "2026-11-25 00:50:00"
        },
        "geometry": { "type": "Polygon", "coordinates": [ring] }
    }));
    let ero_257 = json!({ "type": "FeatureCollection", "features": ero_features }).to_string();
    let ero_layer = parse_wpc_geojson(ero_257.as_bytes(), 1, "u")
        .unwrap()
        .unwrap();
    assert_eq!(ero_layer.areas.len(), 256);
    assert!(ero_layer.areas.iter().all(|a| a.label == "MRGL"));
    assert_eq!(
        ero_layer.valid_from.as_deref(),
        Some("2026-11-25T12:00:00Z")
    );
    assert_eq!(ero_layer.valid_to.as_deref(), Some("2026-11-26T12:00:00Z"));
    assert_eq!(ero_layer.issued.as_deref(), Some("2026-11-25T00:50:00Z"));

    // Point-budget truncation on feature #0 (6 * 90,000 = 540,000 > 500,000 points),
    // followed by feature #1 supplying the timestamps.
    let dense_ring: Vec<[f64; 2]> = (0..90_000)
        .map(|i| {
            let angle = (i as f64) * 0.00005;
            [-95.0 + angle.cos(), 36.0 + angle.sin()]
        })
        .collect();
    let point_trunc_payload = json!({
        "type": "FeatureCollection",
        "features": [
            {
                "properties": { "DN": 3, "LABEL": "MRGL" },
                "geometry": {
                    "type": "MultiPolygon",
                    "coordinates": [[&dense_ring], [&dense_ring], [&dense_ring], [&dense_ring], [&dense_ring], [&dense_ring]]
                }
            },
            {
                "properties": { "DN": 8, "LABEL": "HIGH", "VALID": "202605141200", "EXPIRE": "202605151200", "ISSUE": "202605141130" },
                "geometry": { "type": "Polygon", "coordinates": [ring] }
            }
        ]
    })
    .to_string();
    let trunc_layer =
        parse_outlook(point_trunc_payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
    assert_eq!(trunc_layer.areas.len(), 5);
    assert!(trunc_layer.areas.iter().all(|a| a.label == "MRGL"));
    assert_eq!(
        trunc_layer.valid_from.as_deref(),
        Some("2026-05-14T12:00:00Z")
    );
    assert_eq!(
        trunc_layer.valid_to.as_deref(),
        Some("2026-05-15T12:00:00Z")
    );
    assert_eq!(trunc_layer.issued.as_deref(), Some("2026-05-14T11:30:00Z"));
}

#[test]
fn json_errors_report_full_document_line_and_column_across_outlook_parsers() {
    let cases = [
        r#"{"features":[1e400]}"#.to_owned(),
        "{\n  \"type\": \"FeatureCollection\",\n  \"features\": [\n    {\"properties\": {\"DN\": 1e400}}\n  ]\n}".to_owned(),
        "{\n  \"features\": [\n    {\n      \"properties\": {\"DN\": 3, \"LABEL\": \"MRGL\", \"dn\": 1, \"impact\": \"MINOR\"},\n      \"geometry\": {\"type\": \"Polygon\", \"coordinates\": [[[1e400, 35.0]]]}\n    }\n  ]\n}".to_owned(),
        r#"{"features":["\uD800"],"features":[]}"#.to_owned(),
        r#"{"features":[{"properties":{"DN":3,"LABEL":"MRGL","dn":1,"impact":"MINOR"},"geometry":{"type":"Point","coordinates":["\uD800"]}}]}"#.to_owned(),
        format!(
            r#"{{"features":[{{"properties":{{"DN":3,"LABEL":"MRGL","dn":1,"impact":"MINOR"}},"geometry":{{"type":"Point","coordinates":{}}}}}]}}"#,
            nested_arrays(124)
        ),
    ];

    for (idx, payload) in cases.iter().enumerate() {
        let expected = serde_json::from_str::<serde_json::Value>(payload)
            .expect_err("payload must be invalid JSON");
        assert_eq!(
            parse_outlook(payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap_err(),
            format!("outlook payload is not valid JSON: {expected}"),
            "SPC line/column mismatch on case {idx}"
        );
        assert_eq!(
            parse_wpc_geojson(payload.as_bytes(), 1, "u").unwrap_err(),
            format!("WPC outlook payload is not valid JSON: {expected}"),
            "WPC ERO line/column mismatch on case {idx}"
        );
        assert_eq!(
            parse_wssi_geojson(payload.as_bytes(), 1, "Overall impact").unwrap_err(),
            format!("WPC WSSI payload is not valid JSON: {expected}"),
            "WPC WSSI line/column mismatch on case {idx}"
        );
    }
}
