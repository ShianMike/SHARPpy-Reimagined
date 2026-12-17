use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyTuple};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const NOAA_HGT: u16 = 1 << 0;
const NOAA_TMP: u16 = 1 << 1;
const NOAA_UGRD: u16 = 1 << 2;
const NOAA_VGRD: u16 = 1 << 3;
const NOAA_RH: u16 = 1 << 4;
const NOAA_SPFH: u16 = 1 << 5;
const NOAA_VVEL: u16 = 1 << 6;
const NOAA_DZDT: u16 = 1 << 7;
const NOAA_ABSV: u16 = 1 << 8;
const NOAA_PRES: u16 = 1 << 9;
const NOAA_DPT: u16 = 1 << 10;

const NOAA_REQUIRED_FIELDS: [(&str, u16); 4] = [
    ("HGT", NOAA_HGT),
    ("TMP", NOAA_TMP),
    ("UGRD", NOAA_UGRD),
    ("VGRD", NOAA_VGRD),
];
const NOAA_REQ_MASK: u16 = NOAA_HGT | NOAA_TMP | NOAA_UGRD | NOAA_VGRD;

const IFS_GH: u16 = 1 << 0;
const IFS_T: u16 = 1 << 1;
const IFS_U: u16 = 1 << 2;
const IFS_V: u16 = 1 << 3;
const IFS_R: u16 = 1 << 4;
const IFS_Q: u16 = 1 << 5;
const IFS_W: u16 = 1 << 6;
const IFS_VO: u16 = 1 << 7;
const IFS_Z: u16 = 1 << 8;
const IFS_SP: u16 = 1 << 9;
const IFS_2T: u16 = 1 << 10;
const IFS_2D: u16 = 1 << 11;
const IFS_10U: u16 = 1 << 12;
const IFS_10V: u16 = 1 << 13;

const IFS_REQUIRED_FIELDS: [(&str, u16); 4] =
    [("gh", IFS_GH), ("t", IFS_T), ("u", IFS_U), ("v", IFS_V)];
const IFS_REQ_MASK: u16 = IFS_GH | IFS_T | IFS_U | IFS_V;
const IFS_SURFACE_MASK: u16 = IFS_Z | IFS_SP | IFS_2T | IFS_2D | IFS_10U | IFS_10V;

pub(crate) const NOAA_SURFACE_SEARCH: &str = concat!(
    ":(?:PRES|HGT):surface:",
    "|:(?:TMP|DPT|RH|SPFH):2 m above ground:",
    "|:(?:UGRD|VGRD):10 m above ground:",
);

pub(crate) const IFS_SURFACE_SEARCH: &str = ":(?:z|sp|2t|2d|10u|10v):sfc:";

const MAX_RANGE_WORKERS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct ByteSpan {
    pub(crate) start: u64,
    pub(crate) end: u64,
}

impl ByteSpan {
    pub(crate) fn size(self) -> u64 {
        self.end - self.start + 1
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum TransportPlanError {
    MissingEnd,
    InvalidRange,
    EmptyRanges,
}

impl TransportPlanError {
    fn message(&self) -> &'static str {
        match self {
            Self::MissingEnd => "inventory has no ending byte for a selected GRIB message",
            Self::InvalidRange => "inventory contains an invalid byte range",
            Self::EmptyRanges => "inventory returned no byte ranges for the selected fields",
        }
    }
}

fn transport_error(py: Python<'_>, err: TransportPlanError) -> PyErr {
    let message = err.message();
    py.import("sharpmod.models.model_transport")
        .and_then(|module| module.getattr("OptimizedTransportUnavailable"))
        .and_then(|cls| cls.call1((message,)))
        .map(PyErr::from_value)
        .unwrap_or_else(|_| PyRuntimeError::new_err(message))
}

fn collect_strings(values: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let mut out = Vec::new();
    for item in values.try_iter()? {
        let item = item?;
        if let Ok(s) = item.extract::<String>() {
            out.push(s);
        } else {
            out.push(item.str()?.to_str()?.to_owned());
        }
    }
    Ok(out)
}

fn collect_optional_strings(values: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    if values.is_none() {
        return Ok(Vec::new());
    }
    collect_strings(values)
}

#[inline]
const fn is_regex_meta(ch: char) -> bool {
    matches!(
        ch,
        '(' | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '?'
            | '*'
            | '+'
            | '-'
            | '|'
            | '^'
            | '$'
            | '\\'
            | '.'
            | '&'
            | '~'
            | '#'
            | ' '
            | '\t'
            | '\n'
            | '\r'
            | '\x0b'
            | '\x0c'
    )
}

fn push_escaped_cased(out: &mut String, input: &str, uppercase: bool) {
    if input.is_ascii() {
        for &byte in input.as_bytes() {
            let cased = if uppercase {
                char::from(byte.to_ascii_uppercase())
            } else {
                char::from(byte.to_ascii_lowercase())
            };
            if is_regex_meta(cased) {
                out.push('\\');
            }
            out.push(cased);
        }
        return;
    }
    let cased = if uppercase {
        input.to_uppercase()
    } else {
        input.to_lowercase()
    };
    for ch in cased.chars() {
        if is_regex_meta(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
}

fn noaa_field_bit(raw: &str) -> u16 {
    if !raw.is_ascii() {
        return match raw.to_uppercase().as_str() {
            "HGT" => NOAA_HGT,
            "TMP" => NOAA_TMP,
            "UGRD" => NOAA_UGRD,
            "VGRD" => NOAA_VGRD,
            "RH" => NOAA_RH,
            "SPFH" => NOAA_SPFH,
            "VVEL" => NOAA_VVEL,
            "DZDT" => NOAA_DZDT,
            "ABSV" => NOAA_ABSV,
            "PRES" => NOAA_PRES,
            "DPT" => NOAA_DPT,
            _ => 0,
        };
    }
    match raw.len() {
        2 if raw.eq_ignore_ascii_case("RH") => NOAA_RH,
        3 => {
            if raw.eq_ignore_ascii_case("HGT") {
                NOAA_HGT
            } else if raw.eq_ignore_ascii_case("TMP") {
                NOAA_TMP
            } else if raw.eq_ignore_ascii_case("DPT") {
                NOAA_DPT
            } else {
                0
            }
        }
        4 => {
            if raw.eq_ignore_ascii_case("UGRD") {
                NOAA_UGRD
            } else if raw.eq_ignore_ascii_case("VGRD") {
                NOAA_VGRD
            } else if raw.eq_ignore_ascii_case("SPFH") {
                NOAA_SPFH
            } else if raw.eq_ignore_ascii_case("VVEL") {
                NOAA_VVEL
            } else if raw.eq_ignore_ascii_case("DZDT") {
                NOAA_DZDT
            } else if raw.eq_ignore_ascii_case("ABSV") {
                NOAA_ABSV
            } else if raw.eq_ignore_ascii_case("PRES") {
                NOAA_PRES
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn ifs_field_bit(raw: &str) -> u16 {
    if !raw.is_ascii() {
        return match raw.to_lowercase().as_str() {
            "gh" => IFS_GH,
            "t" => IFS_T,
            "u" => IFS_U,
            "v" => IFS_V,
            "r" => IFS_R,
            "q" => IFS_Q,
            "w" => IFS_W,
            "vo" => IFS_VO,
            "z" => IFS_Z,
            "sp" => IFS_SP,
            "2t" => IFS_2T,
            "2d" => IFS_2D,
            "10u" => IFS_10U,
            "10v" => IFS_10V,
            _ => 0,
        };
    }
    match raw.len() {
        1 => match raw.as_bytes()[0].to_ascii_lowercase() {
            b't' => IFS_T,
            b'u' => IFS_U,
            b'v' => IFS_V,
            b'r' => IFS_R,
            b'q' => IFS_Q,
            b'w' => IFS_W,
            b'z' => IFS_Z,
            _ => 0,
        },
        2 => {
            if raw.eq_ignore_ascii_case("gh") {
                IFS_GH
            } else if raw.eq_ignore_ascii_case("vo") {
                IFS_VO
            } else if raw.eq_ignore_ascii_case("sp") {
                IFS_SP
            } else if raw.eq_ignore_ascii_case("2t") {
                IFS_2T
            } else if raw.eq_ignore_ascii_case("2d") {
                IFS_2D
            } else {
                0
            }
        }
        3 => {
            if raw.eq_ignore_ascii_case("10u") {
                IFS_10U
            } else if raw.eq_ignore_ascii_case("10v") {
                IFS_10V
            } else {
                0
            }
        }
        _ => 0,
    }
}

pub(crate) fn choose_noaa_fields_from_names<I, S>(names: I) -> Result<Vec<String>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut available = 0u16;
    for item in names {
        available |= noaa_field_bit(item.as_ref());
    }
    if (available & NOAA_REQ_MASK) != NOAA_REQ_MASK {
        let missing: Vec<&str> = NOAA_REQUIRED_FIELDS
            .iter()
            .filter_map(|&(name, bit)| ((available & bit) == 0).then_some(name))
            .collect();
        return Err(format!(
            "missing required pressure fields: {}",
            missing.join(", ")
        ));
    }
    let mut fields = Vec::with_capacity(7);
    for &(name, _) in &NOAA_REQUIRED_FIELDS {
        fields.push(name.to_string());
    }
    if (available & NOAA_RH) != 0 {
        fields.push("RH".to_string());
    } else if (available & NOAA_SPFH) != 0 {
        fields.push("SPFH".to_string());
    } else {
        return Err("missing required pressure fields: RH or SPFH".to_string());
    }

    if (available & NOAA_VVEL) != 0 {
        fields.push("VVEL".to_string());
    } else if (available & NOAA_DZDT) != 0 {
        fields.push("DZDT".to_string());
    }
    if (available & NOAA_ABSV) != 0 {
        fields.push("ABSV".to_string());
    }
    Ok(fields)
}

pub(crate) fn choose_ifs_fields_from_names<I, S>(names: I) -> Result<Vec<String>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut available = 0u16;
    for item in names {
        available |= ifs_field_bit(item.as_ref());
    }
    if (available & IFS_REQ_MASK) != IFS_REQ_MASK {
        let missing: Vec<&str> = IFS_REQUIRED_FIELDS
            .iter()
            .filter_map(|&(name, bit)| ((available & bit) == 0).then_some(name))
            .collect();
        return Err(format!(
            "missing required pressure fields: {}",
            missing.join(", ")
        ));
    }
    let mut fields = Vec::with_capacity(7);
    for &(name, _) in &IFS_REQUIRED_FIELDS {
        fields.push(name.to_string());
    }
    if (available & IFS_R) != 0 {
        fields.push("r".to_string());
    } else if (available & IFS_Q) != 0 {
        fields.push("q".to_string());
    } else {
        return Err("missing required pressure fields: r or q".to_string());
    }
    if (available & IFS_W) != 0 {
        fields.push("w".to_string());
    }
    if (available & IFS_VO) != 0 {
        fields.push("vo".to_string());
    }
    Ok(fields)
}

pub(crate) fn build_noaa_search_str(fields: &[String]) -> String {
    let names_cap: usize = fields.iter().map(|field| field.len() * 2 + 1).sum();
    let mut out = String::with_capacity(names_cap + NOAA_SURFACE_SEARCH.len() + 36);
    out.push_str("(?::(?:");
    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            out.push('|');
        }
        push_escaped_cased(&mut out, field, true);
    }
    out.push_str(r"):\d+(?:\.\d+)? mb:)|(?:");
    out.push_str(NOAA_SURFACE_SEARCH);
    out.push(')');
    out
}

pub(crate) fn build_ifs_search_str(fields: &[String]) -> String {
    let names_cap: usize = fields.iter().map(|field| field.len() * 2 + 1).sum();
    let mut out = String::with_capacity(names_cap + IFS_SURFACE_SEARCH.len() + 28);
    out.push_str("(?::(?:");
    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            out.push('|');
        }
        push_escaped_cased(&mut out, field, false);
    }
    out.push_str(r"):\d+:pl:)|(?:");
    out.push_str(IFS_SURFACE_SEARCH);
    out.push(')');
    out
}

pub(crate) fn supports_noaa_surface_merge_names<I, S>(names: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut available = 0u16;
    for item in names {
        available |= noaa_field_bit(item.as_ref());
    }
    let has_required = (available & (NOAA_REQ_MASK | NOAA_PRES)) == (NOAA_REQ_MASK | NOAA_PRES);
    let has_moisture = (available & (NOAA_DPT | NOAA_RH | NOAA_SPFH)) != 0;
    has_required && has_moisture
}

pub(crate) fn supports_ifs_surface_merge_names<I, S>(names: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut available = 0u16;
    for item in names {
        available |= ifs_field_bit(item.as_ref());
    }
    let needed = IFS_REQ_MASK | IFS_SURFACE_MASK;
    (available & needed) == needed
}

fn parse_py_i64(value: &Bound<'_, PyAny>, is_end: bool) -> Result<i64, TransportPlanError> {
    if value.is_none() {
        return Err(if is_end {
            TransportPlanError::MissingEnd
        } else {
            TransportPlanError::InvalidRange
        });
    }
    if value.is_instance_of::<PyBool>() {
        return Err(TransportPlanError::InvalidRange);
    }
    if let Ok(int_val) = value.extract::<i64>() {
        return Ok(int_val);
    }
    if let Ok(float_val) = value.extract::<f64>() {
        if float_val.is_nan() {
            return Err(if is_end {
                TransportPlanError::MissingEnd
            } else {
                TransportPlanError::InvalidRange
            });
        }
        if !float_val.is_finite() || float_val < (i64::MIN as f64) || float_val > (i64::MAX as f64)
        {
            return Err(TransportPlanError::InvalidRange);
        }
        return Ok(float_val as i64);
    }
    if let Ok(text) = value.extract::<String>() {
        return text
            .trim()
            .parse::<i64>()
            .map_err(|_| TransportPlanError::InvalidRange);
    }
    Err(TransportPlanError::InvalidRange)
}

fn push_coalesced_span(exact: &mut Vec<ByteSpan>, start: i64, end: i64) {
    let item = ByteSpan {
        start: start as u64,
        end: end as u64,
    };
    if let Some(last) = exact.last_mut() {
        if item.start <= last.end.saturating_add(1) {
            last.end = last.end.max(item.end);
            return;
        }
    }
    exact.push(item);
}

fn collapse_and_plan(
    rows: &mut [(i64, i64)],
    max_gap: i64,
    max_overhead_ratio: f64,
) -> Result<Vec<ByteSpan>, TransportPlanError> {
    if rows.is_empty() {
        return Err(TransportPlanError::EmptyRanges);
    }
    let mut prev_start = -1i64;
    let mut strictly_sorted_valid = true;
    for &(start, end) in rows.iter() {
        if start < 0 {
            return Err(TransportPlanError::InvalidRange);
        }
        if start <= prev_start || end < start {
            strictly_sorted_valid = false;
        }
        prev_start = start;
    }

    let mut exact: Vec<ByteSpan> = Vec::with_capacity(rows.len());
    if strictly_sorted_valid {
        for &(start, end) in rows.iter() {
            push_coalesced_span(&mut exact, start, end);
        }
    } else {
        // The caller owns the parsed rows. Put the maximum end first for
        // each start so shorter duplicates cannot invalidate the group.
        rows.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        let mut last_start: Option<i64> = None;
        for &(start, end) in rows.iter() {
            if last_start == Some(start) {
                continue;
            }
            last_start = Some(start);
            if end < start {
                return Err(TransportPlanError::InvalidRange);
            }
            push_coalesced_span(&mut exact, start, end);
        }
    }

    if exact.len() <= 1 || max_gap <= 0 {
        return Ok(exact);
    }

    let exact_bytes: u128 = exact.iter().map(|item| u128::from(item.size())).sum();
    let ratio = if max_overhead_ratio.is_finite() {
        max_overhead_ratio
    } else {
        0.0
    };
    let overhead_limit_f = (exact_bytes as f64) * ratio;
    let overhead_limit = if overhead_limit_f <= 0.0 || overhead_limit_f.is_nan() {
        0u128
    } else {
        overhead_limit_f as u128
    };
    if overhead_limit == 0 {
        return Ok(exact);
    }
    let max_gap_u128 = max_gap as u128;

    let mut overhead: u128 = 0;
    // dedup_by passes the removable item first and the retained span second.
    exact.dedup_by(|item, last| {
        let gap = u128::from(item.start - last.end - 1);
        if gap <= max_gap_u128 && overhead + gap <= overhead_limit {
            overhead += gap;
            last.end = item.end;
            true
        } else {
            false
        }
    });
    Ok(exact)
}

pub(crate) fn parallelize_spans(
    ranges: Vec<ByteSpan>,
    workers: usize,
    min_part_bytes: u64,
) -> Vec<ByteSpan> {
    if ranges.is_empty() {
        return Vec::new();
    }
    let mut plan = ranges;
    plan.sort();
    let target = workers.clamp(1, MAX_RANGE_WORKERS);
    let minimum = min_part_bytes.max(1);
    let split_threshold = minimum.saturating_mul(2);

    while plan.len() < target {
        let best = plan
            .iter()
            .enumerate()
            .filter(|(_, item)| item.size() >= split_threshold)
            .map(|(index, item)| (item.size(), index))
            .max();
        let Some((_, index)) = best else {
            break;
        };
        let item = plan[index];
        let left_size = item.size() / 2;
        let split_at = item.start + left_size - 1;
        plan[index] = ByteSpan {
            start: item.start,
            end: split_at,
        };
        plan.insert(
            index + 1,
            ByteSpan {
                start: split_at + 1,
                end: item.end,
            },
        );
    }
    plan
}

pub(crate) fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let (unit, remainder) = value.split_once(' ')?;
    let (span, total_raw) = remainder.split_once('/')?;
    let (start_raw, end_raw) = span.split_once('-')?;
    if !unit.eq_ignore_ascii_case("bytes") || total_raw == "*" {
        return None;
    }
    let start = start_raw.trim().parse::<i64>().ok()?;
    let end = end_raw.trim().parse::<i64>().ok()?;
    let total = total_raw.trim().parse::<i64>().ok()?;
    if start < 0 || end < start || total <= end {
        return None;
    }
    Some((start as u64, end as u64, total as u64))
}

pub(crate) fn valid_grib_path(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if meta.len() < 8 {
        return false;
    }
    let mut head = [0u8; 4];
    if file.read_exact(&mut head).is_err() || &head != b"GRIB" {
        return false;
    }
    if file.seek(SeekFrom::End(-4)).is_err() {
        return false;
    }
    let mut tail = [0u8; 4];
    file.read_exact(&mut tail).is_ok() && &tail == b"7777"
}

#[pyfunction]
fn choose_noaa_fields<'py>(
    py: Python<'py>,
    values: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let names = collect_strings(values)?;
    let fields = choose_noaa_fields_from_names(names).map_err(PyValueError::new_err)?;
    PyTuple::new(py, fields)
}

#[pyfunction]
fn choose_ifs_fields<'py>(
    py: Python<'py>,
    values: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let names = collect_strings(values)?;
    let fields = choose_ifs_fields_from_names(names).map_err(PyValueError::new_err)?;
    PyTuple::new(py, fields)
}

#[pyfunction]
fn build_noaa_search(fields: &Bound<'_, PyAny>) -> PyResult<String> {
    let names = collect_strings(fields)?;
    Ok(build_noaa_search_str(&names))
}

#[pyfunction]
fn build_ifs_search(fields: &Bound<'_, PyAny>) -> PyResult<String> {
    let names = collect_strings(fields)?;
    Ok(build_ifs_search_str(&names))
}

#[pyfunction]
fn supports_noaa_surface_merge(fields: &Bound<'_, PyAny>) -> PyResult<bool> {
    let names = collect_optional_strings(fields)?;
    Ok(supports_noaa_surface_merge_names(names))
}

#[pyfunction]
fn supports_ifs_surface_merge(fields: &Bound<'_, PyAny>) -> PyResult<bool> {
    let names = collect_optional_strings(fields)?;
    Ok(supports_ifs_surface_merge_names(names))
}

#[pyfunction]
#[pyo3(signature = (rows, max_gap = None, max_overhead_ratio = 0.25))]
fn plan_model_ranges(
    py: Python<'_>,
    rows: &Bound<'_, PyAny>,
    max_gap: Option<&Bound<'_, PyAny>>,
    max_overhead_ratio: f64,
) -> PyResult<Vec<(u64, u64)>> {
    let max_gap_val = match max_gap {
        None => 2 * 1024 * 1024,
        Some(obj) if obj.is_none() => 2 * 1024 * 1024,
        Some(obj) => {
            if obj.is_instance_of::<PyBool>() {
                return Err(PyValueError::new_err("max_gap must be an integer"));
            }
            obj.extract::<i64>()?
        }
    };
    let mut parsed_rows = Vec::new();
    for entry in rows.try_iter()? {
        let entry = entry?;
        let mut iter = entry
            .try_iter()
            .map_err(|_| transport_error(py, TransportPlanError::InvalidRange))?;
        let first = iter
            .next()
            .transpose()
            .map_err(|_| transport_error(py, TransportPlanError::InvalidRange))?
            .ok_or_else(|| transport_error(py, TransportPlanError::InvalidRange))?;
        let second = iter
            .next()
            .transpose()
            .map_err(|_| transport_error(py, TransportPlanError::InvalidRange))?
            .ok_or_else(|| transport_error(py, TransportPlanError::InvalidRange))?;
        if iter.next().is_some() {
            return Err(transport_error(py, TransportPlanError::InvalidRange));
        }
        let end = parse_py_i64(&second, true).map_err(|err| transport_error(py, err))?;
        let start = parse_py_i64(&first, false).map_err(|err| transport_error(py, err))?;
        parsed_rows.push((start, end));
    }

    let planned = collapse_and_plan(&mut parsed_rows, max_gap_val, max_overhead_ratio)
        .map_err(|err| transport_error(py, err))?;
    Ok(planned.into_iter().map(|s| (s.start, s.end)).collect())
}

#[pyfunction]
#[pyo3(signature = (ranges, workers = None, min_part_bytes = None))]
fn parallelize_model_range_plan(
    py: Python<'_>,
    ranges: &Bound<'_, PyAny>,
    workers: Option<&Bound<'_, PyAny>>,
    min_part_bytes: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<(u64, u64)>> {
    let worker_count = match workers {
        None => 1usize,
        Some(obj) if obj.is_none() => 1usize,
        Some(obj) => {
            if obj.is_instance_of::<PyBool>() {
                return Err(PyValueError::new_err(
                    "workers and min_part_bytes must be integers",
                ));
            }
            obj.extract::<isize>()?.max(1) as usize
        }
    };
    let minimum = match min_part_bytes {
        None => (2 * 1024 * 1024) as u64,
        Some(obj) if obj.is_none() => (2 * 1024 * 1024) as u64,
        Some(obj) => {
            if obj.is_instance_of::<PyBool>() {
                return Err(PyValueError::new_err(
                    "workers and min_part_bytes must be integers",
                ));
            }
            obj.extract::<i64>()?.max(1) as u64
        }
    };

    let mut spans = Vec::new();
    for entry in ranges.try_iter()? {
        let entry = entry?;
        let (first, second) = if let (Ok(start_attr), Ok(end_attr)) =
            (entry.getattr("start"), entry.getattr("end"))
        {
            (start_attr, end_attr)
        } else {
            let mut iter = entry
                .try_iter()
                .map_err(|_| transport_error(py, TransportPlanError::InvalidRange))?;
            let first = iter
                .next()
                .transpose()
                .map_err(|_| transport_error(py, TransportPlanError::InvalidRange))?
                .ok_or_else(|| transport_error(py, TransportPlanError::InvalidRange))?;
            let second = iter
                .next()
                .transpose()
                .map_err(|_| transport_error(py, TransportPlanError::InvalidRange))?
                .ok_or_else(|| transport_error(py, TransportPlanError::InvalidRange))?;
            if iter.next().is_some() {
                return Err(transport_error(py, TransportPlanError::InvalidRange));
            }
            (first, second)
        };
        let end = parse_py_i64(&second, true).map_err(|err| transport_error(py, err))?;
        let start = parse_py_i64(&first, false).map_err(|err| transport_error(py, err))?;
        if start < 0 || end < start {
            return Err(transport_error(py, TransportPlanError::InvalidRange));
        }
        spans.push(ByteSpan {
            start: start as u64,
            end: end as u64,
        });
    }

    Ok(parallelize_spans(spans, worker_count, minimum)
        .into_iter()
        .map(|s| (s.start, s.end))
        .collect())
}

#[pyfunction]
fn parse_content_range_details(value: &Bound<'_, PyAny>) -> Option<(u64, u64, u64)> {
    let text = value.extract::<String>().ok()?;
    parse_content_range(&text)
}

#[pyfunction]
fn valid_grib_file(path: PathBuf) -> bool {
    valid_grib_path(&path)
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(choose_noaa_fields, module)?)?;
    module.add_function(wrap_pyfunction!(choose_ifs_fields, module)?)?;
    module.add_function(wrap_pyfunction!(build_noaa_search, module)?)?;
    module.add_function(wrap_pyfunction!(build_ifs_search, module)?)?;
    module.add_function(wrap_pyfunction!(supports_noaa_surface_merge, module)?)?;
    module.add_function(wrap_pyfunction!(supports_ifs_surface_merge, module)?)?;
    module.add_function(wrap_pyfunction!(plan_model_ranges, module)?)?;
    module.add_function(wrap_pyfunction!(parallelize_model_range_plan, module)?)?;
    module.add_function(wrap_pyfunction!(parse_content_range_details, module)?)?;
    module.add_function(wrap_pyfunction!(valid_grib_file, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn noaa_and_ifs_field_selection() {
        let noaa =
            choose_noaa_fields_from_names(["hgt", "tmp", "ugrd", "vgrd", "spfh", "dzdt", "absv"])
                .expect("valid noaa fields");
        assert_eq!(
            noaa,
            vec!["HGT", "TMP", "UGRD", "VGRD", "SPFH", "DZDT", "ABSV"]
        );
        let ifs = choose_ifs_fields_from_names(["GH", "T", "U", "V", "R", "W"]).expect("valid ifs");
        assert_eq!(ifs, vec!["gh", "t", "u", "v", "r", "w"]);
        assert!(choose_noaa_fields_from_names(["HGT", "TMP", "UGRD"]).is_err());
    }

    #[test]
    fn range_budget_is_cumulative_across_merges_and_rejected_gaps() {
        // Five ten-byte spans allow five extra bytes in total. Skip the
        // four-byte gap, then spend the remaining byte on the last gap.
        let mut rows = [(0, 9), (12, 21), (24, 33), (38, 47), (49, 58)];
        let expected = [
            ByteSpan { start: 0, end: 33 },
            ByteSpan { start: 38, end: 58 },
        ];
        assert_eq!(collapse_and_plan(&mut rows, 5, 0.1).unwrap(), expected);
        rows.reverse();
        assert_eq!(collapse_and_plan(&mut rows, 5, 0.1).unwrap(), expected);
    }

    #[test]
    fn range_collapsing_handles_duplicate_starts_and_budgets() {
        let merged = collapse_and_plan(
            &mut [(100, 99), (100, 199), (200, 299), (400, 499)],
            128,
            0.5,
        )
        .expect("valid collapsed plan");
        assert_eq!(
            merged,
            vec![ByteSpan {
                start: 100,
                end: 499
            }]
        );

        let split = parallelize_spans(vec![ByteSpan { start: 0, end: 99 }], 4, 25);
        assert_eq!(
            split,
            vec![
                ByteSpan { start: 0, end: 24 },
                ByteSpan { start: 25, end: 49 },
                ByteSpan { start: 50, end: 74 },
                ByteSpan { start: 75, end: 99 },
            ]
        );
    }

    #[test]
    fn content_range_and_valid_grib_checks() {
        assert_eq!(parse_content_range("BYTES 0-0/4096"), Some((0, 0, 4096)));
        assert_eq!(parse_content_range("bytes 0-99/*"), None);
        assert_eq!(parse_content_range("bytes 5-2/100"), None);
        assert_eq!(parse_content_range("bytes 0-100/100"), None);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("sharpmod_grib_check_{nanos}.grib2"));
        {
            let mut file = File::create(&path).expect("create temp");
            file.write_all(b"GRIB\x00\x007777").expect("write");
        }
        assert!(valid_grib_path(&path));
        std::fs::write(&path, b"BAD0\x00\x007777").expect("overwrite");
        assert!(!valid_grib_path(&path));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn field_selection_search_and_collapse_cover_unicode_and_unsorted_edges() {
        let noaa = choose_noaa_fields_from_names([
            "hgt",
            "tmp",
            "ugrd",
            "vgrd",
            "\u{017f}pfh",
            "ab\u{017f}v",
            "pre\u{017f}",
        ])
        .expect("Unicode long-s folds to SPFH and ABSV");
        assert_eq!(noaa, vec!["HGT", "TMP", "UGRD", "VGRD", "SPFH", "ABSV"]);
        assert!(supports_noaa_surface_merge_names([
            "hgt",
            "tmp",
            "ugrd",
            "vgrd",
            "\u{017f}pfh",
            "pre\u{017f}",
        ]));
        assert!(choose_ifs_fields_from_names(["gh", "t", "u", "v"]).is_err());
        assert_eq!(
            choose_ifs_fields_from_names(["t", "r"]).unwrap_err(),
            "missing required pressure fields: gh, u, v"
        );
        assert!(supports_ifs_surface_merge_names([
            "GH", "T", "U", "V", "Z", "SP", "2T", "2D", "10U", "10V"
        ]));
        assert!(!supports_ifs_surface_merge_names([
            "GH", "T", "U", "V", "Z", "SP", "2T", "2D", "10U"
        ]));

        assert_eq!(
            build_noaa_search_str(&[]),
            format!(r"(?::(?:):\d+(?:\.\d+)? mb:)|(?:{NOAA_SURFACE_SEARCH})")
        );
        let escaped = build_ifs_search_str(&["A.B[0]+(C)?*".to_string()]);
        assert!(escaped.starts_with(r"(?::(?:a\.b\[0\]\+\(c\)\?\*):\d+:pl:)|(?:"));
        let greek = build_ifs_search_str(&["\u{039f}\u{03a3}".to_string()]);
        assert!(greek.starts_with("(?::(?:\u{03bf}\u{03c2}):\\d+:pl:)|(?:"));

        assert_eq!(
            collapse_and_plan(&mut [], 128, 0.5),
            Err(TransportPlanError::EmptyRanges)
        );
        assert_eq!(
            collapse_and_plan(&mut [(100, 99)], 128, 0.5),
            Err(TransportPlanError::InvalidRange)
        );
        assert_eq!(
            collapse_and_plan(&mut [(10, 20), (-1, 5)], 128, 0.5),
            Err(TransportPlanError::InvalidRange)
        );
        assert_eq!(
            collapse_and_plan(&mut [(205, 250), (100, 99), (100, 199)], 0, 0.5).unwrap(),
            vec![
                ByteSpan {
                    start: 100,
                    end: 199
                },
                ByteSpan {
                    start: 205,
                    end: 250
                },
            ]
        );
        assert_eq!(
            collapse_and_plan(&mut [(100, 150), (200, 250)], 128, 0.0).unwrap(),
            vec![
                ByteSpan {
                    start: 100,
                    end: 150
                },
                ByteSpan {
                    start: 200,
                    end: 250
                },
            ]
        );
    }
}
