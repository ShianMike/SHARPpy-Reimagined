use super::*;

#[test]
fn optional_labels_preserve_legacy_frames_and_validate_pressure_levels() {
    let legacy = serde_json::json!({"product":"mslp","run_time":"2026-11-06T00:00:00Z","forecast_hour":0,"unit":"hPa","interval":4.0,"segments":[[[-100.0,35.0],[-99.0,36.0]]],"wind":null});
    let frame: ContourLines = serde_json::from_value(legacy.clone()).unwrap();
    frame.validate().unwrap();
    assert!(serde_json::to_value(frame).unwrap().get("labels").is_none());
    let mut labelled = legacy;
    labelled["labels"] = serde_json::json!([{"position":[-99.5,35.5],"value":1012.0}]);
    let mut frame: ContourLines = serde_json::from_value(labelled).unwrap();
    frame.validate().unwrap();
    frame.labels[0].value = 1013.0;
    assert!(frame.validate().is_err());
    frame.labels[0].value = 1012.0;
    frame.labels[0].position[1] = 91.0;
    assert!(frame.validate().is_err());
    frame.labels[0].position[1] = 35.5;
    frame.labels = vec![frame.labels[0].clone(); MAX_PRESSURE_LABELS];
    frame.validate().unwrap();
    frame.labels.push(frame.labels[0].clone());
    assert!(frame.validate().is_err());
}

#[test]
fn joined_pressure_paths_round_trip_and_enforce_the_geometry_budget() {
    let raw = serde_json::json!({"product":"mslp","run_time":"2026-11-06T00:00:00Z","forecast_hour":0,"unit":"hPa","interval":4.0,"segments":[],"paths":[[[-100.0,35.0],[-99.5,35.25],[-99.0,36.0]]],"wind":null});
    let mut frame: ContourLines = serde_json::from_value(raw.clone()).unwrap();
    frame.validate().unwrap();
    assert_eq!(serde_json::to_value(&frame).unwrap()["paths"], raw["paths"]);
    frame.paths[0][1][1] = 91.0;
    assert!(frame.validate().is_err());
    frame.paths[0].truncate(1);
    assert!(frame.validate().is_err());
    frame.paths[0] = vec![[-100.0, 35.0]; MAX_PATH_POINTS + 1];
    assert!(frame.validate().is_err());
}

#[test]
fn legacy_contract_frames_parse_and_keep_the_public_shape() {
    // The bridge fixture predates centers and thickness; both must default
    // to nothing without breaking the stored public contract.
    let frame: ContourLines = serde_json::from_str(include_str!(
        "../../contracts/bridge/map/contours.result.json"
    ))
    .unwrap();
    assert!(frame.centers.is_empty());
    assert!(frame.thickness.is_none());
    frame.validate().unwrap();
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../contracts/public/map/contours.json")).unwrap();
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    let keys = expected.as_object().unwrap();
    assert!(!keys.contains_key("centers"));
    assert!(!keys.contains_key("thickness"));
}

#[test]
fn centers_and_thickness_round_trip_and_validate_as_one_frame() {
    let raw = serde_json::json!({
        "product": "mslp", "run_time": "2026-11-06T00:00:00Z", "forecast_hour": 12,
        "unit": "hPa", "interval": 4.0, "segments": [], "wind": null,
        "centers": [
            {"lon": -93.625, "lat": 34.875, "kind": "H", "value": 1035},
            {"lon": -86.125, "lat": 39.875, "kind": "L", "value": 999}
        ],
        "thickness": {
            "unit": "dam", "interval": 6.0,
            "paths": [{"value": 546.0, "points": [[-100.0, 35.0], [-99.5, 35.25], [-99.0, 36.0]]}],
            "labels": [{"position": [-99.5, 35.25], "value": 546.0}]
        }
    });
    let mut frame: ContourLines = serde_json::from_value(raw).unwrap();
    frame.validate().unwrap();
    assert_eq!(frame.centers[0].kind, "H");
    assert_eq!(frame.centers[1].kind, "L");
    assert_eq!(frame.centers[1].value, 999);
    let thickness = frame.thickness.as_ref().unwrap();
    assert_eq!(thickness.unit, "dam");
    assert_eq!(thickness.interval, 6.0);
    assert_eq!(thickness.paths.len(), 1);
    assert_eq!(thickness.paths[0].value, 546.0);
    let serialized = serde_json::to_value(&frame).unwrap();
    assert_eq!(serialized["centers"][0]["kind"], "H");
    assert_eq!(serialized["centers"][1]["value"], 999);
    assert_eq!(serialized["thickness"]["unit"], "dam");
    assert_eq!(serialized["thickness"]["paths"][0]["value"], 546.0);

    frame.centers[0].kind = "X".to_string();
    assert!(frame.validate().is_err());
    frame.centers[0].kind = "H".to_string();
    frame.centers[0].value = 1201;
    assert!(frame.validate().is_err());
    frame.centers[0].value = 1035;
    frame.centers[0].lat = 90.5;
    assert!(frame.validate().is_err());
    frame.centers[0].lat = f64::NAN;
    assert!(frame.validate().is_err());
    frame.centers[0].lat = 34.875;
    frame.centers = vec![
        PressureCenter {
            lon: 0.0,
            lat: 0.0,
            kind: "H".to_string(),
            value: 1013
        };
        MAX_CENTERS + 1
    ];
    assert!(frame.validate().is_err());
    let intact = frame.centers[..2].to_vec();
    frame.centers = intact;

    frame.thickness.as_mut().unwrap().interval = 0.0;
    assert!(frame.validate().is_err());
    frame.thickness.as_mut().unwrap().interval = 6.0;
    frame.thickness.as_mut().unwrap().paths[0].value = 543.5;
    assert!(frame.validate().is_err());
    frame.thickness.as_mut().unwrap().paths[0].value = 546.0;
    frame.thickness.as_mut().unwrap().paths[0].points[0][0] = -181.0;
    assert!(frame.validate().is_err());
    frame.thickness.as_mut().unwrap().paths[0].points[0][0] = -100.0;
    frame.thickness.as_mut().unwrap().labels[0].value = 543.5;
    assert!(frame.validate().is_err());
    frame.thickness.as_mut().unwrap().labels[0].value = 546.0;
    frame.thickness.as_mut().unwrap().paths[0].points = vec![[-100.0, 35.0]; MAX_PATH_POINTS + 1];
    assert!(frame.validate().is_err());
    frame.thickness.as_mut().unwrap().paths = Vec::new();
    frame.thickness.as_mut().unwrap().labels = Vec::new();
    frame.validate().unwrap();

    // A thickness overlay may arrive without paths or labels at all.
    let minimal = serde_json::json!({
        "product": "mslp", "run_time": "2026-11-06T00:00:00Z", "forecast_hour": 0,
        "unit": "hPa", "interval": 4.0, "segments": [], "wind": null,
        "thickness": {"unit": "dam", "interval": 6.0}
    });
    let frame: ContourLines = serde_json::from_value(minimal).unwrap();
    let thickness = frame.thickness.as_ref().unwrap();
    assert!(thickness.paths.is_empty() && thickness.labels.is_empty());
    frame.validate().unwrap();
}

#[test]
fn wind_barb_grid_validates_cells_and_rejects_noncanonical_base64() {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let bounds = Bounds {
        west: -105.0,
        south: 30.0,
        east: -90.0,
        north: 42.0,
    };
    let mut raw = Vec::with_capacity(6);
    raw.extend_from_slice(&0u16.to_le_bytes());
    raw.extend_from_slice(&((12u16 << 9) | 359u16).to_le_bytes());
    raw.extend_from_slice(&u16::MAX.to_le_bytes());
    let valid = WindBarbGrid {
        width: 3,
        height: 1,
        bounds,
        data_base64: STANDARD.encode(&raw),
    };
    valid.validate().unwrap();

    let noncanonical = WindBarbGrid {
        width: 1,
        height: 1,
        bounds,
        data_base64: "AAB=".to_owned(),
    };
    assert_eq!(
        noncanonical.validate().unwrap_err(),
        "wind grid is not base64"
    );

    let mut bad_dir = Vec::new();
    bad_dir.extend_from_slice(&360u16.to_le_bytes());
    let bad_cell = WindBarbGrid {
        width: 1,
        height: 1,
        bounds,
        data_base64: STANDARD.encode(&bad_dir),
    };
    assert_eq!(
        bad_cell.validate().unwrap_err(),
        "wind grid contains invalid cells"
    );
}
