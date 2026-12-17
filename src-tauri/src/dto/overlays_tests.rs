use super::*;
use crate::dto::checks::{check_lat_lon, check_text};

fn ref_validate_outlook(s: &SpcOutlook) -> Result<(), String> {
    let Some(o) = &s.outlook else {
        return Ok(());
    };
    check_text("title", &o.title, 0, 300)?;
    if let Some(st) = &o.affected_states {
        if st.len() > 49 {
            return Err("too many affected states".into());
        }
        for x in st {
            check_text("affected state", x, 1, 32)?;
        }
    }
    if let Some(d) = &o.discussion {
        check_text("discussion headline", &d.headline, 0, 600)?;
        check_text("discussion summary", &d.summary, 0, 1_500)?;
        check_text("discussion source url", &d.source_url, 1, 500)?;
        if d.sections.len() > 24 {
            return Err("too many discussion sections".into());
        }
        for sec in &d.sections {
            check_text("section heading", &sec.heading, 1, 200)?;
            check_text("section body", &sec.body, 1, 12_000)?;
        }
    }
    if o.areas.len() > MAX_AREAS {
        return Err("too many outlook areas".into());
    }
    for a in &o.areas {
        check_text("label", &a.label, 0, 120)?;
        let fill_ok = a.fill.as_deref().is_none_or(colour_ok);
        let pts: usize = a.rings.iter().map(Vec::len).sum();
        let coords_ok = a
            .rings
            .iter()
            .flatten()
            .all(|[lon, lat]| check_lat_lon(Some(*lat), Some(*lon)).is_ok());
        if !fill_ok || !colour_ok(&a.stroke) || pts > MAX_RING_POINTS || !coords_ok {
            return Err(format!("outlook area {:?} is malformed", a.label));
        }
    }
    Ok(())
}

fn ref_validate_places(p: &PlaceLabels) -> Result<(), String> {
    if p.places.len() > MAX_PLACES {
        return Err("too many places".into());
    }
    for x in &p.places {
        check_text("name", &x.name, 1, 200)?;
        check_lat_lon(Some(x.lat), Some(x.lon))?;
        if !(1..=2).contains(&x.tier) {
            return Err("tier must be 1 or 2".into());
        }
    }
    Ok(())
}

#[test]
fn outlook_places_and_availability_match_reference_across_edge_cases() {
    let mk_area = |rings: Vec<Vec<[f64; 2]>>, stroke: &str| SpcOutlook {
        product: "cat".into(),
        valid_time: None,
        outlook: Some(Outlook {
            title: "é".repeat(300),
            subtitle: String::new(),
            valid_from: None,
            valid_to: None,
            issued: None,
            covers: true,
            source_url: "https://spc".into(),
            attribution: "SPC".into(),
            affected_states: Some(vec!["OK".into()]),
            discussion: None,
            areas: vec![OutlookArea {
                label: "ENH 雷".into(),
                description: String::new(),
                fill: Some("#ff8000".into()),
                stroke: stroke.into(),
                rank: 3,
                hatch: false,
                hatch_level: 0,
                rings,
            }],
        }),
    };
    for case in [
        mk_area(
            vec![vec![[-0.0, 0.0], [-180.0, -90.0], [180.0, 90.0]]],
            "#aa00ff",
        ),
        mk_area(vec![vec![[f64::NAN, 35.0]]], "#aa00ff"),
        mk_area(vec![vec![[-97.0, f64::INFINITY]]], "#aa00ff"),
        mk_area(vec![vec![[0.0, 0.0]]; MAX_RING_POINTS + 1], "bad"),
    ] {
        assert_eq!(case.validate(), ref_validate_outlook(&case));
    }
    for pl in [
        PlaceLabels {
            places: vec![Place {
                name: "é".repeat(200),
                lat: -0.0,
                lon: 0.0,
                tier: 1,
            }],
        },
        PlaceLabels {
            places: vec![Place {
                name: "X".into(),
                lat: 95.0,
                lon: 195.0,
                tier: 9,
            }],
        },
    ] {
        assert_eq!(pl.validate(), ref_validate_places(&pl));
    }
    let ids: Vec<String> = vec![
        "".into(),
        "72357".into(),
        "\x0b72357".into(),
        "72357\x0b".into(),
        "\u{00a0}72357".into(),
        "72 357".into(),
        "ß".repeat(16),
        "ß".repeat(17),
        "A".repeat(16),
        "A".repeat(17),
    ];
    let expected: Vec<String> = ids
        .iter()
        .filter(|id| id.trim() == id.as_str() && (1..=MAX_ID_CHARS).contains(&id.chars().count()))
        .cloned()
        .collect();
    let report = AvailabilityResult {
        observation_time: "2026-05-01T12:00:00Z".into(),
        listed_ids: ids,
        extra_stations: vec![BridgeStation {
            id: "".into(),
            name: "Bad".into(),
            lat: 999.0,
            lon: 0.0,
            src: "raob".into(),
        }],
        dropped_count: u32::MAX,
    }
    .into_report();
    assert_eq!(report.listed_ids, expected);
    assert_eq!(report.dropped_count, u32::MAX);
}
