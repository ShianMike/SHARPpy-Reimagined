//! Moisture-dependent display columns and the SHARPpy precipitation interface.

use crate::{parcels, profile_input::column};
use numpy::IntoPyArray;
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};

#[pyfunction]
fn profile_moisture<'py>(
    py: Python<'py>,
    profile: &Bound<'py, PyAny>,
    theta_e: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let prepare = py
        .import("sharpmod.backends._common")?
        .getattr("prepare_1d")?;
    let read = |name: &str| column(&prepare, &profile.getattr(name)?, name);
    let (pres, tmp, dew) = (read("pres")?, read("tmpc")?, read("dwpc")?);
    if pres.len() != tmp.len() || pres.len() != dew.len() {
        return Err(PyValueError::new_err("misaligned profile moisture columns"));
    }
    let values: Vec<_> = pres
        .iter()
        .zip(tmp)
        .zip(dew)
        .map(|((&p, t), td)| {
            // prepare_1d turns a masked level into NaN. Keep the level and its
            // mask without passing missing thermodynamics to the parcel lift.
            if !td.is_finite() || !t.is_finite() || !p.is_finite() || p <= 0. {
                f64::NAN
            } else if theta_e {
                parcels::theta_e(p, t, td) + 273.15
            } else {
                parcels::wet_bulb(p, t, td)
            }
        })
        .collect();
    let masked = py
        .import("numpy.ma")?
        .call_method1("masked_invalid", (values.into_pyarray(py),))?;
    masked.call_method1("set_fill_value", (profile.getattr("missing")?,))?;
    Ok(masked)
}

/// Keep the original phase and energy routines, but never use the missing
/// pressure sentinel returned by init_phase as a physical layer boundary.
#[pyfunction]
fn profile_precip<'py>(
    py: Python<'py>,
    profile: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let params = py.import("sharppy.sharptab.params")?;
    let watch = py.import("sharppy.sharptab.watch_type")?;
    let out = PyDict::new(py);
    let zone = params.call_method1("dgz", (profile,))?;
    let layer = PyDict::new(py);
    for (i, key) in ["pbot", "ptop"].iter().enumerate() {
        let p = zone.get_item(i)?;
        layer.set_item(*key, &p)?;
        out.set_item(format!("dgz_{key}"), p)?;
    }
    let mean = |name: &str| params.getattr(name)?.call((profile,), Some(&layer));
    let rh = mean("mean_relh")?;
    let pw = mean("precip_water")?;
    let omega = mean("mean_omega")?.mul(10.)?;
    out.set_item("dgz_meanrh", &rh)?;
    out.set_item("dgz_pw", &pw)?;
    out.set_item("dgz_meanq", mean("mean_mixratio")?)?;
    out.set_item("dgz_meanomeg", &omega)?;
    out.set_item("oprh", omega.mul(&pw)?.mul(rh.div(100.)?)?)?;

    let init = watch.call_method1("init_phase", (profile,))?;
    for (i, key) in ["plevel", "phase", "tmp", "st"].iter().enumerate() {
        out.set_item(*key, init.get_item(i)?)?;
    }
    let pressure: f64 = init.get_item(0)?.extract()?;
    let phase: i32 = init.get_item(1)?.extract()?;
    let energies = |name: &str| {
        if phase < 0 || !pressure.is_finite() || pressure <= 0. {
            // SHARPpy uses four zeroes for an absent melting/refreezing layer.
            return (0., 0., 0., 0.)
                .into_pyobject(py)
                .map(|t| t.into_any())
                .map_err(PyErr::from);
        }
        watch.call_method1(name, (profile, pressure))
    };
    let temp = energies("posneg_temperature")?;
    let wet = energies("posneg_wetbulb")?;
    for (i, suffix) in ["pos", "neg", "top", "bot"].iter().enumerate() {
        out.set_item(format!("t{suffix}"), temp.get_item(i)?)?;
        out.set_item(format!("w{suffix}"), wet.get_item(i)?)?;
    }
    out.set_item(
        "precip_type",
        watch.call_method1(
            "best_guess_precip",
            (
                profile,
                phase,
                pressure,
                init.get_item(2)?,
                temp.get_item(0)?,
                temp.get_item(1)?,
            ),
        )?,
    )?;
    Ok(out)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(profile_moisture, module)?)?;
    module.add_function(wrap_pyfunction!(profile_precip, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_dewpoint_only_masks_that_wet_bulb_and_theta_e_row() -> PyResult<()> {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| {
            let profile = py.import("types")?.call_method0("SimpleNamespace")?;
            profile.setattr("pres", vec![850., 10.])?;
            profile.setattr("tmpc", vec![10., -50.])?;
            profile.setattr("missing", -9999.)?;
            let ma = py.import("numpy.ma")?;
            profile.setattr(
                "dwpc",
                ma.call_method1("masked_equal", (vec![2.8, -9999.], -9999.))?,
            )?;
            for (theta_e, reference) in [(false, 6.230388), (true, 314.594121)] {
                let result = profile_moisture(py, &profile, theta_e)?;
                assert!((result.get_item(0)?.extract::<f64>()? - reference).abs() < 1e-4);
                assert!(ma
                    .call_method1("is_masked", (result.get_item(1)?,))?
                    .is_truthy()?);
            }
            Ok(())
        })
    }
}
