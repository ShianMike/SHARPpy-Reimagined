use super::*;
use crate::dto::checks::check_text;

fn ref_colour_ok(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn ref_time_ok(value: &Option<String>) -> Result<(), String> {
    match value {
        None => Ok(()),
        Some(text) if (10..=40).contains(&text.chars().count()) && text.is_ascii() => Ok(()),
        Some(_) => Err("a report time must be an RFC 3339 time".into()),
    }
}

fn ref_reports(r: &StormReports) -> Result<(), String> {
    check_text("validTime", &r.valid_time, 10, 40)?;
    check_text("hazardFilter", &r.hazard_filter, 1, 24)?;
    ref_time_ok(&r.valid_from)?;
    ref_time_ok(&r.valid_to)?;
    if r.reports.len() > MAX_REPORTS {
        return Err("too many storm reports".into());
    }
    if r.shown_count as usize != r.reports.len() || r.total_count < r.shown_count {
        return Err("report counts disagree with the records".into());
    }
    for p in &r.reports {
        check_text("label", &p.label, 1, 120)?;
        check_text("symbol", &p.symbol, 1, 16)?;
        check_lat_lon(Some(p.lat), Some(p.lon))?;
        ref_time_ok(&p.valid)?;
        if !ref_colour_ok(&p.stroke) || p.fill.as_deref().is_some_and(|c| !ref_colour_ok(c)) {
            return Err("report colours must be #rrggbb".into());
        }
        if !(0.0..=20.0).contains(&p.radius_px) {
            return Err("report radius is out of range".into());
        }
    }
    Ok(())
}

fn sample_reports() -> StormReports {
    let reports = (0..500_usize)
        .map(|i| ReportPoint {
            label: format!("Hail Report #{i} — Δθe Core"),
            description: "1.75 in hail reported".into(),
            fill: Some("#22c55e".into()),
            stroke: "#ffffff".into(),
            radius_px: 6.5,
            symbol: "hail".into(),
            caption: "1.75\"".into(),
            significant: i % 5 == 0,
            category: "hail".into(),
            valid: Some("2026-12-17T18:10:00Z".into()),
            lon: -97.5 + (i % 40) as f64 * 0.05,
            lat: 35.0 + (i % 25) as f64 * 0.05,
        })
        .collect();
    StormReports {
        valid_time: "2026-12-17T18:15:00Z".into(),
        window_s: 3600,
        window_label: "1 hr".into(),
        hazard_filter: "all".into(),
        total_count: 500,
        shown_count: 500,
        subtitle: "SPC Local Storm Reports".into(),
        valid_from: Some("2026-12-17T17:15:00Z".into()),
        valid_to: Some("2026-12-17T18:15:00Z".into()),
        source_url: "https://www.spc.noaa.gov/climo/reports/".into(),
        attribution: "NOAA SPC".into(),
        reports,
    }
}

#[test]
fn parity_reports_colors_times_and_options() {
    let mut r = sample_reports();
    assert_eq!(r.validate(), ref_reports(&r));

    for bad_col in ["#12345", "#12345G", "#1234µ", "1234567"] {
        assert_eq!(colour_ok(bad_col), ref_colour_ok(bad_col));
    }
    r.reports[10].fill = Some("#1234µ".into());
    assert_eq!(r.validate(), ref_reports(&r));

    r.reports[10].fill = Some("#ff0000".into());
    r.reports[10].radius_px = f64::NAN;
    assert_eq!(r.validate(), ref_reports(&r));

    r.reports[10].radius_px = 5.0;
    r.valid_from = Some("2026-12-17T18:00:00é".into());
    assert_eq!(r.validate(), ref_reports(&r));

    let opts = ReportOptions {
        windows: vec![ReportWindow {
            label: "1h".into(),
            seconds: 3600,
        }],
        filters: vec![ReportFilter {
            key: "torn".into(),
            label: "Tornadoes".into(),
        }],
    };
    opts.validate().unwrap();
}
