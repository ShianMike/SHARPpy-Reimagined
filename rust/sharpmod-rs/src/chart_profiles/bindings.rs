//! Reuse the existing profile and chart data contracts at the Python boundary.
use super::*;
use numpy::{IntoPyArray, PyReadonlyArray1};
use pyo3::{
    exceptions::{PyAttributeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyTuple},
};

fn field<'py>(profile: &Bound<'py, PyAny>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    profile.getattr(name).or_else(|error| {
        if error.is_instance_of::<PyAttributeError>(profile.py()) {
            Ok(profile.py().None().into_bound(profile.py()))
        } else {
            Err(error)
        }
    })
}

fn vector(value: &Bound<'_, PyAny>) -> PyResult<Option<Vec<f64>>> {
    let py = value.py();
    // This is the same mask/shape boundary used by the existing Qt charts.
    let array = PyModule::import(py, "sharpmod.viz.streamwiseness")?
        .call_method1(pyo3::intern!(py, "_finite_vector"), (value, 2))?;
    if array.is_none() {
        return Ok(None);
    }
    let readonly = array.extract::<PyReadonlyArray1<'_, f64>>()?;
    Ok(Some(match readonly.as_slice() {
        Ok(slice) => slice.to_vec(),
        Err(_) => readonly.as_array().iter().copied().collect(),
    }))
}

fn surface(profile: &Bound<'_, PyAny>) -> PyResult<Option<usize>> {
    let py = profile.py();
    let value = field(profile, "sfc")?;
    if !value.is_truthy()? {
        return Ok(Some(0));
    }
    match PyModule::import(py, "builtins")?
        .getattr(pyo3::intern!(py, "int"))?
        .call1((&value,))
    {
        Ok(value) => Ok(value.extract::<usize>().ok()),
        Err(error)
            if error.is_instance_of::<PyTypeError>(py)
                || error.is_instance_of::<PyValueError>(py) =>
        {
            Ok(Some(0))
        }
        Err(error) => Err(error),
    }
}

fn winds(profile: &Bound<'_, PyAny>) -> PyResult<Option<(Vec<f64>, Vec<f64>)>> {
    let py = profile.py();
    let values = PyModule::import(py, "sharpmod.viz.streamwiseness")?
        .call_method1(pyo3::intern!(py, "_wind_components"), (profile,))?;
    let u = values.get_item(0)?;
    let v = values.get_item(1)?;
    if u.is_none() || v.is_none() {
        return Ok(None);
    }
    let u = u.extract::<PyReadonlyArray1<'_, f64>>()?;
    let v = v.extract::<PyReadonlyArray1<'_, f64>>()?;
    Ok(Some((
        match u.as_slice() {
            Ok(slice) => slice.to_vec(),
            Err(_) => u.as_array().iter().copied().collect(),
        },
        match v.as_slice() {
            Ok(slice) => slice.to_vec(),
            Err(_) => v.as_array().iter().copied().collect(),
        },
    )))
}

fn motion(profile: &Bound<'_, PyAny>, left: bool) -> PyResult<Option<[f64; 2]>> {
    let py = profile.py();
    PyModule::import(py, "sharpmod.viz.streamwiseness")?
        .call_method1(pyo3::intern!(py, "_storm_motion"), (profile, left))?
        .extract()
}

#[pyfunction]
fn height_chart_grid<'py>(
    py: Python<'py>,
    profile: &Bound<'py, PyAny>,
    max_height_m: f64,
    step_m: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let unavailable = || PyTuple::new(py, [py.None(), py.None(), py.None()]).map(Bound::into_any);
    let Some(spec) = GridSpec::new(max_height_m, step_m) else {
        return unavailable();
    };
    let Some(height) = vector(&field(profile, "hght")?)? else {
        return unavailable();
    };
    let Some(surface) = surface(profile)? else {
        return unavailable();
    };
    let Some(grid) = py.detach(|| height_grid(&height, surface, spec)) else {
        return unavailable();
    };
    PyTuple::new(
        py,
        [
            grid.samples.into_pyarray(py).into_any(),
            grid.agl.into_pyarray(py).into_any(),
            grid.valid.into_pyarray(py).into_any(),
        ],
    )
    .map(Bound::into_any)
}

#[pyfunction]
fn height_chart_interpolate<'py>(
    py: Python<'py>,
    samples: PyReadonlyArray1<'py, f64>,
    agl: PyReadonlyArray1<'py, f64>,
    valid: PyReadonlyArray1<'py, bool>,
    source: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(values) = vector(source)? else {
        return Ok(py.None().into_bound(py));
    };
    let result =
        if let (Ok(s), Ok(a), Ok(v)) = (samples.as_slice(), agl.as_slice(), valid.as_slice()) {
            if s.len().max(a.len()) <= 4096 {
                interpolate(s, a, v, &values)
            } else {
                let samples = s.to_vec();
                let agl = a.to_vec();
                let valid = v.to_vec();
                py.detach(|| interpolate(&samples, &agl, &valid, &values))
            }
        } else {
            let samples: Vec<_> = samples.as_array().iter().copied().collect();
            let agl: Vec<_> = agl.as_array().iter().copied().collect();
            let valid: Vec<_> = valid.as_array().iter().copied().collect();
            py.detach(|| interpolate(&samples, &agl, &valid, &values))
        };
    Ok(match result {
        Some(values) => values.into_pyarray(py).into_any(),
        None => py.None().into_bound(py),
    })
}

#[pyfunction]
fn height_chart_kelvin<'py>(
    py: Python<'py>,
    values: PyReadonlyArray1<'py, f64>,
) -> Bound<'py, numpy::PyArray1<f64>> {
    let values: Vec<f64> = match values.as_slice() {
        Ok(slice) => slice.to_vec(),
        Err(_) => values.as_array().iter().copied().collect(),
    };
    let converted = if values.len() <= 4096 {
        kelvin(values)
    } else {
        py.detach(|| kelvin(values))
    };
    converted.into_pyarray(py)
}

#[pyfunction(signature=(profile, use_left=false, max_height_m=12000., step_m=250.))]
fn storm_relative_wind_chart<'py>(
    py: Python<'py>,
    profile: &Bound<'py, PyAny>,
    use_left: bool,
    max_height_m: f64,
    step_m: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let none = || py.None().into_bound(py);
    let Some(spec) = GridSpec::new(max_height_m, step_m) else {
        return Ok(none());
    };
    if profile.is_none() {
        return Ok(none());
    }
    let Some(height) = vector(&field(profile, "hght")?)? else {
        return Ok(none());
    };
    let Some(surface) = surface(profile)? else {
        return Ok(none());
    };
    let Some(grid) = py.detach(|| height_grid(&height, surface, spec)) else {
        return Ok(none());
    };
    let Some((u, v)) = winds(profile)? else {
        return Ok(none());
    };
    let Some(motion) = motion(profile, use_left)? else {
        return Ok(none());
    };
    let Some(speed) = py.detach(|| storm_relative_wind(&grid, &u, &v, motion)) else {
        return Ok(none());
    };
    let kwargs = PyDict::new(py);
    kwargs.set_item(
        pyo3::intern!(py, "height_km"),
        grid.samples
            .into_iter()
            .map(|z| z / 1000.)
            .collect::<Vec<_>>()
            .into_pyarray(py),
    )?;
    let values = PyDict::new(py);
    values.set_item(pyo3::intern!(py, "srw"), speed.into_pyarray(py))?;
    kwargs.set_item(pyo3::intern!(py, "values"), values)?;
    PyModule::import(py, "sharpmod.viz.height_charts")?
        .getattr(pyo3::intern!(py, "HeightSeries"))?
        .call((), Some(&kwargs))
}

#[pyfunction(signature=(profile, use_left=false, max_height_m=6000., step_m=100.))]
fn streamwiseness_chart<'py>(
    py: Python<'py>,
    profile: &Bound<'py, PyAny>,
    use_left: bool,
    max_height_m: f64,
    step_m: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let none = || py.None().into_bound(py);
    let Some(spec) = GridSpec::new(max_height_m, step_m) else {
        return Ok(none());
    };
    if profile.is_none() {
        return Ok(none());
    }
    let Some(height) = vector(&field(profile, "hght")?)? else {
        return Ok(none());
    };
    let Some((u, v)) = winds(profile)? else {
        return Ok(none());
    };
    let Some(surface) = surface(profile)? else {
        return Ok(none());
    };
    let Some(motion) = motion(profile, use_left)? else {
        return Ok(none());
    };
    let Some(data) = py.detach(|| streamwiseness(&height, &u, &v, surface, motion, spec)) else {
        return Ok(none());
    };
    let kwargs = PyDict::new(py);
    kwargs.set_item(pyo3::intern!(py, "height_km"), data.height.into_pyarray(py))?;
    kwargs.set_item(pyo3::intern!(py, "percent"), data.percent.into_pyarray(py))?;
    kwargs.set_item(
        pyo3::intern!(py, "signed_percent"),
        data.signed.into_pyarray(py),
    )?;
    PyModule::import(py, "sharpmod.viz.streamwiseness")?
        .getattr(pyo3::intern!(py, "StreamwisenessData"))?
        .call((), Some(&kwargs))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(height_chart_grid, module)?)?;
    module.add_function(wrap_pyfunction!(height_chart_interpolate, module)?)?;
    module.add_function(wrap_pyfunction!(height_chart_kelvin, module)?)?;
    module.add_function(wrap_pyfunction!(storm_relative_wind_chart, module)?)?;
    module.add_function(wrap_pyfunction!(streamwiseness_chart, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_handle_contiguous_strided_masked_and_large_arrays() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let locals = PyDict::new(py);
            py.run(
                pyo3::ffi::c_str!(
                    r#"
import numpy as np
samples = np.array([0., 500., 1000.])
agl = np.array([0., 500., 1000.])
valid = np.array([True, True, True])
source_contig = np.array([20., 15., 10.])
source_masked = np.ma.array([20., 999., 10.], mask=[False, True, False])
samples_strided = np.array([0., -1., 500., -1., 1000.])[::2]
agl_strided = np.array([1000., 500., 0.])[::-1]
valid_strided = np.array([True, False, True, False, True])[::2]
kelvin_contig = np.array([20.0, 25.0, 30.0])
kelvin_strided = np.array([30.0, -99.0, 25.0, -99.0, 20.0])[::2]
kelvin_large = np.linspace(0.0, 30.0, 5001)
samples_large = np.linspace(0.0, 1000.0, 5001)
valid_large = np.ones(5001, dtype=bool)
"#
                ),
                None,
                Some(&locals),
            )?;

            let out_c = height_chart_interpolate(
                py,
                locals.get_item("samples")?.unwrap().extract()?,
                locals.get_item("agl")?.unwrap().extract()?,
                locals.get_item("valid")?.unwrap().extract()?,
                &locals.get_item("source_contig")?.unwrap(),
            )?;
            let vec_c: Vec<f64> = out_c.call_method0("tolist")?.extract()?;
            assert_eq!(vec_c, vec![20., 15., 10.]);

            let out_s = height_chart_interpolate(
                py,
                locals.get_item("samples_strided")?.unwrap().extract()?,
                locals.get_item("agl_strided")?.unwrap().extract()?,
                locals.get_item("valid_strided")?.unwrap().extract()?,
                &locals.get_item("source_masked")?.unwrap(),
            )?;
            let vec_s: Vec<f64> = out_s.call_method0("tolist")?.extract()?;
            assert_eq!(vec_s, vec![20., 15., 10.]);

            let out_l = height_chart_interpolate(
                py,
                locals.get_item("samples_large")?.unwrap().extract()?,
                locals.get_item("samples_large")?.unwrap().extract()?,
                locals.get_item("valid_large")?.unwrap().extract()?,
                &locals.get_item("kelvin_large")?.unwrap(),
            )?;
            let vec_l: Vec<f64> = out_l.call_method0("tolist")?.extract()?;
            assert_eq!(vec_l.len(), 5001);
            assert!((vec_l[2500] - 15.0).abs() < 1e-12);

            let kc: Vec<f64> =
                height_chart_kelvin(py, locals.get_item("kelvin_contig")?.unwrap().extract()?)
                    .call_method0("tolist")?
                    .extract()?;
            assert_eq!(kc, vec![293.15, 298.15, 303.15]);

            let ks: Vec<f64> =
                height_chart_kelvin(py, locals.get_item("kelvin_strided")?.unwrap().extract()?)
                    .call_method0("tolist")?
                    .extract()?;
            assert_eq!(ks, vec![303.15, 298.15, 293.15]);

            let kl: Vec<f64> =
                height_chart_kelvin(py, locals.get_item("kelvin_large")?.unwrap().extract()?)
                    .call_method0("tolist")?
                    .extract()?;
            assert_eq!(kl.len(), 5001);
            assert!((kl[0] - 273.15).abs() < 1e-12);

            let source_one = PyModule::import(py, "numpy")?.call_method1("array", ([1.0],))?;
            assert!(height_chart_interpolate(
                py,
                locals.get_item("samples")?.unwrap().extract()?,
                locals.get_item("agl")?.unwrap().extract()?,
                locals.get_item("valid")?.unwrap().extract()?,
                &py.None().into_bound(py),
            )?
            .is_none());
            assert!(height_chart_interpolate(
                py,
                locals.get_item("samples")?.unwrap().extract()?,
                locals.get_item("agl")?.unwrap().extract()?,
                locals.get_item("valid")?.unwrap().extract()?,
                &source_one,
            )?
            .is_none());
            assert!(height_chart_interpolate(
                py,
                locals.get_item("samples")?.unwrap().extract()?,
                locals.get_item("agl")?.unwrap().extract()?,
                locals.get_item("valid")?.unwrap().extract()?,
                &locals.get_item("kelvin_large")?.unwrap(),
            )?
            .is_none());
            Ok(())
        })
        .unwrap();
    }
}
