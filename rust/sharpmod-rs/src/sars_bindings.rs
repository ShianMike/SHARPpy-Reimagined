//! Preserve SHARPpy's analogue tuples and profile fields around native matching.

use crate::sars;
use numpy::IntoPyArray;
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyList, PyTuple},
};
use std::path::PathBuf;

#[pyfunction]
fn match_sars_hail<'py>(
    py: Python<'py>,
    database: PathBuf,
    input: [f64; 8],
) -> PyResult<Bound<'py, PyTuple>> {
    let (records, matched) = py
        .detach(move || {
            let records = sars::catalogue::hail(&database)?;
            let matched = sars::hail(&records, input);
            Ok::<_, String>((records, matched))
        })
        .map_err(PyValueError::new_err)?;
    let names = PyModule::import(py, "numpy")?.call_method1(
        pyo3::intern!(py, "array"),
        (PyList::new(
            py,
            matched.quality.iter().map(|&i| records[i].name.as_str()),
        )?,),
    )?;
    let sizes: Vec<_> = matched
        .quality
        .iter()
        .map(|&i| records[i].outcome)
        .collect();
    let probability = if matched.loose > 0 && input[1] > 0. {
        matched.probability.into_pyobject(py)?.into_any()
    } else {
        0_i32.into_pyobject(py)?.into_any()
    };
    (
        names,
        sizes.into_pyarray(py),
        matched.loose as f64,
        matched.significant as f64,
        probability,
    )
        .into_pyobject(py)
}

#[pyfunction]
fn match_sars_supercell<'py>(
    py: Python<'py>,
    database: PathBuf,
    input: [f64; 9],
) -> PyResult<Bound<'py, PyTuple>> {
    let (records, matched) = py
        .detach(move || {
            let records = sars::catalogue::supercell(&database)?;
            let matched = sars::supercell(&records, input);
            Ok::<_, String>((records, matched))
        })
        .map_err(PyValueError::new_err)?;
    let numpy = PyModule::import(py, "numpy")?;
    let array_fn = pyo3::intern!(py, "array");
    let names = numpy.call_method1(
        array_fn,
        (PyList::new(
            py,
            matched.quality.iter().map(|&i| records[i].name.as_str()),
        )?,),
    )?;
    let labels = numpy.call_method1(
        array_fn,
        (PyList::new(
            py,
            matched.quality.iter().map(|&i| {
                let raw = records[i].classification.as_str();
                let end = raw.char_indices().nth(7).map_or(raw.len(), |(idx, _)| idx);
                let prefix = &raw[..end];
                match prefix {
                    "2" => "SIGTOR",
                    "1" => "WEAKTOR",
                    "0" => "NONTOR",
                    _ => prefix,
                }
            }),
        )?,),
    )?;
    (
        names,
        labels,
        matched.loose,
        matched.significant,
        matched.probability,
    )
        .into_pyobject(py)
}

fn first(profile: &Bound<'_, PyAny>, name: &Bound<'_, pyo3::types::PyString>) -> PyResult<f64> {
    profile.getattr(name)?.get_item(0)?.extract()
}

fn empty(py: Python<'_>) -> PyResult<Bound<'_, PyTuple>> {
    (Vec::<f64>::new(), Vec::<f64>::new(), 0, 0, 0).into_pyobject(py)
}

#[pyfunction]
fn profile_sars<'py>(py: Python<'py>, profile: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let utils = PyModule::import(py, "sharppy.sharptab.utils")?;
    let params = PyModule::import(py, "sharppy.sharptab.params")?;
    let interp = PyModule::import(py, "sharppy.sharptab.interp")?;
    let thermo = PyModule::import(py, "sharppy.sharptab.thermo")?;
    let mag_fn = pyo3::intern!(py, "mag");
    let kts2ms_fn = pyo3::intern!(py, "KTS2MS");
    let ms2kts_fn = pyo3::intern!(py, "MS2KTS");
    let mut shear_ms = [0.; 3];
    let mut shear_knots = [0.; 3];
    for (i, name) in [
        pyo3::intern!(py, "sfc_6km_shear"),
        pyo3::intern!(py, "sfc_9km_shear"),
        pyo3::intern!(py, "sfc_3km_shear"),
    ]
    .into_iter()
    .enumerate()
    {
        let vector = profile.getattr(name)?;
        let magnitude = utils.call_method1(mag_fn, (vector.get_item(0)?, vector.get_item(1)?))?;
        let speed = utils.call_method1(kts2ms_fn, (magnitude,))?;
        shear_ms[i] = speed.extract()?;
        shear_knots[i] = utils.call_method1(ms2kts_fn, (speed,))?.extract()?;
    }
    let temperature: f64 = interp
        .call_method1(pyo3::intern!(py, "temp"), (profile, 500.))?
        .extract()?;
    let lapse: f64 = params
        .call_method1(pyo3::intern!(py, "lapse_rate"), (profile, 700., 500., true))?
        .extract()?;
    let mu = profile.getattr(pyo3::intern!(py, "mupcl"))?;
    let ml = profile.getattr(pyo3::intern!(py, "mlpcl"))?;
    let bplus_attr = pyo3::intern!(py, "bplus");
    let mu_cape = mu.getattr(bplus_attr)?.extract()?;
    let ml_cape = ml.getattr(bplus_attr)?.extract()?;
    let lcl = ml.getattr(pyo3::intern!(py, "lclhght"))?.extract()?;
    let ratio = thermo
        .call_method1(
            pyo3::intern!(py, "mixratio"),
            (
                mu.getattr(pyo3::intern!(py, "pres"))?,
                mu.getattr(pyo3::intern!(py, "dwpc"))?,
            ),
        )?
        .extract()?;
    let hail = [
        ratio,
        mu_cape,
        temperature,
        lapse,
        shear_ms[0],
        shear_ms[1],
        shear_ms[2],
        first(profile, pyo3::intern!(py, "right_srh3km"))?,
    ];
    let supercell = [
        ml_cape,
        lcl,
        temperature,
        lapse,
        shear_knots[0],
        first(profile, pyo3::intern!(py, "right_srh1km"))?,
        shear_knots[2],
        shear_knots[1],
        hail[7],
    ];
    let mut hail_left = hail;
    hail_left[7] = -first(profile, pyo3::intern!(py, "left_srh3km"))?;
    let mut supercell_left = supercell;
    supercell_left[5] = -first(profile, pyo3::intern!(py, "left_srh1km"))?;
    supercell_left[8] = hail_left[7];

    let result = PyDict::new(py);
    result.set_item(
        pyo3::intern!(py, "ship"),
        crate::display_bindings::ship(py, profile)?,
    )?;
    result.set_item(pyo3::intern!(py, "hail_database"), "sars_hail.txt")?;
    result.set_item(
        pyo3::intern!(py, "supercell_database"),
        "sars_supercell.txt",
    )?;
    let right_matches_key = pyo3::intern!(py, "right_matches");
    let left_matches_key = pyo3::intern!(py, "left_matches");
    let right_super_key = pyo3::intern!(py, "right_supercell_matches");
    let left_super_key = pyo3::intern!(py, "left_supercell_matches");
    let directory = PyModule::import(py, "sharppy.databases.sars")?
        .getattr(pyo3::intern!(py, "__file__"))
        .and_then(|file| file.extract::<PathBuf>())
        .ok()
        .and_then(|file| file.parent().map(|parent| parent.to_path_buf()));
    if let Some(directory) = directory {
        let hail_path = directory.join("sars_hail.txt");
        let super_path = directory.join("sars_supercell.txt");
        result.set_item(
            right_matches_key,
            match_sars_hail(py, hail_path.clone(), hail).or_else(|_| empty(py))?,
        )?;
        result.set_item(
            left_matches_key,
            match_sars_hail(py, hail_path, hail_left).or_else(|_| empty(py))?,
        )?;
        result.set_item(
            right_super_key,
            match_sars_supercell(py, super_path.clone(), supercell).or_else(|_| empty(py))?,
        )?;
        result.set_item(
            left_super_key,
            match_sars_supercell(py, super_path, supercell_left).or_else(|_| empty(py))?,
        )?;
    } else {
        for name in [
            right_matches_key,
            left_matches_key,
            right_super_key,
            left_super_key,
        ] {
            result.set_item(name, empty(py)?)?;
        }
    }
    let is_left = profile
        .getattr(pyo3::intern!(py, "latitude"))?
        .extract::<f64>()?
        < 0.;
    result.set_item(
        pyo3::intern!(py, "matches"),
        result
            .get_item(if is_left {
                left_matches_key
            } else {
                right_matches_key
            })?
            .unwrap(),
    )?;
    result.set_item(
        pyo3::intern!(py, "supercell_matches"),
        result
            .get_item(if is_left {
                left_super_key
            } else {
                right_super_key
            })?
            .unwrap(),
    )?;
    Ok(result)
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(match_sars_hail, module)?)?;
    module.add_function(wrap_pyfunction!(match_sars_supercell, module)?)?;
    module.add_function(wrap_pyfunction!(profile_sars, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supercell_and_hail_bindings_preserve_prefix_labels_and_zero_cape() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let hail_path = std::env::temp_dir().join(format!(
            "sharpmod-sars-bind-hail-{}-{nonce}.txt",
            std::process::id()
        ));
        let sup_path = std::env::temp_dir().join(format!(
            "sharpmod-sars-bind-sup-{}-{nonce}.txt",
            std::process::id()
        ));
        let hail_text = "\
DATE ID HAIL MIXR CAPE T500 unused LR unused SHR3 SHR6 SHR9 SRH3
99050300.OUN 2.50 1 15.0 1000 -9.0 0 7.0 0 18.0 20.0 25.0 300.0
99050301.OUN 1.00 1 15.0 1000 -9.0 0 7.0 0 18.0 20.0 25.0 300.0
";
        let sup_text = "\
DATE CAT unused MLCAPE unused MLLCL SRH1 SHR6 unused T500 unused LR SHR3 SHR9 SRH3
99050300.OUN 2 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
99050301.OUN 1 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
99050302.OUN 0 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
99050303.OUN 123456789 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
";
        std::fs::write(&hail_path, hail_text).unwrap();
        std::fs::write(&sup_path, sup_text).unwrap();

        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let hail_res = match_sars_hail(
                py,
                hail_path.clone(),
                [15.0, 0.0, -9.0, 7.0, 20.0, 25.0, 18.0, 300.0],
            )?;
            assert_eq!(hail_res.get_item(4)?.extract::<i32>()?, 0);

            let sup_res = match_sars_supercell(
                py,
                sup_path.clone(),
                [2000.0, 900.0, -9.0, 7.0, 40.0, 200.0, 30.0, 50.0, 250.0],
            )?;
            let labels: Vec<String> = sup_res.get_item(1)?.call_method0("tolist")?.extract()?;
            assert_eq!(labels, vec!["SIGTOR", "WEAKTOR", "NONTOR", "1234567"]);
            Ok(())
        })
        .unwrap();
        std::fs::remove_file(&hail_path).unwrap();
        std::fs::remove_file(&sup_path).unwrap();
    }
}
