use super::*;
use crate::dto::checks::{check_text, unique};

fn ref_metrics(m: &ThresholdMetrics) -> Result<(), String> {
    if m.metrics.is_empty() || m.metrics.len() > 64 {
        return Err("metrics must hold 1 to 64 rows".into());
    }
    let keys: Vec<String> = m.metrics.iter().map(|x| x.key.clone()).collect();
    unique(&keys, "metrics")?;
    for x in &m.metrics {
        check_text("key", &x.key, 1, MAX_METRIC)?;
        check_text("label", &x.label, 1, 120)?;
        check_text("units", &x.units, 0, 40)?;
        check_text("displayLabel", &x.display_label, 1, 160)?;
        check_text("guidance", &x.guidance, 1, 300)?;
        if x.decimals > 6 {
            return Err("decimals must be at most 6".into());
        }
        if ![x.minimum, x.maximum, x.step, x.suggested]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("a control bound must be finite".into());
        }
        if x.minimum >= x.maximum {
            return Err("a control range must read minimum to maximum".into());
        }
        if x.step <= 0.0 {
            return Err("a control step must be positive".into());
        }
        if !(x.minimum..=x.maximum).contains(&x.suggested) {
            return Err("a suggested value must lie within the control range".into());
        }
    }
    if m.operators != OPERATORS {
        return Err("operators must list the six comparison rules in order".into());
    }
    if m.default_metrics.is_empty() || m.default_metrics.len() > MAX_CONDITIONS {
        return Err("defaultMetrics must hold 1 to 3 diagnostics".into());
    }
    unique(&m.default_metrics, "defaultMetrics")?;
    for k in &m.default_metrics {
        if !keys.contains(k) {
            return Err("a default metric must come from the catalog".into());
        }
    }
    Ok(())
}

fn ref_csv(c: &ThresholdCsv) -> Result<(), String> {
    check_text("fileName", &c.file_name, 1, 80)?;
    if c.csv.is_empty() || c.csv.chars().count() > MAX_CSV_CHARS {
        return Err("csv must hold 1 to 300000 characters".into());
    }
    if !c.csv.contains('\n') {
        return Err("csv must carry its rows".into());
    }
    Ok(())
}

fn sample_catalog() -> ThresholdMetrics {
    let metrics = (0..59)
        .map(|i| ThresholdMetric {
            key: format!("m_{i:02}"),
            label: format!("Parameter {i}"),
            units: if i % 3 == 0 { "J/kg" } else { "m²/s²" }.into(),
            display_label: format!("Parameter {i} (unit)"),
            decimals: (i % 3) as u8,
            minimum: 0.0,
            maximum: 5000.0,
            step: 50.0,
            suggested: 500.0,
            guidance: "Thresholds summarize raw ensemble values without smoothing.".into(),
        })
        .collect();
    ThresholdMetrics {
        metrics,
        operators: OPERATORS.into_iter().map(str::to_owned).collect(),
        default_metrics: vec!["m_00".into(), "m_30".into(), "m_58".into()],
    }
}

#[test]
fn parity_catalog_and_csv_utf8_boundaries() {
    let cat = sample_catalog();
    assert_eq!(cat.validate(), ref_metrics(&cat));

    let mut dup = cat.clone();
    dup.metrics[10].key = dup.metrics[2].key.clone();
    dup.metrics[10].decimals = 99;
    assert_eq!(dup.validate(), ref_metrics(&dup));

    let mut missing = cat.clone();
    missing.default_metrics[2] = "unknown".into();
    assert_eq!(missing.validate(), ref_metrics(&missing));

    let mut dup_def = cat.clone();
    dup_def.default_metrics = vec!["m_00".into(), "m_30".into(), "m_00".into()];
    assert_eq!(dup_def.validate(), ref_metrics(&dup_def));
    assert!(dup_def.validate().is_err());

    // Exact 300,000-char UTF-8 CSV (599,999 bytes via 2-byte 'é' plus 1-byte '\n') vs 300,001 chars.
    let mut csv_exact = "é\n".to_owned();
    csv_exact.push_str(&"é".repeat(MAX_CSV_CHARS - 2));
    let exact = ThresholdCsv {
        file_name: "thresholds.csv".into(),
        csv: csv_exact,
    };
    assert_eq!(exact.validate(), ref_csv(&exact));

    let mut over = exact.clone();
    over.csv.push('é');
    assert_eq!(over.validate(), ref_csv(&over));

    let empty = ThresholdCsv {
        file_name: "a.csv".into(),
        csv: String::new(),
    };
    assert_eq!(empty.validate(), ref_csv(&empty));
    let no_nl = ThresholdCsv {
        file_name: "a.csv".into(),
        csv: "header".into(),
    };
    assert_eq!(no_nl.validate(), ref_csv(&no_nl));
}
