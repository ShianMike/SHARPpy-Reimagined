//! Select NetCDF hyperslabs before materializing arrays, then transform owned columns.
use numpy::{IntoPyArray, PyReadonlyArrayDyn, PyUntypedArrayMethods};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PySlice, PyString, PyTuple},
};

struct Npy<'py> {
    numpy: Bound<'py, PyModule>,
    float64: Bound<'py, PyAny>,
}

fn column(
    npy: &Npy<'_>,
    ds: &Bound<'_, PyAny>,
    name: &Bound<'_, PyString>,
    time: usize,
    y: usize,
    x: usize,
    stagger: Option<&str>,
) -> PyResult<Option<Vec<f64>>> {
    let py = npy.numpy.py();
    if !ds.contains(name)? {
        return Ok(None);
    }
    let array = ds.get_item(name)?;
    let dims = array.getattr(pyo3::intern!(py, "dims"))?;
    let dims_vec: Vec<Bound<'_, PyAny>> = dims.try_iter()?.collect::<PyResult<_>>()?;
    let n_dims = dims_vec.len();
    let selected = PyDict::new(py);
    for (index, dim_obj) in dims_vec.into_iter().enumerate() {
        let dim = dim_obj.cast::<PyString>()?.to_str()?;
        if dim == "Time" {
            selected.set_item(&dim_obj, time)?;
        } else if dim.starts_with("south_north") || (n_dims >= 3 && index + 2 == n_dims) {
            if stagger == Some("y") {
                selected.set_item(&dim_obj, PySlice::new(py, y as isize, y as isize + 2, 1))?;
            } else {
                selected.set_item(&dim_obj, y)?;
            }
        } else if dim.starts_with("west_east") || (n_dims >= 3 && index + 1 == n_dims) {
            if stagger == Some("x") {
                selected.set_item(&dim_obj, PySlice::new(py, x as isize, x as isize + 2, 1))?;
            } else {
                selected.set_item(&dim_obj, x)?;
            }
        }
    }
    let values = array
        .call_method1(pyo3::intern!(py, "isel"), (selected,))?
        .getattr(pyo3::intern!(py, "values"))?;
    let values_py = npy
        .numpy
        .call_method1(pyo3::intern!(py, "asarray"), (values, &npy.float64))?;
    let arr = values_py.extract::<PyReadonlyArrayDyn<'_, f64>>()?;
    let shape = arr.shape();
    if stagger.is_some() {
        if shape.len() != 2 || shape[1] != 2 {
            return Err(PyValueError::new_err(format!(
                "WRF {} stagger does not contain adjacent cells",
                name.to_str()?
            )));
        }
        let n_levels = shape[0];
        let mut out = Vec::with_capacity(n_levels);
        if let Some(slice) = arr.is_c_contiguous().then(|| arr.as_slice().ok()).flatten() {
            let (pairs, _) = slice.as_chunks::<2>();
            for &[left, right] in pairs {
                out.push(0.5 * (left + right));
            }
        } else {
            let view = arr.as_array();
            let mut iter = view.iter();
            while let (Some(&left), Some(&right)) = (iter.next(), iter.next()) {
                out.push(0.5 * (left + right));
            }
        }
        return Ok(Some(out));
    }
    if shape.len() > 1 {
        return Err(PyValueError::new_err(format!(
            "WRF {} did not select one vertical column",
            name.to_str()?
        )));
    }
    let out = if let Some(slice) = arr.is_c_contiguous().then(|| arr.as_slice().ok()).flatten() {
        slice.to_vec()
    } else {
        arr.as_array().iter().copied().collect()
    };
    Ok(Some(out))
}

#[pyfunction]
fn wrf_point_columns<'py>(
    py: Python<'py>,
    ds: &Bound<'py, PyAny>,
    lat: f64,
    lon: f64,
    valid: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let api = PyModule::import(py, "sharpmod.tools.wrf_extract")?;
    let numpy = PyModule::import(py, "numpy")?;
    let npy = Npy {
        float64: numpy.getattr(pyo3::intern!(py, "float64"))?,
        numpy,
    };
    let times = api.call_method1(pyo3::intern!(py, "_wrf_times"), (ds,))?;
    let time: usize = api
        .call_method1(pyo3::intern!(py, "_select_time_index"), (&times, valid))?
        .extract()?;
    let grid = |name: &Bound<'py, PyString>| -> PyResult<Bound<'py, PyAny>> {
        if !ds.contains(name)? {
            return Err(PyValueError::new_err(
                "WRF file lacks XLAT/XLONG coordinates",
            ));
        }
        let array = ds.get_item(name)?;
        let selected = PyDict::new(py);
        let time_key = pyo3::intern!(py, "Time");
        for dim_obj in array.getattr(pyo3::intern!(py, "dims"))?.try_iter()? {
            if dim_obj?.eq(time_key)? {
                selected.set_item(time_key, time)?;
                break;
            }
        }
        api.call_method1(
            pyo3::intern!(py, "_grid2d"),
            (array
                .call_method1(pyo3::intern!(py, "isel"), (selected,))?
                .getattr(pyo3::intern!(py, "values"))?,),
        )
    };
    let latitude = grid(pyo3::intern!(py, "XLAT"))?;
    let longitude = grid(pyo3::intern!(py, "XLONG"))?;
    let domain = PyDict::new(py);
    domain.set_item(
        pyo3::intern!(py, "boundary"),
        api.call_method1(pyo3::intern!(py, "_grid_boundary"), (&latitude, &longitude))?,
    )?;
    if !api
        .call_method1(pyo3::intern!(py, "point_in_domain"), (domain, lat, lon))?
        .is_truthy()?
    {
        return Err(PyErr::from_value(
            api.getattr(pyo3::intern!(py, "ParameterRangeError"))?
                .call1((format!(
                    "requested point ({lat:.4}, {lon:.4}) lies outside the WRF grid domain"
                ),))?,
        ));
    }
    let ((y, x), glat, glon): ((usize, usize), f64, f64) = api
        .call_method1(
            pyo3::intern!(py, "select_nearest_grid_point"),
            (latitude, longitude, lat, lon),
        )?
        .extract()?;
    let required = |name: &Bound<'_, PyString>| -> PyResult<Vec<f64>> {
        column(&npy, ds, name, time, y, x, None)?.ok_or_else(|| {
            PyValueError::new_err(format!("WRF file lacks {}", name.to_str().unwrap_or("")))
        })
    };
    let p = required(pyo3::intern!(py, "P"))?;
    let pb = required(pyo3::intern!(py, "PB"))?;
    let ph = required(pyo3::intern!(py, "PH"))?;
    let phb = required(pyo3::intern!(py, "PHB"))?;
    let t = required(pyo3::intern!(py, "T"))?;
    let q = column(&npy, ds, pyo3::intern!(py, "QVAPOR"), time, y, x, None)?;
    let u = column(&npy, ds, pyo3::intern!(py, "U"), time, y, x, Some("x"))?;
    let v = column(&npy, ds, pyo3::intern!(py, "V"), time, y, x, Some("y"))?;
    let ca = column(&npy, ds, pyo3::intern!(py, "COSALPHA"), time, y, x, None)?
        .and_then(|v| v.first().copied());
    let sa = column(&npy, ds, pyo3::intern!(py, "SINALPHA"), time, y, x, None)?
        .and_then(|v| v.first().copied());
    let n = p.len();
    if n < 2 || pb.len() != n || t.len() != n || ph.len() != n + 1 || phb.len() != n + 1 {
        return Err(PyValueError::new_err(
            "WRF pressure, temperature and geopotential levels disagree",
        ));
    }
    let cols = py.detach(move || {
        let mut pres_raw = Vec::with_capacity(n);
        for i in 0..n {
            pres_raw.push((p[i] + pb[i]) / 100.);
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| pres_raw[b].total_cmp(&pres_raw[a]));
        let q_slice = q.as_deref().filter(|q| q.len() == n);
        let wind_slices = match (&u, &v) {
            (Some(u), Some(v)) if u.len() == n && v.len() == n => {
                Some((u.as_slice(), v.as_slice()))
            }
            _ => None,
        };
        let mut out_pres = Vec::with_capacity(n);
        let mut out_hght = Vec::with_capacity(n);
        let mut out_tmpc = Vec::with_capacity(n);
        let mut out_dwpc = Vec::with_capacity(n);
        let mut out_wdir = Vec::with_capacity(n);
        let mut out_wspd = Vec::with_capacity(n);
        let clean = |v: f64| if v.is_finite() { v } else { -9999. };
        for i in order {
            let pressure = pres_raw[i];
            let height = 0.5 * ((ph[i] + phb[i]) + (ph[i + 1] + phb[i + 1])) / 9.80665;
            let temperature =
                (t[i] + 300.) * ((pressure * 100.) / 100000.).powf(287. / 1004.) - 273.15;
            let dewpoint = q_slice
                .map(|q| {
                    if !q[i].is_finite() {
                        return f64::NAN;
                    }
                    let w = q[i].max(0.);
                    let e = (w * pressure / (0.622 + w)).max(1e-6);
                    let l = (e / 6.112).ln();
                    243.04 * l / (17.625 - l)
                })
                .unwrap_or(f64::NAN);
            let (direction, speed) = if let Some((us, vs)) = wind_slices {
                let (u, v) = match (ca, sa) {
                    (Some(c), Some(s)) => (us[i] * c - vs[i] * s, us[i] * s + vs[i] * c),
                    _ => (us[i], vs[i]),
                };
                (
                    (270. - v.atan2(u).to_degrees()).rem_euclid(360.),
                    u.hypot(v) * 1.94384449,
                )
            } else {
                (f64::NAN, f64::NAN)
            };
            out_pres.push(clean(pressure));
            out_hght.push(clean(height));
            out_tmpc.push(clean(temperature));
            out_dwpc.push(clean(dewpoint));
            out_wdir.push(clean(direction));
            out_wspd.push(clean(speed));
        }
        [out_pres, out_hght, out_tmpc, out_dwpc, out_wdir, out_wspd]
    });
    let result = PyDict::new(py);
    let keys = [
        pyo3::intern!(py, "pres"),
        pyo3::intern!(py, "hght"),
        pyo3::intern!(py, "tmpc"),
        pyo3::intern!(py, "dwpc"),
        pyo3::intern!(py, "wdir"),
        pyo3::intern!(py, "wspd"),
    ];
    for (key, col) in keys.into_iter().zip(cols) {
        result.set_item(key, col.into_pyarray(py))?;
    }
    let selected = PyDict::new(py);
    selected.set_item(pyo3::intern!(py, "glat"), glat)?;
    selected.set_item(
        pyo3::intern!(py, "glon"),
        (glon + 180.).rem_euclid(360.) - 180.,
    )?;
    selected.set_item(pyo3::intern!(py, "valid"), times.get_item(time)?)?;
    PyTuple::new(py, [result, selected])
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(wrf_point_columns, module)?)
}

#[cfg(test)]
mod tests;
