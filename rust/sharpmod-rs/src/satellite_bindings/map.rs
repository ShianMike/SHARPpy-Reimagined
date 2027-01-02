//! GOES map requests use the same catalog, time limits, and renderer as Tauri.
use super::provider_error;
use base64::{engine::general_purpose::STANDARD, Engine};
use pyo3::{prelude::*, types::PyDict};
use sharpmod_weather::satellite;
use std::time::Duration;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[pyfunction]
fn goes_map_channels() -> Vec<String> {
    satellite::map_channels()
}

#[pyfunction]
fn goes_map_frame<'py>(
    py: Python<'py>,
    when_iso: &str,
    channel: &str,
    cancel: Option<Py<PyAny>>,
) -> PyResult<Bound<'py, PyDict>> {
    let error = |message: String| provider_error(py, "SatelliteContextError", message);
    let when = OffsetDateTime::parse(when_iso, &Rfc3339).map_err(|err| error(err.to_string()))?;
    let bounds = satellite::map_bounds(channel)
        .ok_or_else(|| error("unsupported GOES channel or region".into()))?;
    let runtime = crate::weather::runtime()?;
    let channel = channel.to_owned();
    let frame = py
        .detach(move || {
            runtime.block_on(async {
                let request =
                    satellite::client().fetch(when, bounds, &channel, OffsetDateTime::now_utc());
                tokio::pin!(request);
                let Some(token) = cancel else {
                    return Ok(Some(request.await));
                };
                loop {
                    if Python::attach(|py| token.bind(py).call_method0("is_set")?.is_truthy())? {
                        return Ok::<_, PyErr>(None);
                    }
                    tokio::select! {
                        result = &mut request => return Ok(Some(result)),
                        _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                    }
                }
            })
        })?
        .ok_or_else(|| provider_error(py, "SatelliteCancelled", "satellite request cancelled"))?
        .map_err(error)?;
    if frame.png_bytes.len() > satellite::MAX_IMAGE_BYTES
        || !frame.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        return Err(error(
            "The GOES service did not send a usable PNG frame".into(),
        ));
    }
    let result = PyDict::new(py);
    result.set_item("product", frame.product)?;
    result.set_item("satellite", frame.satellite)?;
    result.set_item("label", frame.label)?;
    result.set_item("units", "")?;
    let extent = PyDict::new(py);
    extent.set_item("west", bounds.west)?;
    extent.set_item("east", bounds.east)?;
    extent.set_item("north", bounds.north)?;
    extent.set_item("south", bounds.south)?;
    result.set_item("bounds", extent)?;
    result.set_item("requested_time", frame.requested_time)?;
    result.set_item("retrieved_at", frame.retrieved_at)?;
    result.set_item("valid_time", frame.valid_time)?;
    result.set_item("update_interval_s", frame.update_interval_s)?;
    result.set_item("coverage_fraction", frame.coverage_fraction)?;
    result.set_item("native_resolution_km", frame.native_resolution_km)?;
    result.set_item("attribution", frame.attribution)?;
    result.set_item("source_url", frame.source_url)?;
    result.set_item("byte_length", frame.png_bytes.len())?;
    result.set_item(
        "png_base64",
        py.detach(|| STANDARD.encode(&frame.png_bytes)),
    )?;
    Ok(result)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(goes_map_channels, module)?)?;
    module.add_function(wrap_pyfunction!(goes_map_frame, module)?)?;
    Ok(())
}
