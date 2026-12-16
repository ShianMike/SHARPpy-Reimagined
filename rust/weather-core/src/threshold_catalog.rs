//! Ensemble threshold parameter registry, numeric-control bounds, condition evaluation, and CSV export.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const OPERATOR_ORDER: [&str; 6] = [">", ">=", "<", "<=", "==", "between"];
pub const DEFAULT_METRICS: [&str; 3] = ["mlcape", "shear_6km", "srh_3km"];
pub const DISCLAIMER: &str =
    "Ensemble ingredient agreement; not a calibrated severe-weather probability.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub units: &'static str,
    pub notable: &'static str,
    pub decimals: u8,
}

impl ParameterSpec {
    pub fn display_units(&self) -> &'static str {
        match self.units {
            "C" => "°C",
            "F" => "°F",
            "C/km" => "°C/km",
            "deg" => "°",
            "m2/s2" => "m²/s²",
            "m3/s3" => "m³/s³",
            other => other,
        }
    }

    pub fn display_label(&self) -> String {
        format_display_label(self.label, self.display_units())
    }
}

fn format_display_label(label: &str, display_units: &str) -> String {
    if display_units.is_empty() {
        label.to_owned()
    } else {
        let mut out = String::with_capacity(label.len() + display_units.len() + 3);
        out.push_str(label);
        out.push_str(" (");
        out.push_str(display_units);
        out.push(')');
        out
    }
}

fn push_derived_label(out: &mut String, key: &str) {
    for ch in key.chars() {
        out.push(if ch == '_' {
            ' '
        } else {
            ch.to_ascii_uppercase()
        });
    }
}

const fn p(
    key: &'static str,
    label: &'static str,
    units: &'static str,
    notable: &'static str,
    decimals: u8,
) -> ParameterSpec {
    ParameterSpec {
        key,
        label,
        units,
        notable,
        decimals,
    }
}

pub const PARAMETERS: [ParameterSpec; 59] = [
    p("sbcape", "SBCAPE", "J/kg", "high", 0),
    p("sbcin", "SBCIN", "J/kg", "low", 0),
    p("mlcape", "MLCAPE", "J/kg", "high", 0),
    p("mlcin", "MLCIN", "J/kg", "low", 0),
    p("mucape", "MUCAPE", "J/kg", "high", 0),
    p("mucin", "MUCIN", "J/kg", "low", 0),
    p("mucape_3km", "MUCAPE 0-3 km", "J/kg", "high", 0),
    p("mucape_6km", "MUCAPE 0-6 km", "J/kg", "high", 0),
    p("eff_cape", "Effective CAPE", "J/kg", "high", 0),
    p("eff_cin", "Effective CIN", "J/kg", "low", 0),
    p("dcape", "DCAPE", "J/kg", "high", 0),
    p("downrush_t", "Downrush T", "C", "high", 1),
    p("ml_lcl", "ML LCL", "m AGL", "low", 0),
    p("ml_lfc", "ML LFC", "m AGL", "low", 0),
    p("mu_el", "MU EL", "m AGL", "high", 0),
    p("sb_lcl", "SB LCL", "m AGL", "low", 0),
    p("eff_inflow_base", "Eff inflow base", "hPa", "high", 0),
    p("eff_inflow_top", "Eff inflow top", "hPa", "low", 0),
    p("shear_1km", "0-1 km shear", "kt", "high", 0),
    p("shear_3km", "0-3 km shear", "kt", "high", 0),
    p("shear_6km", "0-6 km shear", "kt", "high", 0),
    p("shear_8km", "0-8 km shear", "kt", "high", 0),
    p("srh_1km", "0-1 km SRH", "m2/s2", "high", 0),
    p("srh_3km", "0-3 km SRH", "m2/s2", "high", 0),
    p("mean_wind_6km", "0-6 km mean wind", "kt", "high", 0),
    p("storm_motion_r", "Bunkers right", "kt", "high", 1),
    p("stp_cin", "STP (CIN)", "", "high", 2),
    p("stp_fixed", "STP (fixed)", "", "high", 2),
    p("scp", "Supercell composite", "", "high", 2),
    p("ship", "SHIP", "", "high", 2),
    p("sig_severe", "Sig severe", "m3/s3", "high", 0),
    p("mmp", "MCS maintenance", "", "high", 2),
    p("wndg", "Wind damage", "", "high", 2),
    p("esp", "Enhanced stretching", "", "high", 2),
    p("sherbe", "SHERBE", "", "high", 2),
    p("esrh", "Effective SRH", "m2/s2", "high", 0),
    p("ebwd", "Effective shear", "kt", "high", 0),
    p("critical_angle", "Critical angle", "deg", "high", 0),
    p("lhp", "Large hail parameter", "", "high", 2),
    p("hpi", "Hail possibility index", "", "high", 2),
    p("peskov", "Peskov index", "", "high", 1),
    p("mcs_index", "MCS index", "", "high", 2),
    p("left_scp", "Left-moving SCP", "", "high", 2),
    p("dcp", "Derecho composite", "", "high", 2),
    p("ehi_1km", "0-1 km EHI", "", "high", 2),
    p("ehi_3km", "0-3 km EHI", "", "high", 2),
    p("vgp", "Vorticity generation", "", "high", 2),
    p("nst", "Non-supercell tornado", "", "high", 2),
    p("pwat", "Precipitable water", "in", "high", 2),
    p("mean_mixr", "Mean mixing ratio", "g/kg", "high", 1),
    p("low_rh", "Low-level RH", "%", "high", 0),
    p("mid_rh", "Mid-level RH", "%", "high", 0),
    p("lapse_3km", "0-3 km lapse rate", "C/km", "high", 1),
    p("lapse_700_500", "700-500 mb lapse rate", "C/km", "high", 1),
    p("k_index", "K index", "", "high", 0),
    p("totals_totals", "Total totals", "", "high", 0),
    p("wbz", "Wet-bulb zero", "m", "high", 0),
    p("conv_t", "Convective temp", "F", "high", 0),
    p("max_t", "Max temp", "F", "high", 0),
];

pub fn parameter(key: &str) -> Option<&'static ParameterSpec> {
    let idx = match key {
        "sbcape" => 0,
        "sbcin" => 1,
        "mlcape" => 2,
        "mlcin" => 3,
        "mucape" => 4,
        "mucin" => 5,
        "mucape_3km" => 6,
        "mucape_6km" => 7,
        "eff_cape" => 8,
        "eff_cin" => 9,
        "dcape" => 10,
        "downrush_t" => 11,
        "ml_lcl" => 12,
        "ml_lfc" => 13,
        "mu_el" => 14,
        "sb_lcl" => 15,
        "eff_inflow_base" => 16,
        "eff_inflow_top" => 17,
        "shear_1km" => 18,
        "shear_3km" => 19,
        "shear_6km" => 20,
        "shear_8km" => 21,
        "srh_1km" => 22,
        "srh_3km" => 23,
        "mean_wind_6km" => 24,
        "storm_motion_r" => 25,
        "stp_cin" => 26,
        "stp_fixed" => 27,
        "scp" => 28,
        "ship" => 29,
        "sig_severe" => 30,
        "mmp" => 31,
        "wndg" => 32,
        "esp" => 33,
        "sherbe" => 34,
        "esrh" => 35,
        "ebwd" => 36,
        "critical_angle" => 37,
        "lhp" => 38,
        "hpi" => 39,
        "peskov" => 40,
        "mcs_index" => 41,
        "left_scp" => 42,
        "dcp" => 43,
        "ehi_1km" => 44,
        "ehi_3km" => 45,
        "vgp" => 46,
        "nst" => 47,
        "pwat" => 48,
        "mean_mixr" => 49,
        "low_rh" => 50,
        "mid_rh" => 51,
        "lapse_3km" => 52,
        "lapse_700_500" => 53,
        "k_index" => 54,
        "totals_totals" => 55,
        "wbz" => 56,
        "conv_t" => 57,
        "max_t" => 58,
        _ => return None,
    };
    Some(&PARAMETERS[idx])
}

fn unit_range(units: &str) -> Option<(f64, f64, f64)> {
    match units {
        "J/kg" => Some((-1000.0, 8000.0, 100.0)),
        "kt" => Some((0.0, 200.0, 5.0)),
        "m2/s2" => Some((-500.0, 1500.0, 25.0)),
        "m3/s3" => Some((0.0, 100_000.0, 1000.0)),
        "m" | "m AGL" => Some((0.0, 20_000.0, 100.0)),
        "hPa" => Some((100.0, 1100.0, 10.0)),
        "C" => Some((-60.0, 60.0, 1.0)),
        "F" => Some((-40.0, 130.0, 5.0)),
        "C/km" => Some((-10.0, 15.0, 0.5)),
        "g/kg" => Some((0.0, 30.0, 0.5)),
        "%" => Some((0.0, 100.0, 5.0)),
        "in" => Some((0.0, 4.0, 0.1)),
        "deg" => Some((0.0, 360.0, 5.0)),
        _ => None,
    }
}

fn unitless_range(decimals: u8) -> Option<(f64, f64, f64)> {
    match decimals {
        2 => Some((-5.0, 20.0, 0.25)),
        1 => Some((-20.0, 60.0, 0.5)),
        0 => Some((-50.0, 100.0, 1.0)),
        _ => None,
    }
}

fn round_even(value: f64) -> f64 {
    let floor = value.floor();
    let frac = value - floor;
    if frac < 0.5 {
        floor
    } else if frac > 0.5 {
        floor + 1.0
    } else if (floor as i64) % 2 == 0 {
        floor
    } else {
        floor + 1.0
    }
}

fn round_decimals(value: f64, decimals: u8) -> f64 {
    if decimals == 0 {
        return round_even(value);
    }
    let scale = 10_f64.powi(i32::from(decimals));
    round_even(value * scale) / scale
}

fn nice_step(step: f64, decimals: u8) -> f64 {
    let smallest = 10_f64.powi(-i32::from(decimals));
    smallest.max(round_decimals(step, decimals))
}

fn derived_suggestion(minimum: f64, maximum: f64, step: f64, notable: &str) -> f64 {
    let extent = if notable.trim().eq_ignore_ascii_case("low") && minimum < 0.0 {
        minimum
    } else {
        maximum
    };
    let snapped = round_even(extent / 8.0 / step) * step;
    snapped.clamp(minimum, maximum)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThresholdMetricEntry {
    pub key: String,
    pub label: String,
    pub units: String,
    pub display_label: String,
    pub decimals: u8,
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
    pub suggested: f64,
    pub guidance: String,
    #[serde(skip)]
    pub derived: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThresholdMetricsCatalog {
    pub metrics: Vec<ThresholdMetricEntry>,
    pub operators: Vec<String>,
    pub default_metrics: Vec<String>,
}

fn control_for_spec(item: &ParameterSpec) -> ThresholdMetricEntry {
    let bounds = if item.units.is_empty() {
        unitless_range(item.decimals)
    } else {
        unit_range(item.units)
    };
    let derived = bounds.is_none();
    let (minimum, maximum, raw_step) = bounds.unwrap_or((-100_000.0, 100_000.0, 1.0));
    let step = nice_step(raw_step, item.decimals);
    let raw_suggested = match item.key {
        "mlcape" => 1000.0,
        "shear_6km" => 35.0,
        "srh_3km" => 150.0,
        _ => derived_suggestion(minimum, maximum, step, item.notable),
    };
    let suggested = round_decimals(raw_suggested, item.decimals);
    let display_units = item.display_units();
    let units_text = if display_units.is_empty() {
        "unitless values"
    } else {
        display_units
    };
    let plural = if item.decimals == 1 { "" } else { "s" };
    let prec = usize::from(item.decimals);
    let mut guidance = String::with_capacity(item.label.len() + units_text.len() + 80);
    let _ = std::fmt::Write::write_fmt(
        &mut guidance,
        format_args!(
            "{} in {units_text}, to {} decimal place{plural}, stepping by {:.prec$}, between {:.prec$} and {:.prec$}.",
            item.label,
            item.decimals,
            step,
            minimum,
            maximum,
            prec = prec,
        ),
    );
    let display_label = format_display_label(item.label, display_units);
    ThresholdMetricEntry {
        key: item.key.to_owned(),
        label: item.label.to_owned(),
        units: display_units.to_owned(),
        display_label,
        decimals: item.decimals,
        minimum,
        maximum,
        step,
        suggested,
        guidance,
        derived,
    }
}

pub fn control_for(key: &str) -> ThresholdMetricEntry {
    if let Some(item) = parameter(key) {
        return control_for_spec(item);
    }
    let mut label = String::with_capacity(key.len());
    push_derived_label(&mut label, key);
    let guidance = format!(
        "{label} in unitless values, to 1 decimal place, stepping by 1.0, between -100000.0 and 100000.0."
    );
    ThresholdMetricEntry {
        key: key.to_owned(),
        display_label: label.clone(),
        label,
        units: String::new(),
        decimals: 1,
        minimum: -100_000.0,
        maximum: 100_000.0,
        step: 1.0,
        suggested: 0.0,
        guidance,
        derived: true,
    }
}

pub fn metrics_catalog() -> ThresholdMetricsCatalog {
    ThresholdMetricsCatalog {
        metrics: PARAMETERS.iter().map(control_for_spec).collect(),
        operators: OPERATOR_ORDER.iter().map(|&op| op.to_owned()).collect(),
        default_metrics: DEFAULT_METRICS.iter().map(|&k| k.to_owned()).collect(),
    }
}

pub fn fraction_text(numerator: isize, denominator: isize, decimals: usize) -> String {
    if denominator <= 0 {
        return "—".to_owned();
    }
    let share = (numerator as f64) / (denominator as f64);
    format!("{numerator}/{denominator} ({:.decimals$}%)", share * 100.0)
}

pub fn condition_summary(
    metric: &str,
    operator: &str,
    value: f64,
    upper: Option<f64>,
    units: &str,
) -> String {
    use std::fmt::Write as _;

    let (known_label, display_units, decimals) = match parameter(metric) {
        Some(item) => (
            Some(item.label),
            item.display_units(),
            usize::from(item.decimals),
        ),
        None => (None, units, 1),
    };
    let base_len = known_label.map_or(metric.len(), str::len);
    let mut out = String::with_capacity(base_len + display_units.len() + 28);
    if let Some(label) = known_label {
        out.push_str(label);
    } else {
        push_derived_label(&mut out, metric);
    }
    if operator == "between" {
        let high = upper.unwrap_or(value);
        let _ = write!(out, " between {value:.decimals$} and {high:.decimals$}");
    } else {
        let symbol = match operator {
            ">=" => "≥",
            "<=" => "≤",
            "==" => "=",
            other => other,
        };
        let _ = write!(out, " {symbol} {value:.decimals$}");
    }
    if !display_units.is_empty() {
        out.push(' ');
        out.push_str(display_units);
    }
    out
}

pub fn evaluate_condition(
    operator: &str,
    value: f64,
    upper: Option<f64>,
    candidate: f64,
) -> Option<bool> {
    if !candidate.is_finite() || candidate <= -9998.0 {
        return None;
    }
    match operator {
        ">" => Some(candidate > value),
        ">=" => Some(candidate >= value),
        "<" => Some(candidate < value),
        "<=" => Some(candidate <= value),
        "==" => {
            let tol = (1e-9 * candidate.abs().max(value.abs())).max(1e-9);
            Some((candidate - value).abs() <= tol)
        }
        "between" => Some(candidate >= value && candidate <= upper.unwrap_or(value)),
        _ => None,
    }
}

#[derive(Deserialize)]
pub struct CsvMemberInput {
    pub member: String,
    pub loaded: bool,
    pub usable: bool,
    pub satisfied: Option<bool>,
    pub reason: Option<String>,
    pub state: String,
    pub state_label: String,
    pub values: BTreeMap<String, Option<f64>>,
}

#[derive(Deserialize)]
pub struct CsvResultInput {
    pub definition_name: String,
    pub definition_summary: String,
    pub valid_time: Option<String>,
    pub qualifying_count: usize,
    pub nonqualifying_count: usize,
    pub loaded_unusable_count: usize,
    pub not_loaded_count: usize,
    pub usable_count: usize,
    pub loaded_count: usize,
    pub requested_count: usize,
    pub resolved_count: usize,
    pub not_evaluated_count: usize,
    pub agreement_fraction: Option<f64>,
    pub agreement: String,
    pub requested_coverage: Option<f64>,
    pub coverage: String,
    pub counts_reconcile: bool,
    pub cancelled: bool,
    pub members: Vec<CsvMemberInput>,
}

#[inline]
fn py_bool_bytes(value: bool) -> &'static [u8] {
    if value {
        b"True"
    } else {
        b"False"
    }
}

#[inline]
fn usize_to_ascii(mut n: usize, buf: &mut [u8; 20]) -> &[u8] {
    const { assert!(usize::BITS <= 64) };
    let mut idx = buf.len();
    loop {
        idx -= 1;
        buf[idx] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    &buf[idx..]
}

fn write_py_json_values_into(
    values: &BTreeMap<String, Option<f64>>,
    buf: &mut Vec<u8>,
) -> Result<(), String> {
    buf.clear();
    buf.push(b'{');
    for (idx, (k, v)) in values.iter().enumerate() {
        if idx > 0 {
            buf.extend_from_slice(b", ");
        }
        serde_json::to_writer(&mut *buf, k).map_err(|e| e.to_string())?;
        buf.extend_from_slice(b": ");
        match v {
            Some(num) => serde_json::to_writer(&mut *buf, num).map_err(|e| e.to_string())?,
            None => buf.extend_from_slice(b"null"),
        }
    }
    buf.push(b'}');
    Ok(())
}

pub fn export_csv_text(results: &[CsvResultInput]) -> Result<String, String> {
    let (total_rows, total_metrics) =
        results.iter().fold((0usize, 0usize), |(rows, metrics), r| {
            let r_metrics = r
                .members
                .iter()
                .fold(0usize, |acc, m| acc.saturating_add(m.values.len()));
            (
                rows.saturating_add(r.members.len()),
                metrics.saturating_add(r_metrics),
            )
        });
    let initial_capacity = 384usize
        .saturating_add(total_rows.saturating_mul(384))
        .saturating_add(total_metrics.saturating_mul(24));
    let mut csv_buf = Vec::new();
    let _ = csv_buf.try_reserve(initial_capacity);
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::Any(b'\n'))
        .from_writer(csv_buf);
    writer
        .write_record([
            "definition",
            "definition_summary",
            "valid_time",
            "member",
            "loaded",
            "usable",
            "satisfied",
            "reason",
            "state",
            "state_label",
            "qualifying_count",
            "nonqualifying_count",
            "loaded_unusable_count",
            "not_loaded_count",
            "usable_count",
            "loaded_count",
            "requested_count",
            "resolved_count",
            "not_evaluated_count",
            "agreement_fraction",
            "agreement",
            "requested_coverage",
            "coverage",
            "counts_reconcile",
            "cancelled",
            "diagnostic_values",
            "interpretation",
        ])
        .map_err(|e| e.to_string())?;
    let mut diag_buf = Vec::with_capacity(128);
    let mut c_buf = [[0u8; 20]; 9];
    for result in results {
        let valid_time = result.valid_time.as_deref().unwrap_or("");
        let agreement_fraction = result
            .agreement_fraction
            .map(|v| v.to_string())
            .unwrap_or_default();
        let requested_coverage = result
            .requested_coverage
            .map(|v| v.to_string())
            .unwrap_or_default();
        let [b0, b1, b2, b3, b4, b5, b6, b7, b8] = &mut c_buf;
        let q_count = usize_to_ascii(result.qualifying_count, b0);
        let nq_count = usize_to_ascii(result.nonqualifying_count, b1);
        let lu_count = usize_to_ascii(result.loaded_unusable_count, b2);
        let nl_count = usize_to_ascii(result.not_loaded_count, b3);
        let u_count = usize_to_ascii(result.usable_count, b4);
        let l_count = usize_to_ascii(result.loaded_count, b5);
        let req_count = usize_to_ascii(result.requested_count, b6);
        let res_count = usize_to_ascii(result.resolved_count, b7);
        let ne_count = usize_to_ascii(result.not_evaluated_count, b8);
        let def_name = result.definition_name.as_bytes();
        let def_summary = result.definition_summary.as_bytes();
        let vt_bytes = valid_time.as_bytes();
        let af_bytes = agreement_fraction.as_bytes();
        let agr_bytes = result.agreement.as_bytes();
        let rc_bytes = requested_coverage.as_bytes();
        let cov_bytes = result.coverage.as_bytes();
        let cr_bytes = py_bool_bytes(result.counts_reconcile);
        let can_bytes = py_bool_bytes(result.cancelled);
        for member in &result.members {
            let satisfied = member.satisfied.map(py_bool_bytes).unwrap_or(b"");
            let reason = member.reason.as_deref().unwrap_or("");
            write_py_json_values_into(&member.values, &mut diag_buf)?;
            writer
                .write_record([
                    def_name,
                    def_summary,
                    vt_bytes,
                    member.member.as_bytes(),
                    py_bool_bytes(member.loaded),
                    py_bool_bytes(member.usable),
                    satisfied,
                    reason.as_bytes(),
                    member.state.as_bytes(),
                    member.state_label.as_bytes(),
                    q_count,
                    nq_count,
                    lu_count,
                    nl_count,
                    u_count,
                    l_count,
                    req_count,
                    res_count,
                    ne_count,
                    af_bytes,
                    agr_bytes,
                    rc_bytes,
                    cov_bytes,
                    cr_bytes,
                    can_bytes,
                    diag_buf.as_slice(),
                    DISCLAIMER.as_bytes(),
                ])
                .map_err(|e| e.to_string())?;
        }
    }
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_contract_fixture_exactly() {
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../src-tauri/contracts/bridge/soundings/threshold-metrics.result.json"
        ))
        .unwrap();
        let actual = serde_json::to_value(metrics_catalog()).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn condition_summary_and_fraction_match_contract() {
        assert_eq!(
            condition_summary("mlcape", ">=", 2350.0, None, "J/kg"),
            "MLCAPE ≥ 2350 J/kg"
        );
        assert_eq!(
            condition_summary("shear_6km", "between", 20.0, Some(60.0), "kt"),
            "0-6 km shear between 20 and 60 kt"
        );
        assert_eq!(fraction_text(1, 3, 0), "1/3 (33%)");
        assert_eq!(fraction_text(0, 0, 0), "—");
    }

    #[test]
    fn parameter_dispatch_and_summary_cover_all_specs_and_edge_cases() {
        assert_eq!(PARAMETERS.len(), 59);
        for (idx, spec) in PARAMETERS.iter().enumerate() {
            assert!(PARAMETERS[idx + 1..]
                .iter()
                .all(|other| other.key != spec.key));
            let found = parameter(spec.key).expect("every parameter key must resolve");
            assert_eq!(found, &PARAMETERS[idx]);
            assert_eq!(control_for(spec.key), control_for_spec(spec));
            assert_eq!(spec.display_label(), control_for_spec(spec).display_label);
        }
        assert!(parameter("custom_index_é").is_none());
        let custom = control_for("custom_index_é");
        assert!(custom.derived);
        assert_eq!(custom.label, "CUSTOM INDEX é");
        assert_eq!(custom.display_label, "CUSTOM INDEX é");
        assert_eq!(
            condition_summary("custom_index_é", ">=", 2.5, None, "u"),
            "CUSTOM INDEX é ≥ 2.5 u"
        );

        assert_eq!(
            condition_summary("stp_cin", ">", 1.25, None, "ignored"),
            "STP (CIN) > 1.25"
        );
        assert_eq!(
            condition_summary("downrush_t", "<=", -5.0, None, ""),
            "Downrush T ≤ -5.0 °C"
        );
        assert_eq!(
            condition_summary("critical_angle", "==", 180.0, None, ""),
            "Critical angle = 180 °"
        );
        assert_eq!(
            condition_summary("pwat", "between", 1.5, None, ""),
            "Precipitable water between 1.50 and 1.50 in"
        );
        assert_eq!(
            condition_summary("my_custom_idx", ">=", 2.5, None, "u"),
            "MY CUSTOM IDX ≥ 2.5 u"
        );
        assert_eq!(
            condition_summary("my_custom_idx", "custom_op", 2.5, None, ""),
            "MY CUSTOM IDX custom_op 2.5"
        );

        assert_eq!(evaluate_condition(">", 100.0, None, -9998.0), None);
        assert_eq!(evaluate_condition(">", 100.0, None, f64::NAN), None);
        assert_eq!(evaluate_condition(">", 100.0, None, f64::INFINITY), None);
        assert_eq!(
            evaluate_condition("==", 1e12, None, 1e12 + 500.0),
            Some(true)
        );
        assert_eq!(
            evaluate_condition("between", 10.0, Some(20.0), 20.0),
            Some(true)
        );
        assert_eq!(evaluate_condition("invalid", 10.0, None, 15.0), None);
    }

    #[test]
    fn export_csv_text_handles_large_ensembles_escapes_and_special_floats() {
        let mut special_vals = BTreeMap::new();
        special_vals.insert("quoted\"key,newline\n\\".to_owned(), Some(-0.0));
        special_vals.insert("nan_val".to_owned(), Some(f64::NAN));
        special_vals.insert("neg_inf_val".to_owned(), Some(f64::NEG_INFINITY));
        special_vals.insert("inf_val".to_owned(), Some(f64::INFINITY));
        special_vals.insert("missing".to_owned(), None);
        special_vals.insert("mlcape".to_owned(), Some(2450.75));

        let members = (0..52)
            .map(|i| CsvMemberInput {
                member: format!("mem_{i:02}"),
                loaded: i % 5 != 0,
                usable: i % 4 != 0,
                satisfied: match i % 3 {
                    0 => Some(true),
                    1 => Some(false),
                    _ => None,
                },
                reason: (i % 7 == 0).then(|| "comma, \"quote\"\nline".to_owned()),
                state: "qualifying".to_owned(),
                state_label: "Qualifying".to_owned(),
                values: if i == 0 {
                    special_vals.clone()
                } else if i == 1 {
                    BTreeMap::new()
                } else {
                    BTreeMap::from([
                        ("mlcape".to_owned(), Some(1000.0 + f64::from(i) * 25.0)),
                        ("shear_6km".to_owned(), Some(35.0 + f64::from(i % 15))),
                    ])
                },
            })
            .collect();

        let results = vec![
            CsvResultInput {
                definition_name: "Large, \"Multi\"\nDef".to_owned(),
                definition_summary: "MLCAPE ≥ 1500 J/kg".to_owned(),
                valid_time: Some("2026-10-17T18:00:00Z".to_owned()),
                qualifying_count: 18,
                nonqualifying_count: 17,
                loaded_unusable_count: 7,
                not_loaded_count: 10,
                usable_count: 35,
                loaded_count: 42,
                requested_count: 52,
                resolved_count: 52,
                not_evaluated_count: 0,
                agreement_fraction: Some(18.0 / 35.0),
                agreement: "18/35 (51%)".to_owned(),
                requested_coverage: Some(35.0 / 52.0),
                coverage: "35/52 (67%)".to_owned(),
                counts_reconcile: true,
                cancelled: false,
                members,
            },
            CsvResultInput {
                definition_name: "Empty".to_owned(),
                definition_summary: "empty".to_owned(),
                valid_time: None,
                qualifying_count: 0,
                nonqualifying_count: 0,
                loaded_unusable_count: 0,
                not_loaded_count: 0,
                usable_count: 0,
                loaded_count: 0,
                requested_count: 10,
                resolved_count: 0,
                not_evaluated_count: 10,
                agreement_fraction: None,
                agreement: "—".to_owned(),
                requested_coverage: None,
                coverage: "0/10 (0%)".to_owned(),
                counts_reconcile: true,
                cancelled: true,
                members: vec![CsvMemberInput {
                    member: "m0".to_owned(),
                    loaded: false,
                    usable: false,
                    satisfied: None,
                    reason: None,
                    state: "not_evaluated".to_owned(),
                    state_label: "Not evaluated".to_owned(),
                    values: BTreeMap::new(),
                }],
            },
        ];

        let csv_out = export_csv_text(&results).unwrap();
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(true)
            .from_reader(csv_out.as_bytes());
        assert_eq!(
            rdr.headers().unwrap().iter().collect::<Vec<_>>(),
            vec![
                "definition",
                "definition_summary",
                "valid_time",
                "member",
                "loaded",
                "usable",
                "satisfied",
                "reason",
                "state",
                "state_label",
                "qualifying_count",
                "nonqualifying_count",
                "loaded_unusable_count",
                "not_loaded_count",
                "usable_count",
                "loaded_count",
                "requested_count",
                "resolved_count",
                "not_evaluated_count",
                "agreement_fraction",
                "agreement",
                "requested_coverage",
                "coverage",
                "counts_reconcile",
                "cancelled",
                "diagnostic_values",
                "interpretation",
            ]
        );
        let rows: Vec<csv::StringRecord> = rdr.records().map(Result::unwrap).collect();
        assert_eq!(rows.len(), 53);
        assert_eq!(&rows[0][0], "Large, \"Multi\"\nDef");
        assert_eq!(&rows[0][4], "False");
        assert_eq!(&rows[0][6], "True");
        assert_eq!(&rows[0][7], "comma, \"quote\"\nline");
        assert_eq!(&rows[0][23], "True");
        assert_eq!(&rows[0][24], "False");
        assert_eq!(
            (10..=18).map(|c| &rows[0][c]).collect::<Vec<_>>(),
            vec!["18", "17", "7", "10", "35", "42", "52", "52", "0"]
        );
        assert_eq!(
            &rows[0][25],
            "{\"inf_val\": null, \"missing\": null, \"mlcape\": 2450.75, \"nan_val\": null, \"neg_inf_val\": null, \"quoted\\\"key,newline\\n\\\\\": -0.0}"
        );
        assert_eq!(&rows[0][26], DISCLAIMER);
        assert_eq!(&rows[1][4], "True");
        assert_eq!(&rows[1][6], "False");
        assert_eq!(&rows[1][25], "{}");
        assert_eq!(&rows[2][6], "");
        assert_eq!(&rows[52][2], "");
        assert_eq!(
            (10..=18).map(|c| &rows[52][c]).collect::<Vec<_>>(),
            vec!["0", "0", "0", "0", "0", "0", "10", "0", "10"]
        );
        assert_eq!(&rows[52][19], "");
        assert_eq!(&rows[52][21], "");
        assert_eq!(&rows[52][24], "True");

        let leading_empty = CsvResultInput {
            definition_name: "LeadingEmpty".to_owned(),
            definition_summary: "sparse".to_owned(),
            valid_time: Some("2026-10-17T18:00:00Z".to_owned()),
            qualifying_count: 1,
            nonqualifying_count: 0,
            loaded_unusable_count: 0,
            not_loaded_count: 1,
            usable_count: 1,
            loaded_count: 1,
            requested_count: 2,
            resolved_count: 2,
            not_evaluated_count: 0,
            agreement_fraction: Some(1.0),
            agreement: "1/1 (100%)".to_owned(),
            requested_coverage: Some(0.5),
            coverage: "1/2 (50%)".to_owned(),
            counts_reconcile: true,
            cancelled: false,
            members: vec![
                CsvMemberInput {
                    member: "m0".to_owned(),
                    loaded: false,
                    usable: false,
                    satisfied: None,
                    reason: Some("not_loaded".to_owned()),
                    state: "not_loaded".to_owned(),
                    state_label: "Not loaded".to_owned(),
                    values: BTreeMap::new(),
                },
                CsvMemberInput {
                    member: "m1".to_owned(),
                    loaded: true,
                    usable: true,
                    satisfied: Some(true),
                    reason: None,
                    state: "qualifying".to_owned(),
                    state_label: "Qualifying".to_owned(),
                    values: BTreeMap::from([
                        ("mlcape".to_owned(), Some(2100.0)),
                        ("shear_6km".to_owned(), Some(45.0)),
                    ]),
                },
            ],
        };
        let sparse_csv = export_csv_text(&[leading_empty]).unwrap();
        let mut sparse_rdr = csv::ReaderBuilder::new()
            .has_headers(true)
            .from_reader(sparse_csv.as_bytes());
        let sparse_rows: Vec<csv::StringRecord> =
            sparse_rdr.records().map(Result::unwrap).collect();
        assert_eq!(sparse_rows.len(), 2);
        assert_eq!(&sparse_rows[0][3], "m0");
        assert_eq!(&sparse_rows[0][4], "False");
        assert_eq!(&sparse_rows[0][6], "");
        assert_eq!(&sparse_rows[0][25], "{}");
        assert_eq!(&sparse_rows[1][3], "m1");
        assert_eq!(&sparse_rows[1][4], "True");
        assert_eq!(&sparse_rows[1][6], "True");
        assert_eq!(
            &sparse_rows[1][25],
            "{\"mlcape\": 2100.0, \"shear_6km\": 45.0}"
        );

        let empty_out = export_csv_text(&[]).unwrap();
        assert_eq!(empty_out.lines().count(), 1);
        assert!(empty_out.ends_with('\n'));
        let header_only_result = CsvResultInput {
            definition_name: "NoMembers".to_owned(),
            definition_summary: "none".to_owned(),
            valid_time: None,
            qualifying_count: 0,
            nonqualifying_count: 0,
            loaded_unusable_count: 0,
            not_loaded_count: 0,
            usable_count: 0,
            loaded_count: 0,
            requested_count: 0,
            resolved_count: 0,
            not_evaluated_count: 0,
            agreement_fraction: None,
            agreement: "—".to_owned(),
            requested_coverage: None,
            coverage: "—".to_owned(),
            counts_reconcile: true,
            cancelled: false,
            members: Vec::new(),
        };
        assert_eq!(export_csv_text(&[header_only_result]).unwrap(), empty_out);

        let mut buf = [0u8; 20];
        assert_eq!(usize_to_ascii(0, &mut buf), b"0");
        assert_eq!(usize_to_ascii(9, &mut buf), b"9");
        assert_eq!(usize_to_ascii(10, &mut buf), b"10");
        assert_eq!(
            usize_to_ascii(usize::MAX, &mut buf),
            usize::MAX.to_string().as_bytes()
        );
    }
}
