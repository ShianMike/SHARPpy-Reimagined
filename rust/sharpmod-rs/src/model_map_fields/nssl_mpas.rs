//! NSSL MPAS archive maps using the shared HRRR product and overlay definitions.

use crate::{
    bridge_protocol_rules::bridge_format_iso_utc,
    grib::nssl_mpas_grid,
    model_http_bindings::{cancelled, field_error},
    nssl_mpas_archive as archive,
};
use numpy::IntoPyArray;
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use sharpmod_weather::model_http::{Error, ModelClient};
use std::{path::Path, time::Duration};
use time::{OffsetDateTime, UtcOffset};

#[derive(Clone, Copy)]
struct Schedule {
    key: &'static str,
    label: &'static str,
    cycles: &'static [u8],
    limit: u32,
}

const MODELS: [Schedule; 2] = [
    Schedule {
        key: "nssl-mpas-htpo",
        label: "NSSL MPAS-HTPO",
        cycles: &[0, 6, 12, 18],
        limit: 48,
    },
    Schedule {
        key: "nssl-mpas-rn",
        label: "NSSL MPAS-RN",
        cycles: &[0, 12],
        limit: 84,
    },
];

const NOTES: &str = "Maps only. NOAA posts these runs to the NSSL archive after the forecasts finish, several hours after initialization.";

impl Schedule {
    fn limits(self) -> [u32; 24] {
        let mut out = [0u32; 24];
        for &cycle in self.cycles {
            if usize::from(cycle) < 24 {
                out[usize::from(cycle)] = self.limit;
            }
        }
        out
    }
}

fn schedule(model: &str) -> Option<Schedule> {
    MODELS.into_iter().find(|entry| entry.key == model)
}

pub(crate) fn catalogue(py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
    let templates = PyModule::import(py, "sharpmod.providers.hrrr_products")?
        .call_method1(pyo3::intern!(py, "available_products"), ("hrrr",))?;
    let replace = PyModule::import(py, "dataclasses")?.getattr(pyo3::intern!(py, "replace"))?;
    let key_attr = pyo3::intern!(py, "key");
    let max_hours_attr = pyo3::intern!(py, "max_hours");
    let all_fields_attr = pyo3::intern!(py, "all_fields");
    let name_attr = pyo3::intern!(py, "name");
    let caveat_attr = pyo3::intern!(py, "caveat");
    let mut products = Vec::new();
    for template in templates.try_iter()? {
        let template = template?;
        let key_obj = template.getattr(key_attr)?;
        let key: &str = key_obj.extract()?;
        if matches!(key, "uh-0-3km-run" | "uh-2-5km-run" | "uh-2-5km-3h") {
            // Each archive member is a large compressed file. Limit recipes
            // to a single member and use the published APCP run total.
            continue;
        }
        let mut minimum = template.getattr(max_hours_attr)?.extract::<u32>()?;
        let mut supported = true;
        for field in template.getattr(all_fields_attr)?.try_iter()? {
            let field = field?;
            let name = field.getattr(name_attr)?;
            let Some(record) = nssl_mpas_grid::record(name.extract()?) else {
                supported = false;
                break;
            };
            minimum = minimum.max(record.minimum_hour);
        }
        if supported {
            let updates = PyDict::new(py);
            updates.set_item(max_hours_attr, minimum)?;
            let caveat_obj = template.getattr(caveat_attr)?;
            let caveat: &str = caveat_obj.extract()?;
            updates.set_item(caveat_attr, caveat.replace("HRRR", "NSSL MPAS"))?;
            products.push(replace.call((template,), Some(&updates))?.unbind());
        }
    }
    Ok(products)
}

pub(super) fn download_nssl_mpas_map_fields(
    py: Python<'_>,
    product: &Bound<'_, PyAny>,
    run: OffsetDateTime,
    hour: u32,
    timeout: f64,
    should_cancel: Option<Py<PyAny>>,
    model: &str,
) -> PyResult<Py<PyDict>> {
    // The shared setting is normally a per-read budget. MPAS also needs time
    // to find the TAR member and transfer a complete compressed forecast hour.
    let timeout = Duration::try_from_secs_f64(timeout)
        .map_err(|error| field_error(py, Error::Invalid(error.to_string())))?
        .max(Duration::from_secs(90));
    let records = product
        .getattr("all_fields")?
        .try_iter()?
        .map(|field| {
            let name: String = field?.getattr("name")?.extract()?;
            let record = nssl_mpas_grid::record(&name)
                .filter(|record| hour >= record.minimum_hour)
                .ok_or_else(|| field_error(py, Error::Unavailable(404)))?;
            Ok((name, record))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let library: String = PyModule::import(py, "sharpmod.backends.rust_backend")?
        .getattr("_eccodes_library_path")?
        .call0()?
        .extract()?;
    let stop = || cancelled(should_cancel.as_ref());
    let payload = py
        .detach(|| archive::hour_grib(model, run, hour, timeout, &stop))
        .map_err(|error| field_error(py, error))?;
    let eccodes_guard = crate::grib::PyEccodesGuard::acquire(py)?;
    let data = py
        .detach(|| nssl_mpas_grid::decode(Path::new(&library), &payload, &records, hour, &stop))
        .map_err(|error| field_error(py, error))?;
    drop(eccodes_guard);
    if data.len() != records.len() {
        return Err(field_error(py, Error::Unavailable(404)));
    }
    let output = PyDict::new(py);
    for (name, field) in data {
        output.set_item(name, field.into_pyarray(py))?;
    }
    Ok(output.unbind())
}

#[pyfunction]
pub(super) fn nssl_mpas_cycle_limits(model: &str) -> Vec<u32> {
    schedule(model)
        .map(|entry| entry.limits().to_vec())
        .unwrap_or_default()
}

#[pyfunction]
fn nssl_mpas_archive_url(py: Python<'_>, model: &str, run: OffsetDateTime) -> PyResult<String> {
    archive::archive_url(model, run).ok_or_else(|| field_error(py, Error::Unavailable(404)))
}

fn published_archive(
    runtime: &tokio::runtime::Runtime,
    model: &str,
    run: OffsetDateTime,
    timeout: f64,
) -> Result<(), Error> {
    let url = archive::archive_url(model, run).ok_or(Error::Unavailable(404))?;
    runtime
        .block_on(ModelClient::shared().identity(&url, timeout, || Ok(false)))
        .map(|_| ())
        .map_err(|error| match error {
            Error::Http(410) => Error::Unavailable(410),
            error => error,
        })
}

#[pyfunction]
fn nssl_mpas_model_status(
    py: Python<'_>,
    model: &str,
    run: OffsetDateTime,
    hour: u32,
    now: OffsetDateTime,
) -> PyResult<Py<PyDict>> {
    let runtime = crate::weather::runtime()?;
    let run = run.to_offset(UtcOffset::UTC);
    let check = if schedule(model)
        .is_some_and(|entry| entry.cycles.contains(&run.hour()) && hour <= entry.limit)
    {
        py.detach(|| published_archive(runtime, model, run, 2.0))
    } else {
        Err(Error::Unavailable(404))
    };
    let (state, message) = match check {
        Ok(()) => (
            "available",
            "NOAA forecast archive found. The requested hour is checked when downloaded.",
        ),
        Err(Error::Unavailable(_)) => (
            "unavailable",
            "The NOAA forecast archive is unavailable for this selection.",
        ),
        Err(_) => (
            "unknown",
            "NOAA forecast archive availability could not be confirmed.",
        ),
    };
    let row = PyDict::new(py);
    row.set_item("model", model)?;
    row.set_item("provider", "NOAA/NSSL THREDDS")?;
    row.set_item("run_time", bridge_format_iso_utc(run.unix_timestamp())?)?;
    row.set_item("forecast_hour", hour)?;
    row.set_item("state", state)?;
    row.set_item("message", message)?;
    row.set_item("checked_at", bridge_format_iso_utc(now.unix_timestamp())?)?;
    Ok(row.unbind())
}

// The catalogue can still list a missing archive. Probe at most one older run.
fn published_runs(
    mut runs: Vec<OffsetDateTime>,
    mut check: impl FnMut(OffsetDateTime) -> Result<(), Error>,
) -> Option<Vec<OffsetDateTime>> {
    for _ in 0..2 {
        match check(*runs.first()?) {
            Ok(()) => return Some(runs),
            Err(Error::Unavailable(404 | 410)) => {
                runs.remove(0);
            }
            Err(_) => return None,
        }
    }
    None
}

#[pyfunction]
fn nssl_mpas_forecast_models(
    py: Python<'_>,
    now: OffsetDateTime,
    bounds: &Bound<'_, PyDict>,
    outline: &Bound<'_, PyAny>,
    count: usize,
) -> PyResult<Vec<Py<PyDict>>> {
    let runtime = crate::weather::runtime()?;
    let ready = py.detach(|| {
        let mut ready = Vec::new();
        for model in MODELS {
            let Ok(runs) = archive::recent_runs(model.key, now, Duration::from_secs(8)) else {
                break; // Both models share the same catalogue.
            };
            if let Some(runs) =
                published_runs(runs, |run| published_archive(runtime, model.key, run, 3.0))
            {
                ready.push((model, runs));
            }
        }
        ready
    });
    ready
        .into_iter()
        .map(|(model, runs)| {
            let runs = runs
                .into_iter()
                .take(count.max(1))
                .map(|run| bridge_format_iso_utc(run.unix_timestamp()))
                .collect::<PyResult<Vec<_>>>()?;
            let row = PyDict::new(py);
            row.set_item(pyo3::intern!(py, "key"), model.key)?;
            row.set_item(pyo3::intern!(py, "label"), model.label)?;
            row.set_item(pyo3::intern!(py, "soundings_available"), false)?;
            row.set_item(pyo3::intern!(py, "domain"), "CONUS")?;
            row.set_item(pyo3::intern!(py, "bounds"), bounds)?;
            row.set_item(pyo3::intern!(py, "outline"), outline)?;
            row.set_item(
                pyo3::intern!(py, "cycles"),
                PyList::new(py, model.cycles.iter().copied())?,
            )?;
            row.set_item(
                pyo3::intern!(py, "forecast_hours"),
                PyList::new(py, 0..=model.limit)?,
            )?;
            row.set_item(
                pyo3::intern!(py, "max_forecast_hours"),
                PyList::new(py, model.limits())?,
            )?;
            row.set_item(pyo3::intern!(py, "default_forecast_hour"), 1)?;
            row.set_item(pyo3::intern!(py, "grid_spacing_km"), 3.0)?;
            row.set_item(pyo3::intern!(py, "notes"), NOTES)?;
            row.set_item(pyo3::intern!(py, "members"), PyList::empty(py))?;
            row.set_item(pyo3::intern!(py, "suggested_run"), &runs[0])?;
            row.set_item(pyo3::intern!(py, "recent_runs"), runs)?;
            Ok(row.unbind())
        })
        .collect()
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(nssl_mpas_cycle_limits, module)?)?;
    module.add_function(wrap_pyfunction!(nssl_mpas_archive_url, module)?)?;
    module.add_function(wrap_pyfunction!(nssl_mpas_model_status, module)?)?;
    module.add_function(wrap_pyfunction!(nssl_mpas_forecast_models, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_converts_fractional_check_times_to_whole_utc_seconds() {
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let run = OffsetDateTime::UNIX_EPOCH;
            let now = (run + time::Duration::microseconds(1_987_654))
                .to_offset(UtcOffset::from_hms(8, 0, 0).unwrap());
            for model in MODELS {
                // An unpublished hour exercises the real status response without HTTP.
                let row = nssl_mpas_model_status(py, model.key, run, model.limit + 1, now)?;
                let row = row.bind(py);
                assert_eq!(
                    row.get_item("checked_at")?.unwrap().extract::<String>()?,
                    "1970-01-01T00:00:01Z"
                );
                assert_eq!(
                    row.get_item("run_time")?.unwrap().extract::<String>()?,
                    "1970-01-01T00:00:00Z"
                );
            }
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn catalogue_skips_missing_and_gone_archives_without_advertising_them() {
        let newest = OffsetDateTime::UNIX_EPOCH;
        let previous = newest - time::Duration::hours(12);
        let older = previous - time::Duration::hours(12);
        for status in [404, 410] {
            let mut checked = Vec::new();
            let ready = published_runs(vec![newest, previous, older], |run| {
                checked.push(run);
                if run == newest {
                    Err(Error::Unavailable(status))
                } else {
                    Ok(())
                }
            });
            assert_eq!(ready, Some(vec![previous, older]), "HTTP {status}");
            assert_eq!(checked, [newest, previous]);
        }
    }

    #[test]
    fn catalogue_limits_probes_and_stops_on_access_or_transport_errors() {
        let runs = vec![OffsetDateTime::UNIX_EPOCH; 3];
        for (error, expected) in [
            (Error::Unavailable(410), 2),
            (Error::Unavailable(403), 1),
            (Error::Offline("timeout".into()), 1),
        ] {
            let mut calls = 0;
            assert!(published_runs(runs.clone(), |_| {
                calls += 1;
                Err(error.clone())
            })
            .is_none());
            assert_eq!(calls, expected);
        }
    }
}
