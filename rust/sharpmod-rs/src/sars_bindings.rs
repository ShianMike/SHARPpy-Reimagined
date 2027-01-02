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
    let masked = profile.py().import("numpy.ma")?;
    Ok(
        crate::profile_input::masked_number(&profile.getattr(name)?.get_item(0)?, &masked)?
            .unwrap_or(f64::NAN),
    )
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
    let masked = PyModule::import(py, "numpy.ma")?;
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
        if let Some(speed) = crate::profile_input::masked_number(&speed, &masked)? {
            shear_ms[i] = speed;
            shear_knots[i] = utils.call_method1(ms2kts_fn, (speed,))?.extract()?;
        } else {
            shear_ms[i] = f64::NAN;
            shear_knots[i] = f64::NAN;
        }
    }
    let (temperature, lapse) = {
        let _numerics = crate::profile_input::SharppyNumerics::enter(py)?;
        let temperature = interp.call_method1(pyo3::intern!(py, "temp"), (profile, 500.))?;
        let lapse =
            params.call_method1(pyo3::intern!(py, "lapse_rate"), (profile, 700., 500., true))?;
        (
            crate::profile_input::masked_number(&temperature, &masked)?.unwrap_or(f64::NAN),
            crate::profile_input::masked_number(&lapse, &masked)?.unwrap_or(f64::NAN),
        )
    };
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
    use pyo3::types::PyInt;

    struct TempPath(PathBuf);
    impl Drop for TempPath {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn supercell_and_hail_bindings_preserve_prefix_labels_and_zero_cape() {
        let _sars_guard = sars::catalogue::lock_test();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let hail_file = TempPath(std::env::temp_dir().join(format!(
            "sharpmod-sars-bind-hail-{}-{nonce}.txt",
            std::process::id()
        )));
        let sup_file = TempPath(std::env::temp_dir().join(format!(
            "sharpmod-sars-bind-sup-{}-{nonce}.txt",
            std::process::id()
        )));
        let hail_text = "\
DATE ID HAIL CAPE MIXR T500 unused LR unused SHR3 SHR6 SHR9 SRH3
99050300.OUN 1 2.50 0 15.0 -9.0 0 7.0 0 18.0 20.0 25.0 300.0
99050301.OUN 1 1.00 0 15.0 -9.0 0 7.0 0 18.0 20.0 25.0 300.0
99050302.OUN 1 2.75 1000 15.0 -9.0 0 7.0 0 18.0 20.0 25.0 300.0
99050303.OUN 1 1.25 1000 15.0 -9.0 0 7.0 0 18.0 20.0 25.0 300.0
";
        let sup_text = "\
DATE CAT unused MLCAPE unused MLLCL SRH1 SHR6 unused T500 unused LR SHR3 SHR9 SRH3
99050300.OUN 2 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
99050301.OUN 1 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
99050302.OUN 0 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
99050303.OUN 123456789 0 2000 0 900 200.0 40.0 0 -9.0 0 7.0 30.0 50.0 250.0
";
        std::fs::write(&hail_file.0, hail_text).unwrap();
        std::fs::write(&sup_file.0, sup_text).unwrap();

        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            // Zero-CAPE matches two records loosely yet must still return exact integer 0 probability.
            let hail_zero = match_sars_hail(
                py,
                hail_file.0.clone(),
                [15.0, 0.0, -9.0, 7.0, 20.0, 25.0, 18.0, 300.0],
            )?;
            let zero_names: Vec<String> =
                hail_zero.get_item(0)?.call_method0("tolist")?.extract()?;
            let zero_sizes: Vec<f64> = hail_zero.get_item(1)?.call_method0("tolist")?.extract()?;
            assert_eq!(zero_names, vec!["99050300.OUN", "99050301.OUN"]);
            assert_eq!(zero_sizes, vec![2.5, 1.0]);
            assert_eq!(hail_zero.get_item(2)?.extract::<f64>()?, 2.0);
            assert_eq!(hail_zero.get_item(3)?.extract::<f64>()?, 1.0);
            let zero_prob = hail_zero.get_item(4)?;
            assert!(zero_prob.is_instance_of::<PyInt>());
            assert_eq!(zero_prob.extract::<i32>()?, 0);

            // Positive CAPE returns full matching record payloads and fractional probability.
            let hail_pos = match_sars_hail(
                py,
                hail_file.0.clone(),
                [15.0, 1000.0, -9.0, 7.0, 20.0, 25.0, 18.0, 300.0],
            )?;
            let pos_names: Vec<String> = hail_pos.get_item(0)?.call_method0("tolist")?.extract()?;
            let pos_sizes: Vec<f64> = hail_pos.get_item(1)?.call_method0("tolist")?.extract()?;
            assert_eq!(pos_names, vec!["99050302.OUN", "99050303.OUN"]);
            assert_eq!(pos_sizes, vec![2.75, 1.25]);
            assert_eq!(hail_pos.get_item(2)?.extract::<f64>()?, 2.0);
            assert_eq!(hail_pos.get_item(3)?.extract::<f64>()?, 1.0);
            assert!((hail_pos.get_item(4)?.extract::<f64>()? - 0.5).abs() < 1e-12);

            // Unmatched / NaN inputs return empty arrays and zero probability.
            let hail_nan = match_sars_hail(
                py,
                hail_file.0.clone(),
                [15.0, f64::NAN, -9.0, 7.0, 20.0, 25.0, 18.0, 300.0],
            )?;
            assert!(hail_nan
                .get_item(0)?
                .call_method0("tolist")?
                .extract::<Vec<String>>()?
                .is_empty());
            assert!(hail_nan
                .get_item(1)?
                .call_method0("tolist")?
                .extract::<Vec<f64>>()?
                .is_empty());
            assert_eq!(hail_nan.get_item(2)?.extract::<f64>()?, 0.0);
            assert_eq!(hail_nan.get_item(3)?.extract::<f64>()?, 0.0);
            assert!(hail_nan.get_item(4)?.is_instance_of::<PyInt>());
            assert_eq!(hail_nan.get_item(4)?.extract::<i32>()?, 0);

            let sup_res = match_sars_supercell(
                py,
                sup_file.0.clone(),
                [2000.0, 900.0, -9.0, 7.0, 40.0, 200.0, 30.0, 50.0, 250.0],
            )?;
            let names: Vec<String> = sup_res.get_item(0)?.call_method0("tolist")?.extract()?;
            let labels: Vec<String> = sup_res.get_item(1)?.call_method0("tolist")?.extract()?;
            assert_eq!(
                names,
                vec![
                    "99050300.OUN",
                    "99050301.OUN",
                    "99050302.OUN",
                    "99050303.OUN"
                ]
            );
            assert_eq!(labels, vec!["SIGTOR", "WEAKTOR", "NONTOR", "1234567"]);
            assert_eq!(sup_res.get_item(2)?.extract::<usize>()?, 4);
            assert_eq!(sup_res.get_item(3)?.extract::<usize>()?, 3);
            assert!((sup_res.get_item(4)?.extract::<f64>()? - 0.75).abs() < 1e-12);

            let sup_nan = match_sars_supercell(
                py,
                sup_file.0.clone(),
                [f64::NAN, 900.0, -9.0, 7.0, 40.0, 200.0, 30.0, 50.0, 250.0],
            )?;
            assert!(sup_nan
                .get_item(0)?
                .call_method0("tolist")?
                .extract::<Vec<String>>()?
                .is_empty());
            assert!(sup_nan
                .get_item(1)?
                .call_method0("tolist")?
                .extract::<Vec<String>>()?
                .is_empty());
            assert_eq!(sup_nan.get_item(2)?.extract::<usize>()?, 0);
            assert_eq!(sup_nan.get_item(3)?.extract::<usize>()?, 0);
            assert_eq!(sup_nan.get_item(4)?.extract::<f64>()?, 0.0);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn profile_sars_populates_hemisphere_matches_and_missing_database_fallbacks() {
        let _guard = crate::lock_python_backend_test();
        let _sars_guard = sars::catalogue::lock_test();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = TempDir(
            std::env::temp_dir().join(format!("sharpmod-sars-prof-{}-{nonce}", std::process::id())),
        );
        std::fs::create_dir_all(&dir.0).unwrap();
        let hail_text = "\
DATE ID HAIL CAPE MIXR T500 unused LR unused SHR3 SHR6 SHR9 SRH3
99050300.OUN 1 2.50 1000 13.9 -12.0 0 6.9 0 14.5 25.7 29.1 300.0
99050301.OUN 1 1.00 1000 13.9 -12.0 0 6.9 0 14.5 25.7 29.1 300.0
";
        let sup_text = "\
DATE CAT unused MLCAPE unused MLLCL SRH1 SHR6 unused T500 unused LR SHR3 SHR9 SRH3
99050300.OUN 2 0 2000 0 900 200.0 50.0 0 -12.0 0 6.9 28.3 56.6 300.0
99050301.OUN 0 0 2000 0 900 200.0 50.0 0 -12.0 0 6.9 28.3 56.6 300.0
";
        let marker_path = dir.0.join("__init__.py");
        std::fs::write(&marker_path, "").unwrap();
        std::fs::write(dir.0.join("sars_hail.txt"), hail_text).unwrap();
        std::fs::write(dir.0.join("sars_supercell.txt"), sup_text).unwrap();

        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let locals = PyDict::new(py);
            locals.set_item("marker_path", marker_path.to_string_lossy().as_ref())?;
            py.run(
                pyo3::ffi::c_str!(
                    r#"
import numpy as np
from types import SimpleNamespace
from sharppy.sharptab import profile

p = np.array([1000., 950., 900., 850., 800., 700., 600., 500., 400., 300., 200., 100.])
h = np.array([100., 500., 950., 1450., 2000., 3100., 4300., 5700., 7300., 9200., 12000., 16000.])
t = np.array([25., 22., 19., 16., 13., 6., -2., -12., -25., -38., -52., -65.])
d = t - np.array([4., 4., 5., 7., 8., 10., 10., 12., 15., 15., 15., 15.])
prof = profile.create_profile(
    profile='default',
    pres=p,
    hght=h,
    tmpc=t,
    dwpc=d,
    wdir=np.linspace(150., 280., len(p)),
    wspd=np.linspace(10., 95., len(p)),
    missing=-9999.,
    latitude=35.0,
)
prof.mupcl = SimpleNamespace(bplus=1000.0, pres=950.0, dwpc=18.0)
prof.mlpcl = SimpleNamespace(bplus=2000.0, lclhght=900.0)
prof.sfc_6km_shear = (30.0, 40.0)
prof.sfc_9km_shear = (40.0, 40.0)
prof.sfc_3km_shear = (20.0, 20.0)
prof.right_srh3km = (300.0, 0.0, 0.0)
prof.left_srh3km = (300.0, 0.0, 0.0)
prof.right_srh1km = (200.0, 0.0, 0.0)
prof.left_srh1km = (300.0, 0.0, 0.0)
"#
                ),
                None,
                Some(&locals),
            )?;

            let sars_mod = PyModule::import(py, "sharppy.databases.sars")?;
            let orig_file = sars_mod.getattr("__file__")?;
            sars_mod.setattr("__file__", locals.get_item("marker_path")?.unwrap())?;
            let res: PyResult<()> = (|| {
                let prof = locals.get_item("prof")?.unwrap();
                let north = profile_sars(py, &prof)?;
                assert_eq!(
                    north
                        .get_item("hail_database")?
                        .unwrap()
                        .extract::<String>()?,
                    "sars_hail.txt"
                );
                assert_eq!(
                    north
                        .get_item("supercell_database")?
                        .unwrap()
                        .extract::<String>()?,
                    "sars_supercell.txt"
                );
                assert!(north
                    .get_item("matches")?
                    .unwrap()
                    .is(north.get_item("right_matches")?.unwrap()));
                assert!(north
                    .get_item("supercell_matches")?
                    .unwrap()
                    .is(north.get_item("right_supercell_matches")?.unwrap()));
                assert_eq!(
                    north
                        .get_item("right_matches")?
                        .unwrap()
                        .get_item(0)?
                        .call_method0("tolist")?
                        .extract::<Vec<String>>()?,
                    vec!["99050300.OUN", "99050301.OUN"]
                );
                assert!(north
                    .get_item("left_matches")?
                    .unwrap()
                    .get_item(0)?
                    .call_method0("tolist")?
                    .extract::<Vec<String>>()?
                    .is_empty());
                assert_eq!(
                    north
                        .get_item("right_matches")?
                        .unwrap()
                        .get_item(2)?
                        .extract::<f64>()?,
                    2.0
                );
                assert_eq!(
                    north
                        .get_item("right_supercell_matches")?
                        .unwrap()
                        .get_item(2)?
                        .extract::<usize>()?,
                    2
                );
                assert_eq!(
                    north
                        .get_item("left_supercell_matches")?
                        .unwrap()
                        .get_item(2)?
                        .extract::<usize>()?,
                    0
                );

                prof.setattr("latitude", -35.0)?;
                let south = profile_sars(py, &prof)?;
                assert!(south
                    .get_item("matches")?
                    .unwrap()
                    .is(south.get_item("left_matches")?.unwrap()));
                assert!(south
                    .get_item("supercell_matches")?
                    .unwrap()
                    .is(south.get_item("left_supercell_matches")?.unwrap()));

                // Without the 500 hPa temperature, neither catalogue can match.
                let shallow = py.import("copy")?.call_method1("copy", (&prof,))?;
                let upper = py
                    .import("numpy")?
                    .call_method1("less", (prof.getattr("pres")?, 600.))?;
                let ma = py.import("numpy.ma")?;
                for name in ["tmpc", "vtmp"] {
                    shallow.setattr(
                        name,
                        ma.call_method1("masked_where", (&upper, prof.getattr(name)?))?,
                    )?;
                }
                let unmatched = profile_sars(py, &shallow)?;
                for key in ["right_matches", "right_supercell_matches"] {
                    let matches = unmatched.get_item(key)?.unwrap();
                    assert_eq!(matches.get_item(0)?.len()?, 0);
                    assert_eq!(matches.get_item(2)?.extract::<f64>()?, 0.);
                }

                sars_mod.setattr("__file__", py.None())?;
                let empty_res = profile_sars(py, &prof)?;
                for key in [
                    "right_matches",
                    "left_matches",
                    "right_supercell_matches",
                    "left_supercell_matches",
                    "matches",
                    "supercell_matches",
                ] {
                    let tup = empty_res.get_item(key)?.unwrap();
                    assert!(tup.get_item(0)?.extract::<Vec<f64>>()?.is_empty());
                    assert!(tup.get_item(1)?.extract::<Vec<f64>>()?.is_empty());
                    assert_eq!(tup.get_item(2)?.extract::<i32>()?, 0);
                    assert_eq!(tup.get_item(3)?.extract::<i32>()?, 0);
                    assert_eq!(tup.get_item(4)?.extract::<i32>()?, 0);
                }
                Ok(())
            })();
            let restore = sars_mod.setattr("__file__", orig_file);
            res?;
            restore
        })
        .unwrap();
    }
}
