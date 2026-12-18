//! Cache metadata presentation through the existing public result objects.

use pyo3::{
    exceptions::{PyKeyError, PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyList, PyString, PyTuple},
};

fn metadata_integer<'py>(
    py: Python<'py>,
    integer: &Bound<'py, PyAny>,
    payload: &Bound<'py, PyDict>,
    name: &Bound<'py, PyString>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(value) = payload.get_item(name)? else {
        return Ok(0_i64.into_pyobject(py)?.into_any());
    };
    match integer.call1((value,)) {
        Ok(value) => Ok(value),
        Err(error)
            if error.is_instance_of::<PyTypeError>(py)
                || error.is_instance_of::<PyValueError>(py)
                || error.is_instance_of::<PyOverflowError>(py) =>
        {
            Ok(0_i64.into_pyobject(py)?.into_any())
        }
        Err(error) => Err(error),
    }
}

fn to_py_string<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyString>> {
    if value.is_exact_instance_of::<PyString>() {
        Ok(value.clone().cast_into::<PyString>()?)
    } else {
        value.str()
    }
}

fn optional_text<'py>(
    payload: &Bound<'py, PyDict>,
    name: &Bound<'py, PyString>,
) -> PyResult<Option<Bound<'py, PyString>>> {
    let Some(value) = payload.get_item(name)? else {
        return Ok(None);
    };
    if value.is_none() {
        return Ok(None);
    }
    let text = to_py_string(&value)?;
    Ok((!text.is_empty()?).then_some(text))
}

#[pyfunction]
fn model_cache_entries<'py>(
    py: Python<'py>,
    raw: &Bound<'py, PyList>,
) -> PyResult<Bound<'py, PyList>> {
    let accessed_key = pyo3::intern!(py, "accessed");
    let mut rows = Vec::with_capacity(raw.len());
    for item in raw.iter() {
        let item = item.cast_into::<PyDict>()?;
        let accessed: f64 = item
            .get_item(accessed_key)?
            .ok_or_else(|| PyKeyError::new_err("accessed"))?
            .extract()?;
        rows.push((if accessed.is_finite() { accessed } else { 0.0 }, item));
    }
    // Stable sorting preserves traversal order for equal times, including ±0.
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let constructor = PyModule::import(py, "sharpmod.models.model_disk_cache")?
        .getattr(pyo3::intern!(py, "CacheEntry"))?;
    let integer = PyModule::import(py, "builtins")?.getattr(pyo3::intern!(py, "int"))?;
    let payload_key = pyo3::intern!(py, "payload");
    let source_fields_key = pyo3::intern!(py, "source_fields");
    let required_keys = [
        ("path", pyo3::intern!(py, "path")),
        ("size", pyo3::intern!(py, "size")),
        ("protected", pyo3::intern!(py, "protected")),
        ("pinned", pyo3::intern!(py, "pinned")),
        ("valid_grib", pyo3::intern!(py, "valid_grib")),
        ("valid_sounding", pyo3::intern!(py, "valid_sounding")),
        ("file_count", pyo3::intern!(py, "file_count")),
    ];
    let text_defaults = [
        (pyo3::intern!(py, "model"), pyo3::intern!(py, "unknown")),
        (pyo3::intern!(py, "run"), pyo3::intern!(py, "")),
    ];
    let int_keys = [
        pyo3::intern!(py, "fxx"),
        pyo3::intern!(py, "contract_version"),
    ];
    let opt_keys = [
        pyo3::intern!(py, "member"),
        pyo3::intern!(py, "spatial"),
        pyo3::intern!(py, "source_url"),
        pyo3::intern!(py, "source_transport"),
    ];
    let mut entries = Vec::with_capacity(rows.len());
    for (accessed, item) in rows {
        let payload = item
            .get_item(payload_key)?
            .ok_or_else(|| PyKeyError::new_err("payload"))?
            .cast_into::<PyDict>()?;
        let kwargs = PyDict::new(py);
        for &(name_str, name_key) in &required_keys {
            kwargs.set_item(
                name_key,
                item.get_item(name_key)?
                    .ok_or_else(|| PyKeyError::new_err(name_str))?,
            )?;
        }
        for &(name_key, default_val) in &text_defaults {
            match payload.get_item(name_key)? {
                Some(value) => kwargs.set_item(name_key, to_py_string(&value)?)?,
                None => kwargs.set_item(name_key, default_val)?,
            }
        }
        for &name_key in &int_keys {
            kwargs.set_item(
                name_key,
                metadata_integer(py, &integer, &payload, name_key)?,
            )?;
        }
        for &name_key in &opt_keys {
            kwargs.set_item(name_key, optional_text(&payload, name_key)?)?;
        }
        let mut fields = Vec::new();
        if let Some(value) = payload.get_item(source_fields_key)? {
            if !value.is_none() {
                match value.try_iter() {
                    Ok(iter) => {
                        if let Ok(len) = value.len() {
                            fields.reserve(len);
                        }
                        for field in iter {
                            fields.push(to_py_string(&field?)?);
                        }
                    }
                    Err(error) if error.is_instance_of::<PyTypeError>(py) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        kwargs.set_item(source_fields_key, PyTuple::new(py, fields)?)?;
        kwargs.set_item(accessed_key, accessed)?;
        entries.push(constructor.call((), Some(&kwargs))?);
    }
    PyList::new(py, entries)
}

pub(super) fn maintenance_rows<'py>(cache: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
    let py = cache.py();
    let scan = cache.getattr(pyo3::intern!(py, "_entries"))?;
    // An older cache owner or a replacement scan may only accept the original
    // no-argument call. Only the built-in scan advertises the new option.
    if let Some(built_in) = cache.getattr_opt(pyo3::intern!(py, "_entries_with_payload_option"))? {
        if scan.eq(built_in)? {
            let options = PyDict::new(py);
            options.set_item(pyo3::intern!(py, "validate_payloads"), false)?;
            return Ok(scan.call((), Some(&options))?.cast_into::<PyList>()?);
        }
    }
    Ok(scan.call0()?.cast_into::<PyList>()?)
}

#[pyfunction]
fn model_cache_storage_entries<'py>(
    py: Python<'py>,
    cache: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyList>> {
    model_cache_entries(py, &maintenance_rows(cache)?)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(model_cache_entries, module)?)?;
    module.add_function(wrap_pyfunction!(model_cache_storage_entries, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests;
