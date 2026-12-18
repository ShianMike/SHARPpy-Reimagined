use super::*;

const ESSEN: &[u8] = include_bytes!("../../resources/dwd_ess_20261109_0255.bin");

fn site() -> &'static RadarSite {
    crate::radar_sites::sites()
        .iter()
        .find(|site| site.id == "DESS")
        .unwrap()
}

fn instant(value: &str) -> OffsetDateTime {
    OffsetDateTime::parse(value, &Rfc3339).unwrap()
}

#[test]
fn official_dx_scan_preserves_angles_calibration_and_masks() {
    let sweep = decode::decode(ESSEN, site()).unwrap();
    assert_eq!(sweep.site_id, "DESS");
    assert_eq!(sweep.valid_time, "2026-11-09T02:55:00Z");
    assert_eq!(sweep.radials.len(), 360);
    let ray = &sweep.radials[0];
    assert_eq!(
        (
            ray.azimuth,
            ray.elevation_angle,
            ray.first_gate_m,
            ray.gate_spacing_m
        ),
        (0.0, Some(0.7), 500.0, 1000.0)
    );
    // The source's first seven encoded words are 0043, 1002, 000f,
    // 1002, 0036, 1007, 0025 (little-endian). The compression flag is 1000.
    assert_eq!(
        &ray.values[..7],
        &[1.0, -32.5, -32.5, -25.0, -32.5, -32.5, -5.5]
    );
    assert_eq!(ray.values[14], -14.0);
    assert!(sweep
        .radials
        .iter()
        .any(|ray| ray.elevation_angle != Some(0.7)));
    assert!(sweep.radials.iter().all(|ray| ray.values.len() == 128));
}

fn build_dx_with_body(body: &[u8]) -> Vec<u8> {
    let header_end = ESSEN.iter().position(|byte| *byte == 3).unwrap();
    let mut start = header_end + 1;
    while ESSEN[start] == 3 {
        start += 1;
    }
    let prefix_str = std::str::from_utf8(&ESSEN[..header_end]).unwrap();
    let (before_by, rest_after_by) = prefix_str.split_once("BY").unwrap();
    let (_, after_vs) = rest_after_by.split_once("VS").unwrap();
    let etx_len = start - header_end;
    let base_len = before_by.len() + 2 + after_vs.len() + 2 + etx_len + body.len();
    let mut digits = base_len.to_string().len();
    let total_len = loop {
        let candidate = base_len + digits;
        let new_digits = candidate.to_string().len();
        if new_digits == digits {
            break candidate;
        }
        digits = new_digits;
    };
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(before_by.as_bytes());
    out.extend_from_slice(format!("BY{total_len}VS").as_bytes());
    out.extend_from_slice(after_vs.as_bytes());
    out.extend_from_slice(&ESSEN[header_end..start]);
    out.extend_from_slice(body);
    assert_eq!(out.len(), total_len);
    out
}

#[test]
fn rejects_wrong_station_truncated_files_and_oversized_runs() {
    let other = crate::radar_sites::sites()
        .iter()
        .find(|site| site.id == "DBOO")
        .unwrap();
    assert!(decode::decode(ESSEN, other).is_err());
    assert!(decode::decode(&ESSEN[..ESSEN.len() / 2], site()).is_err());
    let mut bad = ESSEN.to_vec();
    let header = bad.iter().position(|byte| *byte == 3).unwrap();
    let mut start = header + 1;
    while bad[start] == 3 {
        start += 1;
    }
    // First ray, after marker, azimuth, elevation and its first gate.
    bad[start + 8..start + 10].copy_from_slice(&0x1081_u16.to_le_bytes());
    assert!(decode::decode(&bad, site()).is_err());

    // Invalid calendar date in DX header must preserve exact error message.
    let mut bad_date = ESSEN.to_vec();
    bad_date[13..15].copy_from_slice(b"02");
    bad_date[2..4].copy_from_slice(b"30");
    assert_eq!(
        decode::decode(&bad_date, site()).unwrap_err(),
        "Invalid DWD scan time"
    );

    // Missing first ray marker.
    let no_first_ray = build_dx_with_body(&[0u8; 6]);
    assert_eq!(
        decode::decode(&no_first_ray, site()).unwrap_err(),
        "DWD scan has no first ray"
    );

    // Truncated 2-word ray header.
    let mut two_word_ray = Vec::with_capacity(4);
    two_word_ray.extend_from_slice(&0x2000_u16.to_le_bytes());
    two_word_ray.extend_from_slice(&0_u16.to_le_bytes());
    let trunc_ray = build_dx_with_body(&two_word_ray);
    assert_eq!(
        decode::decode(&trunc_ray, site()).unwrap_err(),
        "Truncated DWD ray header"
    );

    // 721 rays exceed the DWD stack buffer limit and fail with "Invalid DWD ray count".
    let mut body = Vec::with_capacity(721 * 6);
    for _ in 0..721 {
        body.extend_from_slice(&0x2000_u16.to_le_bytes());
        body.extend_from_slice(&0_u16.to_le_bytes());
        body.extend_from_slice(&7_u16.to_le_bytes());
    }
    let excess = build_dx_with_body(&body);
    assert_eq!(
        decode::decode(&excess, site()).unwrap_err(),
        "Invalid DWD ray count"
    );
}

#[test]
fn accepts_720_rays_and_sorts_dedups_wrapped_azimuths() {
    let mut max_body = Vec::with_capacity(720 * 8);
    for i in 0..720u16 {
        max_body.extend_from_slice(&0x2000_u16.to_le_bytes());
        max_body.extend_from_slice(&(i * 5).to_le_bytes());
        max_body.extend_from_slice(&7_u16.to_le_bytes());
        max_body.extend_from_slice(&0x1080_u16.to_le_bytes());
    }
    let exact_720 = build_dx_with_body(&max_body);
    assert_eq!(
        decode::decode(&exact_720, site()).unwrap().radials.len(),
        720
    );

    // Out-of-order azimuths with 360.0 -> 0.0 wrap and duplicate 0.0° ray.
    let mut sort_body = Vec::with_capacity(4 * 10);
    for (az, el, gate_word) in [
        (1800_u16, 7_u16, 0x1001_u16),
        (3600_u16, 8_u16, 0x0043_u16),
        (0_u16, 12_u16, 0x0055_u16),
        (900_u16, 5_u16, 0x002d_u16),
    ] {
        sort_body.extend_from_slice(&0x2000_u16.to_le_bytes());
        sort_body.extend_from_slice(&az.to_le_bytes());
        sort_body.extend_from_slice(&el.to_le_bytes());
        sort_body.extend_from_slice(&gate_word.to_le_bytes());
        sort_body.extend_from_slice(&(0x1000_u16 | 127).to_le_bytes());
    }
    let sweep = decode::decode(&build_dx_with_body(&sort_body), site()).unwrap();
    let azimuths: Vec<f64> = sweep.radials.iter().map(|r| r.azimuth).collect();
    assert_eq!(azimuths, vec![0.0, 90.0, 180.0]);
    assert_eq!(sweep.radials[0].elevation_angle, Some(0.8));
    assert_eq!(sweep.elevation_angle, 0.5);
}

#[test]
fn clutter_flag_is_not_presented_as_a_measurement() {
    let mut data = ESSEN.to_vec();
    let header = data.iter().position(|byte| *byte == 3).unwrap();
    let mut start = header + 1;
    while data[start] == 3 {
        start += 1;
    }
    data[start + 6..start + 8].copy_from_slice(&0x8043_u16.to_le_bytes());
    let sweep = decode::decode(&data, site()).unwrap();
    assert!(sweep.radials[0].values[0].is_nan());
    assert_eq!(sweep.radials[0].values[3], -25.0);
}

#[test]
fn listing_uses_exact_station_filenames_and_utc_times() {
    let html = br#"<a href="raa00-dx_10410-2611090255-ess---bin">x</a>
        <a href="raa00-dx_10410-latest-ess---bin">latest</a>
        <a href="raa00-dx_10410-261-ess---bin">short stamp</a>
        <a href="raa00-dx_10410-261109025512-ess---bin">long stamp</a>
        <a href="raa00-dx_10410-2602300300-ess---bin">impossible calendar date</a>
        <a href="../raa00-dx_10410-2611090300-ess---bin">unsafe</a>
        <a href="raa00-dx_10132-2611090300-boo---bin">other station</a>
        <!-- note href=" --><a href="raa00-dx_10410-2611090300-ess---bin">x</a>
        <a href="raa00-dx_10410-2611090255-ess---bin">duplicate</a>"#;
    let scans = parse_listing(html, "10410", "ess");
    assert_eq!(scans.len(), 2);
    assert_eq!(scans[0].0, instant("2026-11-09T02:55:00Z"));
    assert_eq!(scans[1].0, instant("2026-11-09T03:00:00Z"));
}

#[test]
fn frame_rejects_wrong_time_and_keeps_numeric_lookup() {
    let valid = instant("2026-11-09T02:55:00Z");
    let now = instant("2026-11-09T03:00:00Z");
    assert!(make_frame(
        site(),
        ESSEN,
        now,
        now,
        now,
        "https://example.test".into(),
        time::Duration::minutes(10)
    )
    .is_err());
    let frame = make_frame(
        site(),
        ESSEN,
        valid,
        now,
        now,
        "https://example.test".into(),
        time::Duration::minutes(10),
    )
    .unwrap();
    let delayed = valid + time::Duration::minutes(15);
    assert!(make_frame(
        site(),
        ESSEN,
        valid,
        delayed,
        delayed,
        "https://example.test".into(),
        time::Duration::minutes(20)
    )
    .is_ok());
    assert!(matches!(
        make_frame(
            site(),
            ESSEN,
            valid,
            delayed,
            delayed,
            "https://example.test".into(),
            time::Duration::minutes(10)
        ),
        Err(Error::ScanMissing)
    ));
    assert_eq!(frame.elevation_angle, None);
    assert_eq!(frame.valid_time.as_deref(), Some("2026-11-09T02:55:00Z"));
    let png = STANDARD.decode(frame.png_base64).unwrap();
    let reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let info = reader.info();
    let metadata: serde_json::Value = serde_json::from_str(
        &info
            .uncompressed_latin1_text
            .iter()
            .find(|chunk| chunk.keyword == "sharppy-radar")
            .unwrap()
            .text,
    )
    .unwrap();
    assert!(metadata["values"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!(1.0)));
    assert!(metadata["values"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!(-32.5)));
}

#[tokio::test]
async fn rejects_unsupported_products_and_elevations_without_network() {
    for request in [
        Request {
            site_id: Some("DESS".into()),
            product: Some("velocity".into()),
            ..Default::default()
        },
        Request {
            site_id: Some("DESS".into()),
            tilt: Some("1".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            RadarClient::default()
                .fetch(request, instant("2026-11-09T03:00:00Z"))
                .await,
            Err(Error::Invalid(_))
        ));
    }
}

#[tokio::test]
#[ignore = "manual live-provider validation"]
async fn live_dwd_reflectivity() {
    let now = OffsetDateTime::now_utc();
    let frame = client()
        .fetch(
            Request {
                site_id: Some("DESS".into()),
                ..Default::default()
            },
            now,
        )
        .await
        .unwrap()
        .unwrap();
    assert!(frame.byte_length > 1000);
    let valid_time = frame.valid_time.as_deref().unwrap();
    assert!(instant(valid_time) <= now);
    eprintln!(
        "{} {} {} {}bytes",
        frame.site_id, frame.product, valid_time, frame.byte_length
    );
}
