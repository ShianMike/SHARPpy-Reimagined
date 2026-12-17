use super::*;
use crate::dto::checks::{check_opt_text, check_text};

fn ref_label_set(key: &str, label: &str, units: &str, decimals: u8) -> Result<(), String> {
    check_text("key", key, 1, 40)?;
    check_text("label", label, 1, 80)?;
    check_text("units", units, 0, 20)?;
    if decimals > 6 {
        return Err(format!("{key}: decimals must be at most 6"));
    }
    Ok(())
}

fn ref_table(t: &DataTable) -> Result<(), String> {
    check_text("table title", &t.title, 1, 80)?;
    if t.columns.len() > MAX_COLUMNS || t.rows.len() > MAX_ROWS {
        return Err("the table is too large".into());
    }
    for c in &t.columns {
        ref_label_set(&c.key, &c.label, &c.units, c.decimals)?;
    }
    for r in &t.rows {
        check_text("row key", &r.key, 1, 40)?;
        check_text("row label", &r.label, 1, 80)?;
        check_text("row short label", &r.short, 0, 12)?;
        if r.values.len() != t.columns.len() {
            return Err(format!(
                "row {} has {} values for {} columns",
                r.key,
                r.values.len(),
                t.columns.len()
            ));
        }
    }
    Ok(())
}

fn ref_analysis(a: &SoundingAnalysis) -> Result<(), String> {
    check_text("soundingId", &a.sounding_id, 1, 64)?;
    check_text("hazard", &a.hazard, 1, 60)?;
    check_opt_text("watchType", a.watch_type.as_ref(), 60)?;
    check_opt_text("validTime", a.valid_time.as_ref(), 40)?;
    ref_table(&a.parcel_table)?;
    ref_table(&a.motion_table)?;
    if a.groups.len() > MAX_GROUPS {
        return Err("too many groups".into());
    }
    let count: usize = a.groups.iter().map(|g| g.parameters.len()).sum();
    if count > MAX_PARAMETERS {
        return Err("too many parameters".into());
    }
    for group in &a.groups {
        check_text("group name", &group.name, 1, 80)?;
        for p in &group.parameters {
            ref_label_set(&p.key, &p.label, &p.units, p.decimals)?;
        }
    }
    Ok(())
}

fn sample_analysis() -> SoundingAnalysis {
    let make_table = |title: &str| DataTable {
        title: title.into(),
        columns: (0..6)
            .map(|c| TableColumn {
                key: format!("c{c}"),
                label: format!("Column {c}"),
                units: if c % 2 == 0 { "J/kg" } else { "°C" }.into(),
                decimals: 1,
            })
            .collect(),
        rows: (0..8)
            .map(|r| TableRow {
                key: format!("p{r}"),
                label: format!("Parcel Δθe #{r}"),
                short: format!("P{r}"),
                values: vec![Some(1200.0 + r as f64); 6],
            })
            .collect(),
    };
    let groups = (0..12_usize)
        .map(|g| AnalysisGroup {
            name: format!("Group {g} — Severe Metrics"),
            parameters: (0..15_usize)
                .map(|p| AnalysisParameter {
                    key: format!("g{g}_p{p}"),
                    label: format!("Index Δθe {g}/{p}"),
                    units: if p % 2 == 0 { "m²/s²" } else { "°C" }.into(),
                    decimals: 2,
                    notable: if p % 2 == 0 {
                        Notable::High
                    } else {
                        Notable::Low
                    },
                    value: Some(p as f64 * 10.5),
                })
                .collect(),
        })
        .collect();
    SoundingAnalysis {
        sounding_id: "oun-2026121718".into(),
        valid_time: Some("2026-12-17T18:00:00Z".into()),
        watch_type: Some("PDS TOR".into()),
        hazard: "PDS TORNADO".into(),
        parcel_table: make_table("Parcel Summary"),
        motion_table: make_table("Storm Motion"),
        groups,
    }
}

#[test]
fn parity_analysis_unicode_and_error_precedence() {
    let mut a = sample_analysis();
    assert_eq!(a.validate(), ref_analysis(&a));

    a.groups[0].parameters[0].units = "°C Δθe".repeat(3);
    assert_eq!(a.validate(), ref_analysis(&a));
    a.groups[0].parameters[0].units = "°".repeat(21);
    assert_eq!(a.validate(), ref_analysis(&a));

    a = sample_analysis();
    a.parcel_table.rows[0].values.pop();
    assert_eq!(a.validate(), ref_analysis(&a));
    a.parcel_table.rows[0].values.push(Some(1.0));
    a.groups[0].parameters[0].decimals = 7;
    assert_eq!(a.validate(), ref_analysis(&a));
}
