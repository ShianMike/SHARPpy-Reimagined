//! Reuse Classic's height-series and index providers. The wire format uses
//! kilometres AGL and two nullable measurements per height, never pixel paths.
use super::profile::finite;
use crate::{
    chart_profiles::{mover_profiles, Sample},
    hodograph::motion::pair,
};
use numpy::PyReadonlyArray1;
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};

fn series(source: &Bound<'_, PyAny>, keys: [&str; 2]) -> PyResult<Vec<Sample>> {
    if source.is_none() {
        return Ok(Vec::new());
    }
    let heights = source
        .getattr("height_km")?
        .extract::<PyReadonlyArray1<'_, f64>>()?;
    let values = source.getattr("values")?.cast_into::<PyDict>()?;
    let read = |key| -> PyResult<Vec<Option<f64>>> {
        let Some(array) = values.get_item(key)? else {
            return Ok(vec![None; heights.len()?]);
        };
        let array = array.extract::<PyReadonlyArray1<'_, f64>>()?;
        if array.len()? != heights.len()? {
            return Err(PyValueError::new_err("Mismatched height profile."));
        }
        Ok(array.as_array().iter().copied().map(finite).collect())
    };
    let a = read(keys[0])?;
    let b = read(keys[1])?;
    Ok(heights
        .as_array()
        .iter()
        .zip(a)
        .zip(b)
        .map(|((&z, a), b)| (z, a, b))
        .collect())
}

fn ship_ranges(py: Python<'_>) -> PyResult<Vec<(String, [f64; 4])>> {
    let reference = py
        .import("sharppy.databases.inset_data")?
        .call_method0("shipData")?;
    let names = reference
        .get_item("ship_xtexts")?
        .extract::<Vec<String>>()?;
    let ranges: Vec<[f64; 5]> = reference
        .get_item("ship_dist")?
        .call_method0("tolist")?
        .extract()?;
    // SHARPpy uses the outer whiskers and box edges. Column 2 isn't a
    // median (it can fall outside the box), so never draw it as one.
    Ok(names
        .into_iter()
        .zip(ranges)
        .map(|(name, [lo, a, _, b, hi])| (name, [lo, a, b, hi]))
        .collect())
}

pub(super) fn severe_data<'py>(
    profile: &Bound<'py, PyAny>,
    derived: &Bound<'py, PyAny>,
    number: &Bound<'py, PyAny>,
    data: &[Vec<f64>],
    surface: usize,
    hgz_cape: Option<f64>,
) -> PyResult<Bound<'py, PyDict>> {
    let py = profile.py();
    let result = PyDict::new(py);
    result.set_item("hgzCape", hgz_cape)?;
    for (name, field) in [
        ("ehi1", "ehi_0_1km"),
        ("ehi3", "ehi_0_3km"),
        ("vgp", "vgp"),
        ("peskov", "peskov"),
        ("mcs", "mcs_index"),
        ("moshe", "modified_sherbe"),
        ("largeHail", "lrghail"),
        ("ncape", "ncape"),
        ("lscp", "lscp"),
        ("nstp", "nstp"),
        ("dcp", "dcp"),
    ] {
        let mut value = number.call1((derived.getattr_opt(field)?,))?;
        if name == "lscp" && value.is_none() {
            value = number.call1((profile.getattr_opt("left_scp")?,))?;
        }
        result.set_item(name, value)?;
    }
    for (name, field) in [("sigSvr", "sig_severe"), ("tei", "tei")] {
        result.set_item(name, number.call1((profile.getattr_opt(field)?,))?)?;
    }
    let params = py.import("sharppy.sharptab.params")?;
    let sweat = match params.call_method1("sweat", (profile,)) {
        Ok(value) => number.call1((value,))?,
        Err(error)
            if error.is_instance_of::<pyo3::exceptions::PyArithmeticError>(py)
                || error.is_instance_of::<PyValueError>(py)
                || error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) =>
        {
            py.None().into_bound(py)
        }
        Err(error) => return Err(error),
    };
    result.set_item("sweat", sweat)?;
    result.set_item("shipRanges", ship_ranges(py)?)?;

    let sr = profile.getattr("srwind")?;
    let movers = [pair(&sr, 0)?, pair(&sr, 2)?];
    let winds = py.detach(|| mover_profiles(&data[1], &data[6], &data[7], surface, movers));
    result.set_item("streamwise", winds.streamwise)?;
    result.set_item("relative", winds.relative)?;
    let charts = py.import("sharpmod.viz.height_charts")?;
    for (name, method, keys) in [
        ("potential", "theta_profile", ["theta", "thetae"]),
        ("stepwise", "stepwise_cape_profile", ["cin", "cape"]),
    ] {
        result.set_item(
            name,
            series(&charts.call_method1(method, (profile,))?, keys)?,
        )?;
    }
    Ok(result)
}

#[cfg(test)]
pub(super) fn check_forecast(profile: &Bound<'_, PyAny>, plot: &Bound<'_, PyDict>) -> PyResult<()> {
    let py = profile.py();
    let severe = plot.get_item("severe")?.unwrap();
    let derived = py
        .import("sharpmod.viz.SPCWindow")?
        .call_method1("_derived_profile", (profile,))?;
    for (key, field) in [
        ("hgzCape", "hgz_cape"),
        ("ehi3", "ehi_0_3km"),
        ("ncape", "ncape"),
        ("dcp", "dcp"),
    ] {
        let actual: f64 = severe.get_item(key)?.extract()?;
        assert_eq!(actual, derived.getattr(field)?.extract::<f64>()?);
    }
    for (key, field) in [("sigSvr", "sig_severe"), ("tei", "tei")] {
        let actual: f64 = severe.get_item(key)?.extract()?;
        assert_eq!(actual, profile.getattr(field)?.extract::<f64>()?);
    }
    // A missing source observation is distinct from a calm surface.
    let num = py.import("sharpmod.bridge.params")?.getattr("num")?;
    let expected = num.call1((derived.getattr("nstp")?,))?;
    assert!(severe.get_item("nstp")?.eq(expected)?);
    let enriched = py.import("copy")?.call_method1("copy", (profile,))?;
    let meta = PyDict::new(py);
    meta.set_item("surface_relative_vorticity", 8.0e-5)?;
    enriched.setattr("meta", &meta)?;
    enriched.setattr("_sharpmod_prepared_derived", py.None())?;
    let updated = super::profile::sounding_plot_data(&enriched, &PyDict::new(py))?;
    let index: f64 = updated
        .get_item("severe")?
        .unwrap()
        .get_item("nstp")?
        .extract()?;
    assert!(index.is_finite());
    let source = py
        .import("sharpmod.viz.SPCWindow")?
        .call_method1("_derived_profile", (&enriched,))?;
    assert_eq!(index, source.getattr("nstp")?.extract::<f64>()?);
    let charts = py.import("sharpmod.viz.height_charts")?;
    let stream = py.import("sharpmod.viz.streamwiseness")?;
    for (key, size) in [
        ("streamwise", 61),
        ("relative", 49),
        ("potential", 49),
        ("stepwise", 17),
    ] {
        let rows: Vec<Sample> = severe.get_item(key)?.extract()?;
        assert_eq!(rows.len(), size, "{key}");
        assert_eq!(rows[0].0, 0.);
        assert!(rows.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(rows.iter().any(|row| row.1.is_some() && row.2.is_some()));
    }
    for left in [false, true] {
        let kw = PyDict::new(py);
        kw.set_item("use_left", left)?;
        let sr = charts
            .getattr("storm_relative_wind_profile")?
            .call((profile,), Some(&kw))?;
        let sw = stream
            .getattr("streamwiseness_profile")?
            .call((profile,), Some(&kw))?;
        for (key, values) in [
            ("streamwise", sw.getattr("signed_percent")?),
            ("relative", sr.getattr("values")?.get_item("srw")?),
        ] {
            let rows: Vec<Sample> = severe.get_item(key)?.extract()?;
            let expected: Vec<f64> = values.call_method0("tolist")?.extract()?;
            assert_eq!(rows.len(), expected.len());
            for ((km, right, other), value) in rows.into_iter().zip(expected) {
                let actual = if left { other } else { right };
                assert_eq!(actual, finite(value), "{key} at {km} km, use_left={left}");
            }
        }
    }
    Ok(())
}
