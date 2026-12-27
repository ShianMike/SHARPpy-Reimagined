//! Native discovery for forecast sounding subsets. SHARPpy owns range
//! transport, download progress, model-hour leases and point decoding.

mod inventory;
mod payload;
mod sources;
#[cfg(test)]
mod tests;

use crate::model_http_bindings::{cancelled as is_cancelled, field_error};
use chrono::{DateTime, Utc};
use oxidize_nwp::{Inventory, Source};
use pyo3::{
    exceptions::{PyRuntimeError, PyTimeoutError, PyValueError},
    prelude::*,
    types::PyDict,
};
use sharpmod_weather::model_http::Error;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// Standalone downloads share the model cache. A caller that owns a model-hour
/// lease or temporary probe directory keeps its files together there instead.
#[pyfunction]
fn nwp_subset_directory(py: Python<'_>, directory: Option<PathBuf>) -> PyResult<PathBuf> {
    match directory {
        Some(path) if !path.as_os_str().is_empty() => path
            .into_pyobject(py)?
            .call_method0("expanduser")?
            .extract(),
        _ => Ok(py
            .import("sharpmod.models.model_disk_cache")?
            .call_method0("default_model_cache_root")?
            .extract::<PathBuf>()?
            .join("subsets")),
    }
}

/// One budget is shared by the pressure, surface and analysis lookups.
#[pyclass(frozen, skip_from_py_object)]
#[derive(Clone, Copy)]
struct NwpProbeBudget {
    timeout: Duration,
    deadline: Option<Instant>,
}

#[pymethods]
impl NwpProbeBudget {
    #[new]
    #[pyo3(signature=(request_timeout=None, deadline_seconds=None))]
    fn new(request_timeout: Option<f64>, deadline_seconds: Option<f64>) -> PyResult<Self> {
        let duration = |seconds: f64| {
            Duration::try_from_secs_f64(seconds)
                .map(|d| d.max(Duration::from_millis(100)))
                .map_err(|_| PyValueError::new_err("invalid model request timeout"))
        };
        let deadline = deadline_seconds
            .map(|s| {
                Instant::now()
                    .checked_add(duration(s)?)
                    .ok_or_else(|| PyValueError::new_err("invalid availability deadline"))
            })
            .transpose()?;
        Ok(Self {
            timeout: duration(request_timeout.unwrap_or(5.0))?,
            deadline,
        })
    }
}

impl NwpProbeBudget {
    async fn locate(
        self,
        candidates: &mut [Source],
        race: Option<(&str, &str)>,
        cancelled: Option<&Py<PyAny>>,
    ) -> PyResult<inventory::Indexed> {
        let check = || {
            if is_cancelled(cancelled).map_err(PyRuntimeError::new_err)? {
                return Err(Python::attach(|py| field_error(py, Error::Cancelled)));
            }
            if self.deadline.is_some_and(|end| Instant::now() >= end) {
                return Err(PyTimeoutError::new_err(
                    "forecast-model availability probe timed out",
                ));
            }
            Ok(())
        };
        check()?;
        let request = async {
            if let Some((model, product)) = race {
                sources::prioritize(model, product, candidates).await;
            }
            inventory::locate(candidates, self.timeout).await
        };
        tokio::pin!(request);
        loop {
            let wait = self
                .deadline
                .map(|end| end.saturating_duration_since(Instant::now()))
                .unwrap_or(self.timeout);
            let wait = if cancelled.is_some() {
                wait.min(Duration::from_millis(50))
            } else {
                wait
            };
            tokio::select! {
                result = &mut request => {
                    check()?;
                    return result.map_err(PyRuntimeError::new_err);
                }
                _ = tokio::time::sleep(wait) => check()?,
            }
        }
    }
}

#[pyclass(dict)]
struct NwpSource {
    model: String,
    #[pyo3(get)]
    grib: String,
    #[pyo3(get)]
    nomads_url: Option<String>,
    inventory: Arc<Inventory>,
    supplement: payload::Supplement,
    #[pyo3(get, set)]
    save_dir: Option<PathBuf>,
}

#[pymethods]
impl NwpSource {
    #[new]
    #[pyo3(signature=(config, run, fxx, member=None, *, surface=false, cancelled=None, budget=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        py: Python<'_>,
        config: &Bound<'_, PyAny>,
        run: DateTime<Utc>,
        fxx: u16,
        member: Option<&Bound<'_, PyAny>>,
        surface: bool,
        cancelled: Option<Py<PyAny>>,
        budget: Option<&NwpProbeBudget>,
    ) -> PyResult<Self> {
        let model: String = config.getattr("nwp_model")?.extract()?;
        let product: String = config.getattr("product")?.extract()?;
        let configured = config
            .getattr("kwargs")?
            .cast_into::<PyDict>()?
            .get_item("member")?;
        let member = member
            .or(configured.as_ref())
            .map(|m| m.str())
            .transpose()?;
        let member = member
            .as_ref()
            .map(|s| s.to_str())
            .transpose()?
            .unwrap_or_default();
        let mut candidates = sources::resolve(&model, &product, run, fxx, member, surface)
            .map_err(PyValueError::new_err)?;
        let runtime = crate::weather::runtime()?;
        // The same mirror can be very slow for a terrain or surface object
        // even when its index responds promptly. Race these downloads too.
        let race = budget
            .is_none()
            .then_some((model.as_str(), product.as_str()));
        let budget = budget.copied().unwrap_or(NwpProbeBudget {
            timeout: Duration::from_secs(20),
            deadline: None,
        });
        let indexed = py.detach(|| {
            runtime.block_on(budget.locate(&mut candidates, race, cancelled.as_ref()))
        })?;
        let supplement = if let Some(bytes) = indexed.archive_bytes {
            payload::Supplement::Href(bytes)
        } else if model == "gefs" && product == "atmos.5" && !surface {
            let mut b = sources::resolve(&model, "atmos.5b", run, fxx, member, false)
                .map_err(PyValueError::new_err)?;
            let race_b = race.map(|_| ("gefs", "atmos.5b"));
            let b =
                py.detach(|| runtime.block_on(budget.locate(&mut b, race_b, cancelled.as_ref())))?;
            payload::Supplement::gefs(b)?
        } else {
            payload::Supplement::None
        };
        Ok(Self {
            model,
            grib: indexed.source.url,
            nomads_url: candidates
                .into_iter()
                .find(|s| s.name == "nomads")
                .map(|s| s.url),
            inventory: indexed.inventory,
            supplement,
            save_dir: None,
        })
    }

    #[pyo3(signature=(directory, cancelled, on_bytes, progress))]
    fn open_href<'py>(
        this: &Bound<'py, Self>,
        directory: Option<PathBuf>,
        cancelled: Option<Py<PyAny>>,
        on_bytes: Option<Py<PyAny>>,
        progress: Option<Py<PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        payload::open_href(this, directory, cancelled, on_bytes, progress)
    }

    fn describe_archive(&self, result: &Bound<'_, PyDict>) -> PyResult<()> {
        if let payload::Supplement::Href(size) = self.supplement {
            result.set_item("archive_bytes", size)?;
            result.set_item("surface_contract_complete", result.py().None())?;
            result.set_item("surface_contract_missing", Vec::<String>::new())?;
            result.set_item(
                "note",
                "NSSL archive member found. The surface is verified during sounding extraction.",
            )?;
        }
        Ok(())
    }

    #[pyo3(signature=(primary, directory, cancelled, on_bytes))]
    fn append_gefs(
        &self,
        py: Python<'_>,
        primary: PathBuf,
        directory: Option<PathBuf>,
        cancelled: Option<Py<PyAny>>,
        on_bytes: Option<Py<PyAny>>,
    ) -> PyResult<(PathBuf, String)> {
        self.supplement
            .append_gefs(py, primary, directory, cancelled, on_bytes)
    }

    /// Preserve the column names consumed by field selection, surface checks
    /// and the resumable range planner, without constructing a DataFrame.
    #[pyo3(signature=(search=None))]
    fn inventory<'py>(
        &self,
        py: Python<'py>,
        search: Option<&str>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let fields = match search {
            Some(pattern) => self
                .inventory
                .select(pattern)
                .map_err(|e| PyValueError::new_err(e.to_string()))?,
            None => self.inventory.fields.iter().collect(),
        };
        let columns = PyDict::new(py);
        columns.set_item(
            "variable",
            fields.iter().map(|f| &f.variable).collect::<Vec<_>>(),
        )?;
        columns.set_item(
            "search_this",
            fields.iter().map(|f| &f.description).collect::<Vec<_>>(),
        )?;
        columns.set_item(
            "start_byte",
            fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        )?;
        columns.set_item(
            "end_byte",
            fields
                .iter()
                .map(|f| f.offset + f.length.expect("normalized inventory has bounded lengths") - 1)
                .collect::<Vec<_>>(),
        )?;
        Ok(columns)
    }

    #[pyo3(signature=(search, subregion_url=None))]
    fn subset_path(
        &self,
        py: Python<'_>,
        search: &str,
        subregion_url: Option<&str>,
    ) -> PyResult<PathBuf> {
        let directory = nwp_subset_directory(py, self.save_dir.clone())?;
        let key = format!("{}\n{search}", subregion_url.unwrap_or(&self.grib));
        let hash = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
        let id = u128::from_be_bytes(hash.as_ref()[..16].try_into().unwrap());
        Ok(directory.join(format!("{}-{id:032x}.grib2", self.model)))
    }
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(nwp_subset_directory, module)?)?;
    module.add_function(wrap_pyfunction!(sources::nwp_run_window, module)?)?;
    module.add_function(wrap_pyfunction!(sources::nwp_probe_failure, module)?)?;
    module.add_function(wrap_pyfunction!(sources::ifs_cycle_candidates, module)?)?;
    module.add_class::<NwpProbeBudget>()?;
    module.add_class::<NwpSource>()
}
