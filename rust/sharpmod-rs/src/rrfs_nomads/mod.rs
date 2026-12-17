mod idx;
mod provenance;
#[cfg(test)]
mod tests;

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyInt, PyString};
use std::fmt::Write as _;
use std::sync::Mutex;

const NOMADS_ROOT: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com/rrfs";
const RELEASE_PATHS: [&str; 3] = ["prod", "para", "v1.0"];

static RELEASE_CACHE: Mutex<Option<String>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RrfsDomainSpec {
    pub(crate) name: &'static str,
    pub(crate) tag: &'static str,
    pub(crate) resolution: &'static str,
    pub(crate) label: &'static str,
}

const DOMAINS: [(&str, RrfsDomainSpec); 5] = [
    (
        "conus",
        RrfsDomainSpec {
            name: "conus",
            tag: "conus",
            resolution: "3km",
            label: "3-km CONUS",
        },
    ),
    (
        "alaska",
        RrfsDomainSpec {
            name: "alaska",
            tag: "ak",
            resolution: "3km",
            label: "3-km Alaska",
        },
    ),
    (
        "hawaii",
        RrfsDomainSpec {
            name: "hawaii",
            tag: "hi",
            resolution: "2p5km",
            label: "2.5-km Hawaii",
        },
    ),
    (
        "puerto rico",
        RrfsDomainSpec {
            name: "puerto rico",
            tag: "pr",
            resolution: "2p5km",
            label: "2.5-km Puerto Rico",
        },
    ),
    (
        "north america",
        RrfsDomainSpec {
            name: "north america",
            tag: "na",
            resolution: "13km",
            label: "13-km North America",
        },
    ),
];

pub(crate) fn rrfs_unavailable(py: Python<'_>, message: impl Into<String>) -> PyErr {
    let msg = message.into();
    py.import("sharpmod.providers.rrfs_nomads")
        .and_then(|module| module.getattr("RrfsUnavailable"))
        .and_then(|cls| cls.call1((msg.as_str(),)))
        .map(PyErr::from_value)
        .unwrap_or_else(|_| PyRuntimeError::new_err(msg))
}

pub(crate) fn lookup_domain(raw: &str) -> Option<RrfsDomainSpec> {
    if raw.is_ascii() {
        let mut buf = [0u8; 32];
        let mut len = 0usize;
        let mut prev_space = true;
        for &b in raw.as_bytes() {
            if b.is_ascii_whitespace() || b == 0x0B || b == b'_' || b == b'-' {
                if !prev_space {
                    if len >= buf.len() {
                        return None;
                    }
                    buf[len] = b' ';
                    len += 1;
                    prev_space = true;
                }
            } else {
                if len >= buf.len() {
                    return None;
                }
                buf[len] = b.to_ascii_lowercase();
                len += 1;
                prev_space = false;
            }
        }
        while len > 0 && buf[len - 1] == b' ' {
            len -= 1;
        }
        let key_str = std::str::from_utf8(&buf[..len]).expect("ASCII domain key");
        return DOMAINS
            .iter()
            .find_map(|(key, spec)| (*key == key_str).then_some(*spec));
    }
    let normalized = raw
        .trim()
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || c == '_' || c == '-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    DOMAINS
        .iter()
        .find_map(|(key, spec)| (*key == normalized).then_some(*spec))
}

fn domain_from_py(domain: &Bound<'_, PyAny>) -> PyResult<(String, String)> {
    let py = domain.py();
    if let (Ok(tag), Ok(resolution)) = (
        domain.getattr(pyo3::intern!(py, "tag")),
        domain.getattr(pyo3::intern!(py, "resolution")),
    ) {
        return Ok((tag.extract::<String>()?, resolution.extract::<String>()?));
    }
    if !domain.is_none() {
        if let Ok(text) = domain.cast::<PyString>() {
            if let Some(spec) = lookup_domain(text.to_str()?) {
                return Ok((spec.tag.to_string(), spec.resolution.to_string()));
            }
        } else {
            let text_obj = domain.str()?;
            if let Some(spec) = lookup_domain(text_obj.to_str()?) {
                return Ok((spec.tag.to_string(), spec.resolution.to_string()));
            }
        }
    }
    let repr = domain.repr()?;
    let repr = repr.to_str()?;
    Err(PyValueError::new_err(format!(
        "unknown RRFS domain: {repr}"
    )))
}

pub(crate) fn release_candidates_list() -> Vec<String> {
    let guard = RELEASE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match &*guard {
        None => RELEASE_PATHS.iter().map(|s| (*s).to_string()).collect(),
        Some(cached) => {
            let mut out = Vec::with_capacity(RELEASE_PATHS.len() + 1);
            out.push(cached.clone());
            for item in RELEASE_PATHS {
                if item != cached {
                    out.push(item.to_string());
                }
            }
            out
        }
    }
}

pub(crate) fn remember_release_value(release: String) -> bool {
    let mut guard = RELEASE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.as_deref() == Some(release.as_str()) {
        return false;
    }
    *guard = Some(release);
    true
}

pub(crate) fn forget_release_value() {
    let mut guard = RELEASE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}

#[pyfunction]
fn rrfs_domain_for(
    name: &Bound<'_, PyAny>,
) -> PyResult<(&'static str, &'static str, &'static str, &'static str)> {
    if !name.is_none() {
        if let Ok(text) = name.cast::<PyString>() {
            if let Some(spec) = lookup_domain(text.to_str()?) {
                return Ok((spec.name, spec.tag, spec.resolution, spec.label));
            }
        } else {
            let text_obj = name.str()?;
            if let Some(spec) = lookup_domain(text_obj.to_str()?) {
                return Ok((spec.name, spec.tag, spec.resolution, spec.label));
            }
        }
    }
    let repr = name.repr()?;
    let repr = repr.to_str()?;
    Err(PyValueError::new_err(format!(
        "unknown RRFS domain: {repr}"
    )))
}

#[pyfunction]
#[pyo3(signature = (release, run_dt, fxx, product, domain, member = None))]
fn rrfs_build_url(
    release: &str,
    run_dt: &Bound<'_, PyAny>,
    fxx: &Bound<'_, PyAny>,
    product: &str,
    domain: &Bound<'_, PyAny>,
    member: Option<&Bound<'_, PyAny>>,
) -> PyResult<String> {
    let py = run_dt.py();
    let (tag, resolution) = domain_from_py(domain)?;
    let year: i32 = run_dt.getattr(pyo3::intern!(py, "year"))?.extract()?;
    let month: u32 = run_dt.getattr(pyo3::intern!(py, "month"))?.extract()?;
    let day: u32 = run_dt.getattr(pyo3::intern!(py, "day"))?.extract()?;
    let hour: u32 = run_dt.getattr(pyo3::intern!(py, "hour"))?.extract()?;

    if fxx.is_instance_of::<PyBool>() {
        return Err(PyValueError::new_err("fxx must be an integer"));
    }
    let fxx_val: i64 = if let Ok(v) = fxx.extract::<i64>() {
        v
    } else if let Some(text) = fxx.cast::<PyString>().ok().and_then(|s| s.to_str().ok()) {
        text.trim()
            .parse::<i64>()
            .map_err(|_| PyValueError::new_err("fxx must be an integer"))?
    } else {
        return Err(PyValueError::new_err("fxx must be an integer"));
    };

    let member_num = if let Some(member_obj) = member.filter(|m| !m.is_none()) {
        if !member_obj.is_exact_instance_of::<PyInt>() {
            return Err(PyValueError::new_err(
                "REFS member must be an integer from 1 to 5",
            ));
        }
        let m: i64 = member_obj.extract()?;
        if !(1..=5).contains(&m) {
            return Err(PyValueError::new_err(
                "REFS member must be an integer from 1 to 5",
            ));
        }
        Some(m)
    } else {
        None
    };

    let mut url = String::with_capacity(144);
    if let Some(m) = member_num {
        let _ = write!(
            url,
            "{NOMADS_ROOT}/{release}/rrfsens.{year:04}{month:02}{day:02}/{hour:02}/m{m:03}/rrfs.t{hour:02}z.m{m:03}.{product}nomads.{resolution}.f{fxx_val:03}.{tag}.grib2"
        );
    } else {
        let _ = write!(
            url,
            "{NOMADS_ROOT}/{release}/rrfs.{year:04}{month:02}{day:02}/{hour:02}/rrfs.t{hour:02}z.{product}.{resolution}.f{fxx_val:03}.{tag}.grib2"
        );
    }
    Ok(url)
}

#[pyfunction]
fn rrfs_release_candidates() -> Vec<String> {
    release_candidates_list()
}

#[pyfunction]
fn rrfs_remember_release(release: &Bound<'_, PyAny>) -> PyResult<bool> {
    let text = if release.is_none() {
        return Err(PyValueError::new_err("release must not be None"));
    } else {
        release.str()?.to_str()?.to_owned()
    };
    Ok(remember_release_value(text))
}

#[pyfunction]
fn rrfs_forget_release() {
    forget_release_value();
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(rrfs_domain_for, module)?)?;
    module.add_function(wrap_pyfunction!(rrfs_build_url, module)?)?;
    module.add_function(wrap_pyfunction!(rrfs_release_candidates, module)?)?;
    module.add_function(wrap_pyfunction!(rrfs_remember_release, module)?)?;
    module.add_function(wrap_pyfunction!(rrfs_forget_release, module)?)?;
    module.add_function(wrap_pyfunction!(idx::rrfs_parse_idx, module)?)?;
    module.add_function(wrap_pyfunction!(idx::rrfs_select_records, module)?)?;
    module.add_function(wrap_pyfunction!(idx::rrfs_pressure_field_plan, module)?)?;
    module.add_function(wrap_pyfunction!(provenance::rrfs_write_provenance, module)?)?;
    module.add_function(wrap_pyfunction!(provenance::rrfs_read_provenance, module)?)?;
    Ok(())
}

#[cfg(test)]
mod domain_tests {
    use super::*;

    #[test]
    fn lookup_domain_handles_ascii_separators_unicode_and_overlong_keys() {
        assert_eq!(lookup_domain("north-america").unwrap().tag, "na");
        assert_eq!(lookup_domain("  __Puerto__Rico__ ").unwrap().tag, "pr");
        assert_eq!(lookup_domain("puerto\x0Brico").unwrap().tag, "pr");
        assert_eq!(lookup_domain("ALAS\u{212A}A").unwrap().tag, "ak");
        assert!(lookup_domain("very-long-invalid-domain-name-that-exceeds-stack-buf").is_none());
        assert!(lookup_domain("unknown").is_none());
    }
}
