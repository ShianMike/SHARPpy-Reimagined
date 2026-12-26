use super::*;
use crate::dto::checks::{check_lat_lon, check_text};
use std::collections::BTreeSet;

fn ref_validate_plot(p: &SurfacePlot, offset_ok: fn(f64) -> bool) -> Result<(), String> {
    if !p.temperature_c.is_none_or(f64::is_finite) || !p.dewpoint_c.is_none_or(f64::is_finite) {
        return Err("surface temperatures must be finite or null".into());
    }
    check_text("id", &p.id, 1, 16)?;
    check_lat_lon(Some(p.latitude), Some(p.longitude))?;
    match &p.valid {
        None => {}
        Some(t) if (10..=40).contains(&t.chars().count()) && t.is_ascii() => {}
        Some(_) => return Err("a plot time must be an RFC 3339 time".into()),
    }
    check_text("label", &p.label, 1, 120)?;
    check_text("description", &p.description, 1, 600)?;
    if let Some(raw) = &p.raw_metar {
        check_text("rawMetar", raw, 1, 2048)?;
    }
    check_text("upperText", &p.upper_text, 1, 4)?;
    check_text("lowerText", &p.lower_text, 1, 4)?;
    if !matches!(
        p.availability.as_str(),
        "available" | "unavailable" | "unknown"
    ) {
        return Err("an availability must be available, unavailable, or unknown".into());
    }
    if !matches!(
        p.wind_state.as_str(),
        "available" | "calm" | "missing" | "direction-missing"
    ) {
        return Err("a wind state must be available, calm, missing, or direction-missing".into());
    }
    match p.offset_min {
        Some(o) if p.valid.is_some() && offset_ok(o) => {}
        Some(_) => return Err("a plot offset must belong to a plot with a time".into()),
        None if p.valid.is_none() => {}
        None => return Err("a plot with a time carries its offset".into()),
    }
    if p.staff.is_some() != (p.wind_state == "available") {
        return Err("a wind staff belongs to an available wind only".into());
    }
    p.staff.as_ref().map_or(Ok(()), StaffSpec::validate)
}

fn ref_validate(s: &SurfacePlots, max_plots: usize, off: fn(f64) -> bool) -> Result<(), String> {
    check_text("validTime", &s.valid_time, 10, 40)?;
    if s.plots.len() > max_plots {
        return Err("too many station plots".into());
    }
    let mut seen = BTreeSet::new();
    for plot in &s.plots {
        if !seen.insert(plot.id.as_str()) {
            return Err("a station appears twice in the plots".into());
        }
    }
    if s.counts.unqueried.checked_add(s.counts.queried) != Some(s.counts.nearby) {
        return Err("the station counts do not add up".into());
    }
    for ((name, c), o) in [
        ("matched", s.counts.matched),
        ("stale", s.counts.stale),
        ("noObservation", s.counts.no_observation),
        ("failed", s.counts.failed),
    ]
    .into_iter()
    .zip([
        s.plots
            .iter()
            .filter(|p| p.availability == "available")
            .count() as u32,
        s.plots.iter().filter(|p| p.stale).count() as u32,
        s.plots
            .iter()
            .filter(|p| p.availability == "unavailable")
            .count() as u32,
        s.plots
            .iter()
            .filter(|p| p.availability == "unknown")
            .count() as u32,
    ]) {
        if c != o {
            return Err(format!("the {name} count disagrees with the records"));
        }
    }
    s.plots.iter().try_for_each(|p| ref_validate_plot(p, off))
}

fn sample_plot(id: &str) -> SurfacePlot {
    SurfacePlot {
        id: id.into(),
        longitude: -0.0,
        latitude: 0.0,
        valid: Some("2026-05-01T12:00:00Z".into()),
        offset_min: Some(-0.0),
        stale: false,
        availability: "available".into(),
        wind_state: "available".into(),
        staff: Some(StaffSpec {
            angle_deg: -0.0,
            pennants: 1,
            barbs: 2,
            halves: 1,
        }),
        temperature_c: Some(-0.0),
        dewpoint_c: Some(0.0),
        upper_text: "😀😀😀😀".into(),
        lower_text: "éééé".into(),
        label: "é".repeat(120),
        description: "ß".repeat(600),
        raw_metar: None,
    }
}

#[test]
fn parity_with_reference_across_unicode_floats_overflow_and_error_precedence() {
    let base = SurfacePlots {
        valid_time: "2026-05-01T12:00:00Z".into(),
        counts: SurfacePlotCounts {
            matched: 1,
            stale: 0,
            no_observation: 0,
            failed: 0,
            nearby: 1,
            queried: 1,
            unqueried: 0,
        },
        plots: vec![sample_plot("KTLX")],
    };
    let mut dup_and_bad_counts = base.clone();
    dup_and_bad_counts.plots.push(sample_plot("KTLX"));
    dup_and_bad_counts.counts.unqueried = u32::MAX;
    let mut bad_utf8_time = base.clone();
    bad_utf8_time.plots[0].valid = Some("2026-05-01T12:00:00é".into());
    let mut nan_temp = base.clone();
    nan_temp.plots[0].temperature_c = Some(f64::NAN);
    let mut bad_upper = base.clone();
    bad_upper.plots[0].upper_text = "😀😀😀😀😀".into();
    let mut bad_lower_utf8 = base.clone();
    bad_lower_utf8.plots[0].lower_text = "ééééé".into();
    let mut bad_lat = base.clone();
    bad_lat.plots[0].latitude = 95.0;
    bad_lat.plots[0].longitude = f64::NAN;
    let mut bad_avail = base.clone();
    bad_avail.plots[0].availability = "bogus".into();
    let mut p_stale = sample_plot("KDEN");
    p_stale.stale = true;
    p_stale.availability = "unavailable".into();
    let mut p_unknown = sample_plot("KORD");
    p_unknown.availability = "unknown".into();
    p_unknown.wind_state = "missing".into();
    p_unknown.staff = None;
    let multi_status = SurfacePlots {
        valid_time: "2026-05-01T12:00:00Z".into(),
        counts: SurfacePlotCounts {
            matched: 1,
            stale: 1,
            no_observation: 1,
            failed: 1,
            nearby: 3,
            queried: 3,
            unqueried: 0,
        },
        plots: vec![sample_plot("KTLX"), p_stale, p_unknown],
    };
    for case in [
        base,
        dup_and_bad_counts,
        bad_utf8_time,
        nan_temp,
        bad_upper,
        bad_lower_utf8,
        bad_lat,
        bad_avail,
        multi_status,
    ] {
        assert_eq!(
            case.validate(),
            ref_validate(&case, MAX_PLOTS, |o| (-60.0..=60.0).contains(&o))
        );
    }
}
