use super::*;
use numpy::{ndarray::Array2, IntoPyArray, PyReadonlyArray1};
#[pyfunction]
#[allow(clippy::too_many_arguments)] // Match the cached-point/provider constructor boundary.
#[pyo3(name="hrrr_zarr_point_dataset",signature=(levels,columns,selected_lat,selected_lon,run,requested_lat,requested_lon,surface=None))]
pub(super) fn point_dataset<'py>(
    py: Python<'py>,
    levels: &Bound<'py, PyAny>,
    columns: &Bound<'py, PyDict>,
    selected_lat: f64,
    selected_lon: f64,
    run: &Bound<'py, PyAny>,
    requested_lat: f64,
    requested_lon: f64,
    surface: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let np = PyModule::import(py, "numpy")?;
    let float64 = np.getattr(pyo3::intern!(py, "float64"))?;
    let asarray = pyo3::intern!(py, "asarray");
    let array = np.call_method1(asarray, (levels, &float64))?;
    let levels_ro = array.extract::<PyReadonlyArray1<'_, f64>>()?;
    let levels: Vec<f64> = if let Ok(slice) = levels_ro.as_slice() {
        slice.to_vec()
    } else {
        levels_ro.as_array().iter().copied().collect()
    };
    let mut order: Vec<_> = (0..levels.len()).collect();
    order.sort_by(|&a, &b| levels[b].total_cmp(&levels[a]));
    let mut data = std::collections::HashMap::with_capacity(columns.len());
    for (key, value) in columns.iter() {
        let key: String = key.extract()?;
        if value.is_none() {
            continue;
        }
        let value = np.call_method1(asarray, (value, &float64))?;
        let values_ro = value.extract::<PyReadonlyArray1<'_, f64>>()?;
        let ordered = if let Ok(slice) = values_ro.as_slice() {
            if slice.len() != levels.len() {
                return Err(error(py, "HRRR Zarr column lengths disagree"));
            }
            order.iter().map(|&i| slice[i]).collect::<Vec<_>>()
        } else {
            let values = values_ro.as_array();
            if values.len() != levels.len() {
                return Err(error(py, "HRRR Zarr column lengths disagree"));
            }
            order.iter().map(|&i| values[i]).collect::<Vec<_>>()
        };
        data.insert(key, ordered);
    }
    if ["HGT", "TMP", "UGRD", "VGRD"]
        .iter()
        .any(|&key| !data.contains_key(key))
    {
        return Err(error(
            py,
            "HRRR Zarr point is missing a required sounding column",
        ));
    }
    if !data.contains_key("RH") && !data.contains_key("SPFH") {
        return Err(error(
            py,
            "HRRR Zarr point is missing RH and specific humidity",
        ));
    }
    let py_float = py.get_type::<pyo3::types::PyFloat>();
    let surface_value = |name: &Bound<'py, PyString>| -> PyResult<f64> {
        Ok(surface
            .map(|s| s.get_item(name))
            .transpose()?
            .flatten()
            .filter(|v| !v.is_none())
            .map(|v| py_float.call1((v,)).and_then(|v| v.extract::<f64>()))
            .transpose()?
            .unwrap_or(f64::NAN))
    };
    let mut ground = [
        surface_value(pyo3::intern!(py, "PRES"))? / 100.,
        surface_value(pyo3::intern!(py, "HGT"))?,
        surface_value(pyo3::intern!(py, "TMP"))? - 273.15,
        surface_value(pyo3::intern!(py, "DPT"))? - 273.15,
        surface_value(pyo3::intern!(py, "UGRD"))?,
        surface_value(pyo3::intern!(py, "VGRD"))?,
    ];
    let transformed = py.detach(move || {
        let valid = |v: f64| v.is_finite() && v != -9999.;
        let clean = |v: f64| if v.is_finite() { v } else { -9999. };
        let valid_at = |col: Option<&[f64]>, i: usize| {
            col.map(|c| c[i]).filter(|&v| valid(v)).unwrap_or(f64::NAN)
        };
        let reference = crate::wind_reference::Reference::lambert(38.5, 38.5, -97.5).unwrap();
        if valid(ground[4]) && valid(ground[5]) {
            (ground[4], ground[5]) = reference.rotate(ground[4], ground[5], selected_lon);
        }
        let tmp_col = data.get("TMP").map(Vec::as_slice);
        let rh_col = data.get("RH").map(Vec::as_slice);
        let spfh_col = data.get("SPFH").map(Vec::as_slice);
        let hgt_col = data.get("HGT").map(Vec::as_slice);
        let ugrd_col = data.get("UGRD").map(Vec::as_slice);
        let vgrd_col = data.get("VGRD").map(Vec::as_slice);
        let vvel_col = data.get("VVEL").map(Vec::as_slice);

        let levels: Vec<_> = order.iter().map(|&i| levels[i]).collect();
        let n = levels.len();
        let mut values: [Vec<f64>; 9] = std::array::from_fn(|_| Vec::with_capacity(n));
        for (i, &p) in levels.iter().enumerate() {
            let t = valid_at(tmp_col, i) - 273.15;
            let td = if let Some(humidity) = rh_col {
                let rh = humidity[i];
                if valid(t) && valid(rh) {
                    let g = (rh.clamp(1e-3, 100.) / 100.).ln() + 17.625 * t / (243.04 + t);
                    243.04 * g / (17.625 - g)
                } else {
                    f64::NAN
                }
            } else {
                let q = valid_at(spfh_col, i);
                if valid(t) && valid(q) {
                    let e = q * p / (0.622 + 0.378 * q);
                    let l = (e.max(1e-6) / 6.112).ln();
                    243.04 * l / (17.625 - l)
                } else {
                    f64::NAN
                }
            };
            let u = valid_at(ugrd_col, i);
            let v = valid_at(vgrd_col, i);
            let (u, v) = if valid(u) && valid(v) {
                reference.rotate(u, v, selected_lon)
            } else {
                (f64::NAN, f64::NAN)
            };
            values[0].push(clean(p));
            values[1].push(clean(valid_at(hgt_col, i)));
            values[2].push(clean(t));
            values[3].push(clean(td));
            values[4].push(clean((270. - v.atan2(u).to_degrees()).rem_euclid(360.)));
            values[5].push(clean(u.hypot(v) * 1.94384449));
            values[6].push(clean(valid_at(vvel_col, i)));
            values[7].push(clean(u));
            values[8].push(clean(v));
        }
        let ground = crate::model_surface::GroundLevel::verified(ground, Some(-9999.));
        let (values, removed) = if let Some(ground) = ground {
            let merged = crate::model_surface::merge(values, ground, -9999.);
            (merged.columns, merged.removed)
        } else {
            (values, 0)
        };
        let vorticity = data.get("ABSV").and_then(|absv| {
            levels
                .iter()
                .zip(absv)
                .find(|(p, v)| ground.is_none_or(|g| **p <= g.pressure()) && valid(**v))
                .map(|(_, v)| *v - 2. * 7.2921159e-5 * selected_lat.to_radians().sin())
        });
        (values, removed, ground.is_some(), vorticity)
    });
    let (columns, removed, merged, vorticity) = transformed;
    let count = columns[0].len();
    let mut flat = Vec::with_capacity(9 * count);
    for col in &columns {
        flat.extend_from_slice(col);
    }
    let matrix = Array2::from_shape_vec((9, count), flat).map_err(|e| error(py, e.to_string()))?;
    let decoded = PyModule::import(py, "sharpmod.backends.grib")?
        .getattr(pyo3::intern!(py, "DecodedPoint"))?
        .call1((
            matrix.into_pyarray(py),
            selected_lat,
            selected_lon,
            vorticity,
            merged,
            removed,
        ))?;
    let utc = PyModule::import(py, "datetime")?
        .getattr(pyo3::intern!(py, "timezone"))?
        .getattr(pyo3::intern!(py, "utc"))?;
    let run = if run.getattr(pyo3::intern!(py, "tzinfo"))?.is_none() {
        let kw = PyDict::new(py);
        kw.set_item(pyo3::intern!(py, "tzinfo"), utc)?;
        run.call_method(pyo3::intern!(py, "replace"), (), Some(&kw))?
    } else {
        run.call_method1(pyo3::intern!(py, "astimezone"), (utc,))?
    };
    let fields = PyDict::new(py);
    fields.set_item(pyo3::intern!(py, "decoded"), decoded)?;
    fields.set_item(pyo3::intern!(py, "requested_lat"), requested_lat)?;
    fields.set_item(pyo3::intern!(py, "requested_lon"), requested_lon)?;
    fields.set_item(pyo3::intern!(py, "run_time"), &run)?;
    fields.set_item(pyo3::intern!(py, "valid_time"), run)?;
    PyModule::import(py, "sharpmod.providers.hrrr_zarr")?
        .getattr(pyo3::intern!(py, "HrrrZarrPointDataset"))?
        .call((), Some(&fields))
}
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(point_dataset, module)?)
}
