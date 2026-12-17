//! NOAA SPC calibrated GREFS severe-weather probabilities for the REFS map catalogue.

use crate::grib::grefs_grid;
use crate::model_http_bindings::{cancelled, field_error};
use numpy::{IntoPyArray, PyArray2};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyTuple},
};
use sharpmod_weather::model_http::{Error, ModelClient};
use std::path::Path;
use time::{OffsetDateTime, UtcOffset};

const ROOT: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com/spc_post/prod";
const MAX_FILE_BYTES: usize = 1024 * 1024;
// The SPC REFS viewer uses these GREFS bands for both guidance windows.
// The last stop supplies the overflow colour above the final break.
const TORNADO_STOPS: &[(f64, &str)] = &[
    (2.0, "#5da64d"),
    (5.0, "#a0745f"),
    (10.0, "#fae160"),
    (15.0, "#eb5127"),
    (30.0, "#bb30f6"),
    (45.0, "#6c49a0"),
    (60.0, "#a5cfe3"),
];
const HAIL_WIND_STOPS: &[(f64, &str)] = &[
    (5.0, "#a0745f"),
    (15.0, "#fae160"),
    (30.0, "#eb5127"),
    (45.0, "#bb30f6"),
    (60.0, "#6c49a0"),
];

#[derive(Clone, Copy)]
struct Product {
    key: &'static str,
    label: &'static str,
    hazard: &'static str,
    number: i32,
    duration: u16,
}

const PRODUCTS: [Product; 6] = [
    Product {
        key: "grefs-tor-4h",
        label: "GREFS 4-h Tornado",
        hazard: "tornado",
        number: 197,
        duration: 4,
    },
    Product {
        key: "grefs-hail-4h",
        label: "GREFS 4-h Hail",
        hazard: "hail",
        number: 198,
        duration: 4,
    },
    Product {
        key: "grefs-wind-4h",
        label: "GREFS 4-h Wind",
        hazard: "damaging wind",
        number: 199,
        duration: 4,
    },
    Product {
        key: "grefs-tor-24h",
        label: "GREFS 24-h Tornado",
        hazard: "tornado",
        number: 197,
        duration: 24,
    },
    Product {
        key: "grefs-hail-24h",
        label: "GREFS 24-h Hail",
        hazard: "hail",
        number: 198,
        duration: 24,
    },
    Product {
        key: "grefs-wind-24h",
        label: "GREFS 24-h Wind",
        hazard: "damaging wind",
        number: 199,
        duration: 24,
    },
];

fn hours(cycle: u8, duration: u16) -> Vec<u16> {
    if !matches!(cycle, 0 | 6 | 12 | 18) {
        return Vec::new();
    }
    if duration == 4 {
        return (4..=60).collect();
    }
    // The first convective-day period from 06Z, 12Z, and 18Z is published as a
    // shorter remainder. Full periods end at 12Z, after a complete 24 hours.
    let end = if cycle == 0 {
        36
    } else {
        60 - u16::from(cycle)
    };
    (end..=60).step_by(24).collect()
}

fn file_url(run: OffsetDateTime, duration: u16, hour: u16) -> String {
    let (year, month, day, cycle) = (run.year(), u8::from(run.month()), run.day(), run.hour());
    format!("{ROOT}/spc_post.{year:04}{month:02}{day:02}/grefs/spc_post.t{cycle:02}z.grefs_{cycle:02}.{duration}hr.f{hour:03}.grib2")
}

pub(super) fn catalogue(py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
    let api = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
    let field = api.getattr(pyo3::intern!(py, "FieldSpec"))?.call1((
        "probability",
        "sfc",
        "PROB",
        "surface",
    ))?;
    let derive = api
        .getattr(pyo3::intern!(py, "_single"))?
        .call1(("probability",))?;
    let palette_cls = api.getattr(pyo3::intern!(py, "Palette"))?;
    let product_cls = api.getattr(pyo3::intern!(py, "HrrrProduct"))?;
    let ticks_key = pyo3::intern!(py, "ticks");
    let stepped_key = pyo3::intern!(py, "stepped");
    let display_key = pyo3::intern!(py, "display");
    let key_key = pyo3::intern!(py, "key");
    let label_key = pyo3::intern!(py, "label");
    let chip_key = pyo3::intern!(py, "chip");
    let category_key = pyo3::intern!(py, "category");
    let fields_key = pyo3::intern!(py, "fields");
    let derive_key = pyo3::intern!(py, "derive");
    let palette_key = pyo3::intern!(py, "palette");
    let max_hours_key = pyo3::intern!(py, "max_hours");
    let description_key = pyo3::intern!(py, "description");
    let caveat_key = pyo3::intern!(py, "caveat");

    let build_palette =
        |stops: &[(f64, &str)]| -> PyResult<(Bound<'_, PyTuple>, Bound<'_, PyTuple>)> {
            Ok((
                PyTuple::new(py, stops.iter().map(|&(value, _)| value))?,
                PyTuple::new(py, stops.iter().copied())?,
            ))
        };
    let (tor_ticks, tor_stops) = build_palette(TORNADO_STOPS)?;
    let (hw_ticks, hw_stops) = build_palette(HAIL_WIND_STOPS)?;

    PRODUCTS
        .into_iter()
        .map(|product| {
            let (ticks, stops) = if product.number == 197 {
                (&tor_ticks, &tor_stops)
            } else {
                (&hw_ticks, &hw_stops)
            };
            let palette_options = PyDict::new(py);
            palette_options.set_item(ticks_key, ticks)?;
            palette_options.set_item(stepped_key, true)?;
            palette_options.set_item(display_key, "fixed")?;
            let palette = palette_cls.call((stops, "%"), Some(&palette_options))?;
            let options = PyDict::new(py);
            options.set_item(key_key, product.key)?;
            options.set_item(label_key, product.label)?;
            options.set_item(chip_key, product.label.trim_start_matches("GREFS "))?;
            options.set_item(category_key, "Guidance")?;
            options.set_item(fields_key, (&field,))?;
            options.set_item(derive_key, &derive)?;
            options.set_item(palette_key, palette)?;
            options.set_item(max_hours_key, product.duration)?;
            options.set_item(
                description_key,
                format!(
                    "SPC calibrated {} probability for the {} hours ending at the selected valid time.",
                    product.hazard, product.duration,
                ),
            )?;
            options.set_item(
                caveat_key,
                if product.duration == 24 {
                    "Full 12Z–12Z convective days from the same-cycle GEFS and REFS. Guidance can publish after other REFS fields."
                } else {
                    "Uses the same-cycle GEFS and REFS. Guidance can publish after other REFS fields."
                },
            )?;
            Ok(product_cls.call((), Some(&options))?.unbind())
        })
        .collect()
}

#[pyfunction]
pub(super) fn grefs_forecast_hours(
    py: Python<'_>,
    run: OffsetDateTime,
) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    let cycle = run.to_offset(UtcOffset::UTC).hour();
    let h4 = hours(cycle, 4);
    let h24 = hours(cycle, 24);
    for product in PRODUCTS {
        let list = if product.duration == 4 { &h4 } else { &h24 };
        out.set_item(product.key, list)?;
    }
    let zarr_3h = super::refs_zarr::window_step_hours(cycle, 3);
    let zarr_6h = super::refs_zarr::window_step_hours(cycle, 6);
    let zarr_24h = super::refs_zarr::window_24h_hours(cycle);
    let zarr_48h = super::refs_zarr::window_48h_hours(cycle);
    for (key, list) in [
        ("qpf-3h", &zarr_3h),
        ("qpf-6h", &zarr_6h),
        ("qpf-24h", &zarr_24h),
        ("qpf-48h", &zarr_48h),
        ("wind-10m-4h", &h4),
        ("refc-4h", &h4),
        ("wind-10m-24h", &zarr_24h),
        ("refc-24h", &zarr_24h),
    ] {
        out.set_item(key, list)?;
    }
    Ok(out)
}

#[pyfunction(signature = (key, run, hour, bounds, timeout, should_cancel=None))]
fn grefs_map_field<'py>(
    py: Python<'py>,
    key: &str,
    run: OffsetDateTime,
    hour: u16,
    bounds: (f64, f64, f64, f64),
    timeout: f64,
    should_cancel: Option<Py<PyAny>>,
) -> PyResult<(Bound<'py, PyArray2<f32>>, String)> {
    let product = PRODUCTS
        .iter()
        .find(|product| product.key == key)
        .ok_or_else(|| PyValueError::new_err("unknown GREFS product"))?;
    let run = run.to_offset(UtcOffset::UTC);
    if !hours(run.hour(), product.duration).contains(&hour) {
        return Err(field_error(py, Error::Unavailable(404)));
    }
    let url = file_url(run, product.duration, hour);
    let runtime = crate::weather::runtime()?;
    let stop = || cancelled(should_cancel.as_ref());
    let payload = py
        .detach(|| {
            runtime.block_on(ModelClient::shared().fetch(&url, timeout, MAX_FILE_BYTES, None, stop))
        })
        .map_err(|error| field_error(py, error))?;
    let library: String = PyModule::import(py, "sharpmod.backends.rust_backend")?
        .call_method0("_eccodes_library_path")?
        .extract()?;
    // Share ecCodes' process-wide settings with the existing Python consumers.
    let lock = PyModule::import(py, "sharpmod.backends.grib")?.getattr("_ECCODES_LOCK")?;
    lock.call_method0("acquire")?;
    let decoded = py.detach(|| {
        grefs_grid::decode(
            Path::new(&library),
            &payload,
            run,
            hour,
            product.duration,
            product.number,
        )
    });
    lock.call_method0("release")?;
    let values = py
        .detach(|| {
            if stop().map_err(Error::Invalid)? {
                return Err(Error::Cancelled);
            }
            decoded
                .and_then(|grid| grid.reproject(bounds))
                .map_err(|err| Error::Invalid(err.to_string()))
        })
        .map_err(|error| field_error(py, error))?;
    Ok((values.into_pyarray(py), url))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(grefs_forecast_hours, module)?)?;
    module.add_function(wrap_pyfunction!(grefs_map_field, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::{Date, Month};

    #[test]
    fn complete_probability_windows_end_at_their_source_forecast_hours() {
        assert_eq!(hours(0, 24), [36, 60]);
        assert_eq!(hours(6, 24), [54]);
        assert_eq!(hours(12, 24), [48]);
        assert_eq!(hours(18, 24), [42]);
        assert_eq!(hours(6, 4), (4..=60).collect::<Vec<_>>());
        assert!(hours(3, 4).is_empty());
    }

    #[test]
    fn requests_the_matching_refs_and_gefs_cycle_on_the_operational_feed() {
        let run = Date::from_calendar_date(2026, Month::November, 22)
            .unwrap()
            .with_hms(0, 0, 0)
            .unwrap()
            .assume_utc();
        assert_eq!(
            file_url(run, 4, 4),
            format!("{ROOT}/spc_post.20261122/grefs/spc_post.t00z.grefs_00.4hr.f004.grib2")
        );
        assert!(file_url(run, 24, 36).ends_with("/spc_post.t00z.grefs_00.24hr.f036.grib2"));
    }
}
