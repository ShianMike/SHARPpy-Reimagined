use super::*;

fn ref_chars_within(value: &str, low: usize, high: usize) -> bool {
    let n = value.chars().count();
    (low..=high).contains(&n)
}

fn ref_check_record(
    id: &str,
    name: &str,
    lat: f64,
    lon: f64,
    src: &str,
) -> Result<(), &'static str> {
    if id.trim() != id || !ref_chars_within(id, 1, MAX_ID_CHARS) {
        return Err("id must be 1 to 16 characters");
    }
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err("latitude must be finite and within [-90, 90]");
    }
    if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
        return Err("longitude must be finite and within [-180, 180]");
    }
    if !ref_chars_within(name, 0, MAX_NAME_CHARS) {
        return Err("name must be at most 200 characters");
    }
    if !ref_chars_within(src, 1, MAX_SOURCE_CHARS) {
        return Err("source must be 1 to 16 characters");
    }
    Ok(())
}

fn ref_catalog_validate(catalog: &StationCatalog) -> Result<(), String> {
    let mut seen = HashSet::with_capacity(catalog.stations.len());
    for (index, s) in catalog.stations.iter().enumerate() {
        ref_check_record(&s.id, &s.name, s.latitude, s.longitude, &s.source)
            .map_err(|reason| format!("stations[{index}] ({:?}): {reason}", s.id))?;
        if !seen.insert(s.id.as_str()) {
            return Err(format!("stations[{index}]: duplicate id {:?}", s.id));
        }
    }
    Ok(())
}

#[test]
fn parity_chars_within_and_record_validation_across_utf8_and_boundaries() {
    let cases = [
        ("", 0, 10),
        ("", 1, 10),
        ("a", 1, 16),
        ("0123456789abcdef", 1, 16),
        ("0123456789abcdefg", 1, 16),
        ("Δθe", 1, 16),
        ("🌪️", 1, 2),
        ("ééééé", 10, 40),
        ("éééééééééé", 10, 40),
        ("2026-12-17T12:00:00Z", 20, 40),
        ("日本語テスト駅前観測所", 1, 16),
        ("abc", usize::MAX - 1, usize::MAX),
        ("abc", 1, usize::MAX),
    ];
    for &(s, low, high) in &cases {
        assert_eq!(
            chars_within_fast(s, low, high),
            ref_chars_within(s, low, high),
            "{s:?}"
        );
    }
    assert!(!chars_within_fast("abc", 5, 3));

    for id in [
        "",
        " KOUN",
        "KOUN ",
        "\x0bKOUN",
        "\u{00A0}KOUN",
        "\u{2003}X",
        "\x00A",
        "\x7fA",
        "A\x7f",
        "KOUN\u{00A0}",
        "KOUN",
        "Δθ16",
        "0123456789abcdef",
        "0123456789abcdefg",
    ] {
        for &(lat, lon) in &[
            (35.2, -97.4),
            (-0.0, 180.0),
            (f64::NAN, 0.0),
            (91.0, 0.0),
            (0.0, f64::NEG_INFINITY),
        ] {
            for name in ["", "Norman / Δθe", &"気象".repeat(100), &"x".repeat(201)] {
                for src in ["", "UWYO", "IGRA2-Δθ", &"s".repeat(17)] {
                    assert_eq!(
                        check_record(id, name, lat, lon, src),
                        ref_check_record(id, name, lat, lon, src)
                    );
                }
            }
        }
    }

    let dup = StationCatalog {
        stations: vec![
            Station {
                id: "KOUN".into(),
                name: "Norman".into(),
                latitude: 35.2,
                longitude: -97.4,
                source: "UWYO".into(),
                availability: StationAvailability::Listed,
            },
            Station {
                id: "KOUN".into(),
                name: "Dup".into(),
                latitude: 35.2,
                longitude: -97.4,
                source: "UWYO".into(),
                availability: StationAvailability::Listed,
            },
        ],
        origin: CatalogOrigin::Bundled,
        availability_basis: AvailabilityBasis::CatalogOnly,
        dropped_count: 0,
    };
    assert_eq!(dup.validate(), ref_catalog_validate(&dup));
}
