//! Validate interactive sounding requests before scheduling a render worker.
use crate::hodograph::{DEFAULT_TOP_PRESSURE, FRAMES, TOP_PRESSURES, VECTOR_OPTIONS};
use pyo3::{
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString},
};
use std::collections::HashSet;

fn invalid(py: Python<'_>, message: &str) -> PyErr {
    let message = format!("The request was not valid: {message}.");
    match PyModule::import(py, "sharpmod.bridge.errors")
        .and_then(|module| module.getattr("BridgeError"))
        .and_then(|class| class.call1(("INVALID_ARGUMENT", &message, false)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(_) => pyo3::exceptions::PyValueError::new_err(message),
    }
}

fn object<'py>(value: &Bound<'py, PyAny>, name: &str) -> PyResult<Bound<'py, PyDict>> {
    value
        .clone()
        .cast_into::<PyDict>()
        .map_err(|_| invalid(value.py(), &format!("{name} must be an object")))
}

fn keys(
    params: &Bound<'_, PyDict>,
    required: &[&Bound<'_, PyString>],
    optional: &[&str],
) -> PyResult<()> {
    let py = params.py();
    for &key in required {
        if !params.contains(key)? {
            return Err(invalid(py, &format!("missing {}", key.to_str()?)));
        }
    }
    for (key, _) in params.iter() {
        let key_str = key
            .cast::<PyString>()
            .map_err(|_| invalid(py, "object keys must be text"))?
            .to_str()
            .map_err(|_| invalid(py, "object keys must be text"))?;
        let is_required = required
            .iter()
            .any(|&req| req.is(&key) || req.to_str().ok() == Some(key_str));
        if !is_required && !optional.contains(&key_str) {
            return Err(invalid(py, &format!("unexpected {key_str}")));
        }
    }
    Ok(())
}

fn integer(value: &Bound<'_, PyAny>, name: &str, low: i64, high: i64) -> PyResult<i64> {
    let error = || {
        invalid(
            value.py(),
            &format!("{name} must be an integer within [{low}, {high}]"),
        )
    };
    if value.is_instance_of::<PyBool>() || !value.is_instance_of::<PyInt>() {
        return Err(error());
    }
    let number = value.extract::<i64>().map_err(|_| error())?;
    if !(low..=high).contains(&number) {
        return Err(error());
    }
    Ok(number)
}

fn number(value: &Bound<'_, PyAny>, name: &str, low: f64, high: f64) -> PyResult<()> {
    let error = || {
        invalid(
            value.py(),
            &format!("{name} must be a finite number within [{low}, {high}]"),
        )
    };
    if value.is_instance_of::<PyBool>()
        || !(value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>())
    {
        return Err(error());
    }
    let number = value.extract::<f64>().map_err(|_| error())?;
    if !number.is_finite() || !(low..=high).contains(&number) {
        return Err(error());
    }
    Ok(())
}

fn choice<'a>(
    params: &Bound<'_, PyDict>,
    key: &Bound<'_, PyString>,
    choices: &[&'a str],
) -> PyResult<&'a str> {
    let py = params.py();
    let Some(value) = params.get_item(key)? else {
        return Ok(choices[0]);
    };
    let invalid_choice = || {
        invalid(
            py,
            &format!(
                "{} must be one of {}",
                key.to_str().unwrap_or(""),
                choices.join(", ")
            ),
        )
    };
    let text = value
        .cast::<PyString>()
        .ok()
        .and_then(|s| s.to_str().ok())
        .ok_or_else(invalid_choice)?;
    choices
        .iter()
        .copied()
        .find(|&candidate| candidate == text)
        .ok_or_else(invalid_choice)
}

#[pyfunction]
pub(crate) fn validate_sounding_view<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let input = object(value, "view")?;
    let mode_key = pyo3::intern!(py, "mode");
    let parcel_columns_key = pyo3::intern!(py, "parcelColumns");
    let reserve_locator_key = pyo3::intern!(py, "reserveLocator");
    let hodograph_key = pyo3::intern!(py, "hodograph");
    let top_pressure_key = pyo3::intern!(py, "topPressure");
    let frame_key = pyo3::intern!(py, "frame");
    let vectors_key = pyo3::intern!(py, "vectors");
    let chart_key = pyo3::intern!(py, "chart");
    let panel_key = pyo3::intern!(py, "panel");
    let time_index_key = pyo3::intern!(py, "timeIndex");
    let measure_wind_key = pyo3::intern!(py, "measureWind");
    let profile_data_key = pyo3::intern!(py, "profileData");
    let animation_range_key = pyo3::intern!(py, "animationRange");
    let drag_key = pyo3::intern!(py, "drag");
    let edits_key = pyo3::intern!(py, "edits");
    let index_key = pyo3::intern!(py, "index");
    let values_key = pyo3::intern!(py, "values");
    let u_key = pyo3::intern!(py, "u");
    let v_key = pyo3::intern!(py, "v");
    keys(
        &input,
        &[edits_key],
        &[
            "chart",
            "panel",
            "drag",
            "timeIndex",
            "mode",
            "animationRange",
            "measureWind",
            "profileData",
            "hodograph",
            "parcelColumns",
            "reserveLocator",
        ],
    )?;
    let view = PyDict::new(py);

    let mode = choice(&input, mode_key, &["severe", "winter"])?;
    view.set_item(mode_key, mode)?;
    let parcel_columns = choice(&input, parcel_columns_key, &["cape", "levels"])?;
    if mode == "severe" && parcel_columns == "levels" {
        view.set_item(parcel_columns_key, parcel_columns)?;
    }
    if let Some(value) = input.get_item(reserve_locator_key)? {
        let reserve = value
            .cast::<PyBool>()
            .map_err(|_| invalid(py, "reserveLocator must be a boolean"))?;
        if reserve.is_true() {
            view.set_item(reserve_locator_key, true)?;
        }
    }
    if let Some(value) = input.get_item(hodograph_key)? {
        let input = object(&value, "hodograph")?;
        keys(&input, &[], &["topPressure", "frame", "vectors"])?;
        let options = PyDict::new(py);
        let top = match input.get_item(top_pressure_key)? {
            Some(value) => integer(&value, "topPressure", 100, 200)? as u16,
            None => DEFAULT_TOP_PRESSURE,
        };
        if !TOP_PRESSURES.contains(&top) {
            return Err(invalid(py, "topPressure must be 100, 150, or 200 mb"));
        }
        options.set_item(top_pressure_key, top)?;
        options.set_item(frame_key, choice(&input, frame_key, &FRAMES)?)?;
        let vectors = if !input.contains(vectors_key)? && mode == "winter" {
            "none"
        } else {
            choice(&input, vectors_key, &VECTOR_OPTIONS)?
        };
        options.set_item(vectors_key, vectors)?;
        view.set_item(hodograph_key, options)?;
    }
    view.set_item(
        chart_key,
        choice(
            &input,
            chart_key,
            &["streamwiseness", "srw", "theta", "cape"],
        )?,
    )?;
    view.set_item(
        panel_key,
        choice(
            &input,
            panel_key,
            &[
                "STP STATS",
                "COND STP",
                "WINTER",
                "FIRE",
                "SHIP",
                "VROT",
                "HEIGHT CHARTS",
            ],
        )?,
    )?;
    view.set_item(
        time_index_key,
        match input.get_item(time_index_key)? {
            Some(value) => integer(&value, "timeIndex", 0, 1_000_000)?,
            None => 0,
        },
    )?;
    let measure_wind = if let Some(value) = input.get_item(measure_wind_key)? {
        value
            .cast::<PyBool>()
            .map_err(|_| invalid(py, "measureWind must be a boolean"))?
            .is_true()
    } else {
        false
    };
    if let Some(value) = input.get_item(profile_data_key)? {
        if value
            .cast::<PyBool>()
            .map_err(|_| invalid(py, "profileData must be a boolean"))?
            .is_true()
        {
            if measure_wind
                || input.contains(animation_range_key)?
                || input
                    .get_item(drag_key)?
                    .is_some_and(|drag| !drag.is_none())
            {
                return Err(invalid(
                    py,
                    "profileData accepts edits without image coordinates or wind measurements",
                ));
            }
            view.set_item(profile_data_key, true)?;
        }
    }
    if measure_wind {
        if input.contains(animation_range_key)?
            || input
                .get_item(drag_key)?
                .is_some_and(|drag| !drag.is_none())
        {
            return Err(invalid(
                py,
                "measureWind cannot be combined with drag or animationRange",
            ));
        }
        view.set_item(measure_wind_key, true)?;
    }
    if let Some(value) = input.get_item(animation_range_key)? {
        number(&value, "animationRange", 40.0, 500.0)?;
        view.set_item(animation_range_key, value)?;
    }

    // The schema above guarantees required fields; normalize into new containers
    // so neither rendering nor the caller can change the other's request.
    let edits = input.get_item(edits_key)?.unwrap();
    let edits = edits
        .cast::<PyList>()
        .map_err(|_| invalid(py, "edits must contain at most 2000 levels"))?;
    if edits.len() > 2000 {
        return Err(invalid(py, "edits must contain at most 2000 levels"));
    }
    let mut normalized_edits = Vec::with_capacity(edits.len());
    let mut seen = HashSet::with_capacity(edits.len());
    for edit in edits {
        let edit = object(&edit, "each edit")?;
        keys(&edit, &[index_key, values_key], &[])?;
        let index = integer(&edit.get_item(index_key)?.unwrap(), "index", -2, 10000)?;
        if !seen.insert(index) {
            return Err(invalid(py, "each edited level must occur once"));
        }
        let values = object(&edit.get_item(values_key)?.unwrap(), "edit values")?;
        if values.is_empty() {
            return Err(invalid(py, "edit values must be a nonempty object"));
        }
        if index < 0 {
            keys(&values, &[u_key, v_key], &[])?;
        } else {
            keys(&values, &[], &["tmpc", "dwpc", "u", "v"])?;
        }
        for (key, value) in &values {
            let field_obj = key.cast::<PyString>()?;
            let field = field_obj.to_str()?;
            let (low, high) = if matches!(field, "tmpc" | "dwpc") {
                (-150.0, 65.0)
            } else {
                (-350.0, 350.0)
            };
            number(&value, field, low, high)?;
        }
        let normalized = PyDict::new(py);
        normalized.set_item(index_key, index)?;
        normalized.set_item(values_key, values.copy()?)?;
        normalized_edits.push(normalized);
    }
    view.set_item(edits_key, PyList::new(py, normalized_edits)?)?;

    if let Some(drag) = input.get_item(drag_key)?.filter(|value| !value.is_none()) {
        let drag = object(&drag, "drag")?;
        let target_key = pyo3::intern!(py, "target");
        let x_key = pyo3::intern!(py, "x");
        let y_key = pyo3::intern!(py, "y");
        keys(&drag, &[target_key, x_key, y_key], &[])?;
        let target = drag.get_item(target_key)?.unwrap();
        let target = target
            .cast::<PyString>()
            .map_err(|_| invalid(py, "target must be text"))?;
        let target = target
            .to_str()
            .map_err(|_| invalid(py, "target must be valid Unicode text"))?
            .trim();
        if !(1..=30).contains(&target.chars().count()) {
            return Err(invalid(py, "target must be text of 1 to 30 characters"));
        }
        let (kind, level) = target
            .split_once(':')
            .ok_or_else(|| invalid(py, "unknown edit target"))?;
        if !matches!(kind, "tmpc" | "dwpc" | "wind" | "storm") {
            return Err(invalid(py, "unknown edit target"));
        }
        let index = level
            .trim()
            .parse::<i64>()
            .map_err(|_| invalid(py, "edit target needs a level"))?;
        let range = if kind == "storm" { -2..=-1 } else { 0..=10000 };
        if !range.contains(&index) {
            return Err(invalid(py, "edit target level is invalid"));
        }
        let x = drag.get_item(x_key)?.unwrap();
        let y = drag.get_item(y_key)?.unwrap();
        number(&x, "x", 0.0, 1.0)?;
        number(&y, "y", 0.0, 1.0)?;
        let normalized = PyDict::new(py);
        normalized.set_item(target_key, format!("{kind}:{index}"))?;
        normalized.set_item(x_key, x)?;
        normalized.set_item(y_key, y)?;
        view.set_item(drag_key, normalized)?;
    }
    Ok(view)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(validate_sounding_view, module)?)
}

#[cfg(test)]
mod tests;
