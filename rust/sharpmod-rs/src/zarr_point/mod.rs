//! HRRR F000 Zarr planning and sampling. Keep numcodecs' compiled decompressor.
use pyo3::{
    prelude::*,
    types::{PyDict, PyString, PyTuple},
};
mod fetch;
mod normalize;
fn error(py: Python<'_>, message: impl Into<String>) -> PyErr {
    let build = || -> PyResult<PyErr> {
        Ok(PyErr::from_value(
            PyModule::import(py, "sharpmod.providers.hrrr_zarr")?
                .getattr("ZarrBackendUnavailable")?
                .call1((message.into(),))?,
        ))
    };
    build().unwrap_or_else(|e| e)
}
#[pyfunction]
fn hrrr_pressure_plan<'py>(
    py: Python<'py>,
    metadata: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut available = std::collections::BTreeMap::<
        u64,
        std::collections::HashMap<String, (String, Py<PyAny>)>,
    >::new();
    for (key, value) in metadata.iter() {
        let key_py = key.cast::<PyString>().ok();
        let owned_key;
        let key_str = if let Some(s) = key_py {
            s.to_str()?
        } else {
            owned_key = key.str()?.to_str()?.to_owned();
            owned_key.as_str()
        };
        let mut parts = key_str.split('/');
        let (Some(p0), Some(p1), Some(p2), Some(p3), Some(".zarray"), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        if p0 != p2 || p1 != p3 {
            continue;
        }
        let Some(raw) = p0.strip_suffix("mb") else {
            continue;
        };
        if raw.is_empty()
            || !raw.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            || !p1
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            continue;
        }
        let Ok(level) = raw.parse::<f64>() else {
            continue;
        };
        if !level.is_finite() || level <= 0. {
            continue;
        }
        available.entry(level.to_bits()).or_default().insert(
            p1.to_owned(),
            (
                key_str.trim_end_matches("/.zarray").to_owned(),
                value.unbind(),
            ),
        );
    }
    if available.is_empty() {
        return Err(error(
            py,
            "HRRR Zarr metadata contains no pressure-level arrays",
        ));
    }
    let levels: Vec<f64> = available.keys().rev().map(|&v| f64::from_bits(v)).collect();
    let mut fields = Vec::with_capacity(7);
    fields.extend(["HGT", "TMP", "UGRD", "VGRD"]);
    for &level in &levels {
        let map = &available[&level.to_bits()];
        if fields.iter().any(|&f| !map.contains_key(f)) {
            let absent: Vec<_> = fields
                .iter()
                .filter(|&&f| !map.contains_key(f))
                .copied()
                .collect();
            return Err(error(
                py,
                format!(
                    "HRRR Zarr level {level} mb is missing {}",
                    absent.join(", ")
                ),
            ));
        }
    }
    let complete = |f: &str| available.values().all(|a| a.contains_key(f));
    if complete("RH") {
        fields.push("RH");
    } else if complete("SPFH") {
        fields.push("SPFH");
    } else {
        return Err(error(
            py,
            "HRRR Zarr pressure levels lack one complete humidity field",
        ));
    }
    for optional in ["VVEL", "ABSV"] {
        if complete(optional) {
            fields.push(optional);
        }
    }
    let arrays = PyDict::new(py);
    for &level in &levels {
        let map = &available[&level.to_bits()];
        for &field in &fields {
            let (path, meta) = &map[field];
            arrays.set_item((level, field), (path, meta.bind(py)))?;
        }
    }
    PyModule::import(py, "sharpmod.providers.hrrr_zarr")?
        .getattr(pyo3::intern!(py, "PressurePlan"))?
        .call1((PyTuple::new(py, levels)?, PyTuple::new(py, fields)?, arrays))
}
#[pyfunction]
fn hrrr_surface_plan<'py>(
    py: Python<'py>,
    metadata: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let api = PyModule::import(py, "sharpmod.providers.hrrr_zarr")?;
    let paths = api.getattr(pyo3::intern!(py, "_SURFACE_ARRAY_PATHS"))?;
    let arrays = PyDict::new(py);
    let mut absent = Vec::new();
    if let Ok(path_dict) = paths.cast::<PyDict>() {
        for (field, key_obj) in path_dict.iter() {
            if let Ok(s) = key_obj.cast::<PyString>() {
                let key_str = s.to_str()?;
                if let Some(value) = metadata.get_item(s)?.filter(|v| !v.is_none()) {
                    arrays.set_item(field, (key_str.trim_end_matches("/.zarray"), value))?;
                } else {
                    absent.push(field.extract::<String>()?);
                }
            } else {
                let key_owned = key_obj.extract::<String>()?;
                if let Some(value) = metadata.get_item(&key_owned)?.filter(|v| !v.is_none()) {
                    arrays.set_item(field, (key_owned.trim_end_matches("/.zarray"), value))?;
                } else {
                    absent.push(field.extract::<String>()?);
                }
            }
        }
    } else {
        for entry in paths.call_method0(pyo3::intern!(py, "items"))?.try_iter()? {
            let entry = entry?;
            let field = entry.get_item(0)?;
            let key = entry.get_item(1)?.extract::<String>()?;
            if let Some(value) = metadata.get_item(&key)?.filter(|v| !v.is_none()) {
                arrays.set_item(field, (key.trim_end_matches("/.zarray"), value))?;
            } else {
                absent.push(field.extract::<String>()?);
            }
        }
    }
    if !absent.is_empty() {
        return Err(error(
            py,
            format!(
                "HRRR Zarr metadata is missing verified surface arrays: {}",
                absent.join(", ")
            ),
        ));
    }
    api.getattr(pyo3::intern!(py, "SurfacePlan"))?
        .call1((arrays,))
}
pub(super) fn geometry(
    meta: &Bound<'_, PyDict>,
    iy: usize,
    ix: usize,
) -> PyResult<([usize; 2], [usize; 2], [usize; 2])> {
    let py = meta.py();
    let shape: [usize; 2] = meta
        .get_item(pyo3::intern!(py, "shape"))?
        .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("missing Zarr shape"))?
        .extract()?;
    let chunks: [usize; 2] = meta
        .get_item(pyo3::intern!(py, "chunks"))?
        .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("missing Zarr chunks"))?
        .extract()?;
    if chunks.contains(&0) || shape.contains(&0) || iy >= shape[0] || ix >= shape[1] {
        return Err(pyo3::exceptions::PyValueError::new_err(
            "Zarr point or chunk dimensions are out of range",
        ));
    }
    let cell = [iy / chunks[0], ix / chunks[1]];
    let edge = [
        chunks[0].min(shape[0] - cell[0] * chunks[0]),
        chunks[1].min(shape[1] - cell[1] * chunks[1]),
    ];
    Ok((chunks, edge, [iy % chunks[0], ix % chunks[1]]))
}
#[pyfunction]
pub(super) fn decode_hrrr_zarr_point(
    py: Python<'_>,
    payload: &Bound<'_, PyAny>,
    metadata: &Bound<'_, PyDict>,
    iy: usize,
    ix: usize,
) -> PyResult<f64> {
    let result = (|| {
        if metadata
            .get_item(pyo3::intern!(py, "filters"))?
            .is_some_and(|v| {
                !v.is_none()
                    && (!v.is_instance_of::<pyo3::types::PyList>() || v.len().ok() != Some(0))
            })
        {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "filtered HRRR Zarr arrays are unsupported",
            ));
        }
        let (chunks, edge, local) = geometry(metadata, iy, ix)?;
        let compressor = metadata
            .get_item(pyo3::intern!(py, "compressor"))?
            .filter(|v| v.is_truthy().unwrap_or(false));
        let raw = if let Some(codec) = compressor {
            PyModule::import(py, "numcodecs")?
                .call_method1(pyo3::intern!(py, "get_codec"), (codec,))?
                .call_method1(pyo3::intern!(py, "decode"), (payload,))?
        } else {
            payload.clone()
        };
        let np = PyModule::import(py, "numpy")?;
        let dtype = metadata
            .get_item(pyo3::intern!(py, "dtype"))?
            .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("missing Zarr dtype"))?;
        let dtype = np.call_method1(pyo3::intern!(py, "dtype"), (dtype,))?;
        let kind_obj = dtype.getattr(pyo3::intern!(py, "kind"))?;
        let kind = kind_obj.cast::<PyString>()?.to_str()?;
        if dtype.getattr(pyo3::intern!(py, "hasobject"))?.is_truthy()?
            || !matches!(kind, "f" | "i" | "u")
        {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "unsupported Zarr numeric dtype",
            ));
        }
        let values = np.call_method1(pyo3::intern!(py, "frombuffer"), (raw, dtype))?;
        let size = values.len()?;
        let shape = if chunks[0].checked_mul(chunks[1]) == Some(size) {
            chunks
        } else if edge[0].checked_mul(edge[1]) == Some(size) {
            edge
        } else {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "decoded chunk has an unexpected size",
            ));
        };
        let order_obj = metadata.get_item(pyo3::intern!(py, "order"))?;
        let order = match &order_obj {
            Some(v) => v.cast::<PyString>()?.to_str()?,
            None => "C",
        };
        let index = match order {
            "C" => local[0] * shape[1] + local[1],
            "F" => local[1] * shape[0] + local[0],
            _ => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "unsupported Zarr storage order",
                ))
            }
        };
        values.get_item(index)?.extract()
    })();
    result.map_err(|e| {
        error(
            py,
            format!("could not decode an HRRR Zarr chunk: {}", e.value(py)),
        )
    })
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(hrrr_pressure_plan, module)?)?;
    module.add_function(wrap_pyfunction!(hrrr_surface_plan, module)?)?;
    module.add_function(wrap_pyfunction!(decode_hrrr_zarr_point, module)?)?;
    fetch::register(module)?;
    normalize::register(module)
}
#[cfg(test)]
mod tests;
