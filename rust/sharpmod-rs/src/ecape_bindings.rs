//! One owned-buffer boundary; ECAPE workspace calculations release the GIL.

use crate::{
    ecape::{parcel_values, ParcelBounds},
    profile_input::{column, masked_number},
};
use numpy::PyReadonlyArray1;
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};

#[pyfunction]
fn ecape_building_blocks<'py>(
    py: Python<'py>,
    pressure: PyReadonlyArray1<'py, f64>,
    height: PyReadonlyArray1<'py, f64>,
    temperature: PyReadonlyArray1<'py, f64>,
    dewpoint: PyReadonlyArray1<'py, f64>,
    u: PyReadonlyArray1<'py, f64>,
    v: PyReadonlyArray1<'py, f64>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let columns = [pressure, height, temperature, dewpoint, u, v]
        .map(|column| column.as_slice().map(<[f64]>::to_vec));
    let [p, z, t, td, u, v] = columns;
    let columns = [p?, z?, t?, td?, u?, v?];
    let blocks = py
        .detach(move || crate::ecape::building_blocks(columns))
        .map_err(PyValueError::new_err)?;
    let Some(blocks) = blocks else {
        return Ok(None);
    };
    let result = PyDict::new(py);
    result.set_item("cape", blocks.cape)?;
    result.set_item("ncape", blocks.ncape)?;
    result.set_item("sr_wind", blocks.sr_wind)?;
    result.set_item("el_z", blocks.el_z)?;
    Ok(Some(result))
}

#[pyfunction]
fn parcel_table_ecape<'py>(
    py: Python<'py>,
    prof: &Bound<'py, PyAny>,
    parcel_attrs: Vec<String>,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    if prof.is_none() {
        return Ok(result);
    }
    let masked = PyModule::import(py, "numpy.ma")?;
    let mut keys = Vec::new();
    let mut parcels = Vec::new();
    for key in parcel_attrs {
        let Some(parcel) = prof.getattr_opt(key.as_str())? else {
            continue;
        };
        let read = |field| -> PyResult<f64> {
            let Some(value) = parcel.getattr_opt(field)? else {
                return Ok(f64::NAN);
            };
            Ok(masked_number(&value, &masked)?.unwrap_or(f64::NAN))
        };
        keys.push(key);
        parcels.push(ParcelBounds {
            cape: read("bplus")?,
            lfc_agl: read("lfchght")?,
            el_agl: read("elhght")?,
        });
    }
    if parcels.is_empty() {
        return Ok(result);
    }

    let prepare = PyModule::import(py, "sharpmod.backends._common")?.getattr("prepare_1d")?;
    let columns = ["pres", "hght", "tmpc", "dwpc", "u", "v"].map(|name| {
        prof.getattr(name)
            .and_then(|value| column(&prepare, &value, name))
    });
    let [p, z, t, td, u, v] = columns;
    let columns = [p?, z?, t?, td?, u?, v?];
    let surface = prof.getattr("sfc")?.extract()?;
    let missing = prof.getattr("missing")?.extract()?;
    let values = py.detach(move || {
        parcel_values(
            columns.each_ref().map(Vec::as_slice),
            surface,
            missing,
            &parcels,
        )
    });
    for (key, value) in keys.into_iter().zip(values) {
        result.set_item(key, value)?;
    }
    Ok(result)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ecape_building_blocks, module)?)?;
    module.add_function(wrap_pyfunction!(parcel_table_ecape, module)?)
}
