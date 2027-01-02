//! Publish native ensemble points through the existing portable sounding path.
use super::*;
use crate::model_map_fields::ensembles::profiles::Request;
use sharpmod_weather::model_http::Error;
use std::path::Path;
use time::Duration;

impl Request {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write(
        self,
        py: Python<'_>,
        key: &str,
        coordinates: (f64, f64),
        location: &Bound<'_, PyAny>,
        path: &Bound<'_, PyAny>,
        progress: &Bound<'_, PyAny>,
        cancel: &Bound<'_, PyModule>,
    ) -> PyResult<()> {
        let (lat, lon) = coordinates;
        let label = self.label();
        let library: String = if self.needs_grib() {
            PyModule::import(py, "sharpmod.backends.rust_backend")?
                .call_method0("_eccodes_library_path")?
                .extract()?
        } else {
            String::new()
        };
        let event = cancel.call_method0("event")?;
        let callback = if event.is_none() {
            None
        } else {
            Some(event.getattr("is_set")?.unbind())
        };
        let stop = || crate::model_http_bindings::cancelled(callback.as_ref());
        let runtime = crate::weather::runtime()?;
        progress.call_method1("stage", ("downloading",))?;
        let result = py.detach(|| self.fetch(runtime, lat, lon, Path::new(&library), &stop));
        cancel.call_method0("check")?;
        let profile = match result {
            Ok(profile) => profile,
            Err(Error::Cancelled) => {
                return Err(PyErr::from_value(cancel.getattr("Cancelled")?.call0()?))
            }
            Err(e) => {
                let detail = match e {
                    Error::Unavailable(status) | Error::Http(status) => {
                        format!("provider returned HTTP {status}")
                    }
                    Error::Invalid(reason) => reason,
                    Error::Budget => "provider file exceeded the download limit".to_owned(),
                    Error::Offline(_) => "could not connect to the provider".to_owned(),
                    Error::Cancelled => unreachable!(),
                };
                return Err(error(
                    py,
                    "SOUNDING_FETCH_FAILED",
                    format!("{label} sounding unavailable: {detail}"),
                    true,
                )?);
            }
        };
        progress.call_method1("stage", ("extracting",))?;
        let count = profile.point.level_count;
        let pressure = profile.point.matrix[0];
        let (matrix, a, b, _, merged, removed) = crate::decoded_point_into_py(py, profile.point)?;
        let era = PyModule::import(py, "sharpmod.tools.era5_extract")?;
        let arrays = PyDict::new(py);
        for (i, name) in [
            "pres", "hght", "tmpc", "dwpc", "wdir", "wspd", "omeg", "uwnd", "vwnd",
        ]
        .iter()
        .enumerate()
        {
            arrays.set_item(*name, matrix.get_item(i)?)?;
        }
        let qc = era
            .call_method1("_require_profile_qc", (&arrays, &label))
            .map_err(|failure| {
                error(py, "SOUNDING_FETCH_FAILED", first_line(py, &failure), false)
                    .unwrap_or(failure)
            })?;
        let place = if location.is_truthy()? {
            location.extract::<String>()?
        } else {
            point(a, b)
        };
        let run = self.run();
        let hour = self.hour();
        let valid = run + Duration::hours(i64::from(hour));
        let timestamp = |t: time::OffsetDateTime| {
            format!(
                "{:04}-{:02}-{:02} {:02}:00",
                t.year(),
                t.month() as u8,
                t.day(),
                t.hour()
            )
        };
        let meta = PyDict::new(py);
        for target in [&arrays, &meta] {
            target.set_item("model", &label)?;
            target.set_item("loc", &place)?;
            target.set_item("run", timestamp(run))?;
            target.set_item("valid", timestamp(valid))?;
            target.set_item("fxx", hour)?;
            target.set_item("observed", false)?;
        }
        arrays.set_item("lat", a)?;
        arrays.set_item("lon", b)?;
        meta.set_item("model_key", key)?;
        meta.set_item("requested_lat", lat)?;
        meta.set_item("requested_lon", lon)?;
        meta.set_item("selected_lat", a)?;
        meta.set_item("selected_lon", b)?;
        meta.set_item("levels", count)?;
        meta.set_item("surface_merged", merged)?;
        meta.set_item(
            "surface_contract_version",
            PyModule::import(py, "sharpmod.models.model_surface")?
                .getattr("SURFACE_CONTRACT_VERSION")?,
        )?;
        meta.set_item("surface_pressure_hpa", pressure)?;
        meta.set_item("below_ground_levels_removed", removed)?;
        if let Some(supplement) = profile.supplement {
            meta.set_item("backend", "Rust combined sounding")?;
            meta.set_item("combined_profile", true)?;
            meta.set_item("supplement_provider", supplement.provider)?;
            meta.set_item("supplement_source", supplement.source)?;
            meta.set_item("supplement_lat", supplement.latitude)?;
            meta.set_item("supplement_lon", supplement.longitude)?;
        } else {
            meta.set_item("backend", "Rust native ensemble")?;
        }
        meta.set_item("decoder", "ensemble pressure-level column")?;
        if let Some(id) = profile.realization {
            meta.set_item("realization", id)?;
        }
        meta.set_item("qc_valid", qc.getattr("valid")?)?;
        meta.set_item("qc_valid_level_count", qc.getattr("valid_level_count")?)?;
        meta.set_item("qc_issues", qc.getattr("issues")?)?;
        meta.set_item("npz", path.str()?)?;
        cancel.call_method0("check")?;
        progress.call_method1("stage", ("writing",))?;
        era.call_method1("_atomic_write_sounding_pair", (path.str()?, arrays, meta))?;
        Ok(())
    }
}
