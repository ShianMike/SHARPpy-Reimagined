use super::*;
use crate::dto::checks::{check_lat_lon, check_text};

fn ref_alert_time(value: &str) -> Result<OffsetDateTime, String> {
    check_text("alert time", value, 20, 40)?;
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| "invalid RFC 3339 alert time".into())
}

fn ref_validate(a: &WeatherAlerts) -> Result<(), String> {
    ref_alert_time(&a.valid_time)?;
    let fetched = ref_alert_time(&a.fetched_at)?;
    if a.alerts.len() > 4000 {
        return Err("too many weather alerts".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut points = 0;
    for alert in &a.alerts {
        for (label, value, limit) in [
            ("id", &alert.id, 500),
            ("event", &alert.event, 120),
            ("office", &alert.office, 20),
            ("sourceUrl", &alert.source_url, 1000),
        ] {
            check_text(label, value, 1, limit)?;
        }
        if !seen.insert(&alert.id)
            || !matches!(alert.kind.as_str(), "warning" | "watch")
            || !colour_ok(&alert.colour)
        {
            return Err("invalid weather alert identity, kind or colour".into());
        }
        let url = tauri::Url::parse(&alert.source_url).map_err(|_| "invalid alert URL")?;
        if url.scheme() != "https"
            || url.host_str() != Some("api.weather.gov")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err("unsupported alert URL".into());
        }
        if !(ref_alert_time(&alert.issued)? <= fetched && fetched < ref_alert_time(&alert.expires)?)
        {
            return Err("alert must be active when fetched".into());
        }
        if alert.polygons.is_empty() {
            return Err("an alert needs polygons".into());
        }
        for polygon in &alert.polygons {
            if polygon.is_empty() {
                return Err("empty alert polygon".into());
            }
            for ring in polygon {
                points += ring.len();
                if ring.len() < 4
                    || ring.first() != ring.last()
                    || points > sharpmod_weather::alerts::MAX_ALERT_POINTS
                {
                    return Err("invalid or excessive alert boundary".into());
                }
                for [lon, lat] in ring {
                    check_lat_lon(Some(*lat), Some(*lon))?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn parity_alert_time_urls_and_polygons() {
    let time_cases = [
        "2026-12-17T18:00:00Z",
        "2026-12-17T18:00:00+00:00",
        "2026-12-17T18:00:00-00:00",
        "2026-12-17T12:00:00-06:00",
        "2026-12-17T18:00:00.123Z",
        "2026-12-17T18:00:00.123456789+05:30",
        "2026-12-17T18:00:00.1234567899Z",
        "2024-02-29T23:59:59Z",
        "0000-01-01T00:00:00Z",
        "2026-12-17T18:00:00-00:30",
        "2026-12-31T23:59:60Z",
        "2026-12-17t18:00:00z",
        "2026-02-29T00:00:00Z",
        "2026-12-17T18:00:60Z",
        "2026-12-17T18:00:00+24:00",
        "2026-12-17T18:00:00.",
        "short",
        "2026-12-17T18:00:00+00:00ééééé",
    ];
    for t in time_cases {
        let got = alert_time(t);
        let exp = ref_alert_time(t);
        match (got, exp) {
            (Ok(g), Ok(e)) => {
                assert_eq!(g, e, "{t}");
                assert_eq!(g.offset(), e.offset(), "{t}");
            }
            (Err(g), Err(e)) => assert_eq!(g, e, "{t}"),
            (g, e) => panic!("mismatch for {t}: {g:?} vs {e:?}"),
        }
    }

    let make_alert =
        |id: &str, url: &str, issued: &str, expires: &str, coords: [f64; 2]| WeatherAlert {
            id: id.into(),
            event: "Tornado Warning".into(),
            kind: "warning".into(),
            office: "KOUN".into(),
            issued: issued.into(),
            expires: expires.into(),
            colour: "#ff0000".into(),
            source_url: url.into(),
            polygons: vec![vec![vec![coords, [-97.4, 35.2], [-97.5, 35.3], coords]]],
        };

    for url in [
        "https://api.weather.gov/alerts/urn:oid:2.49.0.1.840.0.1",
        "https://api.weather.gov/alerts/active?area=OK",
        "https://api.weather.gov:443/alerts/1",
        "https://user@api.weather.gov/alerts/1",
        "http://api.weather.gov/alerts/1",
        "not a url",
    ] {
        let batch = WeatherAlerts {
            valid_time: "2026-12-17T18:00:00Z".into(),
            fetched_at: "2026-12-17T18:05:00Z".into(),
            alerts: vec![make_alert(
                "a1",
                url,
                "2026-12-17T17:50:00Z",
                "2026-12-17T18:45:00Z",
                [-97.6, 35.2],
            )],
        };
        assert_eq!(batch.validate(), ref_validate(&batch), "{url}");
    }

    // Short-circuit: issued > fetched does not inspect bad expires!
    let sc = WeatherAlerts {
        valid_time: "2026-12-17T18:00:00Z".into(),
        fetched_at: "2026-12-17T18:05:00Z".into(),
        alerts: vec![make_alert(
            "a1",
            "https://api.weather.gov/alerts/1",
            "2026-12-17T19:00:00Z",
            "bad-expires",
            [-97.6, 35.2],
        )],
    };
    assert_eq!(sc.validate(), ref_validate(&sc));

    for &(interior, expected_err) in &[
        ([-97.4, f64::NAN], "latitude must be within [-90, 90]"),
        ([-97.4, f64::INFINITY], "latitude must be within [-90, 90]"),
        ([-97.4, 91.0], "latitude must be within [-90, 90]"),
        ([-181.0, 35.2], "longitude must be within [-180, 180]"),
        (
            [f64::NEG_INFINITY, 35.2],
            "longitude must be within [-180, 180]",
        ),
    ] {
        let mut alert = make_alert(
            "a1",
            "https://api.weather.gov/alerts/1",
            "2026-12-17T17:50:00Z",
            "2026-12-17T18:45:00Z",
            [-97.6, 35.2],
        );
        alert.polygons[0][0][1] = interior;
        let bad_coord = WeatherAlerts {
            valid_time: "2026-12-17T18:00:00Z".into(),
            fetched_at: "2026-12-17T18:05:00Z".into(),
            alerts: vec![alert],
        };
        assert_eq!(
            bad_coord.validate(),
            Err(expected_err.into()),
            "{interior:?}"
        );
        assert_eq!(
            bad_coord.validate(),
            ref_validate(&bad_coord),
            "{interior:?}"
        );
    }

    let dup_ids = WeatherAlerts {
        valid_time: "2026-12-17T18:00:00Z".into(),
        fetched_at: "2026-12-17T18:05:00Z".into(),
        alerts: vec![
            make_alert(
                "dup",
                "https://api.weather.gov/alerts/1",
                "2026-12-17T17:50:00Z",
                "2026-12-17T18:45:00Z",
                [-97.6, 35.2],
            ),
            make_alert(
                "dup",
                "https://api.weather.gov/alerts/2",
                "2026-12-17T17:50:00Z",
                "2026-12-17T18:45:00Z",
                [-97.6, 35.2],
            ),
        ],
    };
    assert_eq!(
        dup_ids.validate(),
        Err("invalid weather alert identity, kind or colour".into())
    );
    assert_eq!(dup_ids.validate(), ref_validate(&dup_ids));
}
