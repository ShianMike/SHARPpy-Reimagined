//! Possible Hazard Type. An absent effective inflow layer makes its wind
//! terms inapplicable. A missing measurement in a layer is still a failure.

use crate::parcels::qualifies_for_effective_inflow;
use crate::profile_input::masked_number;
use pyo3::prelude::*;

const MUCAPE_MIN_CONVECTION: f64 = 25.0;
const STP_TORNADO: f64 = 1.0;
const SCP_SUPERCELL: f64 = 1.0;
const ESRH_TORNADO: f64 = 100.0;
const EBWD_SUPERCELL: f64 = 40.0;
const EBWD_ORGANIZED: f64 = 30.0;
const SHIP_HAIL: f64 = 1.0;
const MUCAPE_WIND: f64 = 1000.0;
const MUCAPE_MARGINAL: f64 = 500.0;
const EBWD_MARGINAL: f64 = 20.0;
const INSUFFICIENT: &str = "insufficient data";

/// The profile adapter supplies the completed convective analysis only when
/// a scalar could not be resolved. Masked bounds alone cannot tell us whether
/// the parcel failed the inflow criteria or the search lacked usable data.
fn no_effective_inflow(profile: &Bound<'_, PyAny>, mucape: f64) -> PyResult<bool> {
    let ma = profile.py().import("numpy.ma")?;
    let masked = ma.getattr("masked")?;
    if !profile.getattr("ebottom")?.is(&masked) || !profile.getattr("etop")?.is(&masked) {
        return Ok(false);
    }
    let mu = profile.getattr("mupcl")?;
    let cape = masked_number(&mu.getattr("bplus")?, &ma)?;
    let cin = masked_number(&mu.getattr("bminus")?, &ma)?;
    Ok(cape == Some(mucape)
        && cin.is_some_and(|cin| {
            cin.is_finite() && cin != -9999.0 && !qualifies_for_effective_inflow(mucape, cin)
        }))
}

#[pyfunction]
#[pyo3(signature = (mucape, esrh, ebwd, stp, scp, ship, *, profile=None))]
pub(super) fn classify_hazard_inputs(
    mucape: Option<f64>,
    esrh: Option<f64>,
    ebwd: Option<f64>,
    stp: Option<f64>,
    scp: Option<f64>,
    ship: Option<f64>,
    profile: Option<&Bound<'_, PyAny>>,
) -> PyResult<&'static str> {
    let (Some(cape), Some(stp), Some(scp), Some(ship)) = (mucape, stp, scp, ship) else {
        return Ok(INSUFFICIENT);
    };
    if cape < 0.
        || [cape, stp, scp, ship]
            .iter()
            .any(|v| !v.is_finite() || *v == -9999.)
    {
        return Ok(INSUFFICIENT);
    }
    let wind = match (esrh, ebwd, profile) {
        (Some(srh), Some(shear), _)
            if srh.is_finite() && srh != -9999. && shear.is_finite() && shear >= 0. =>
        {
            Some((srh, shear))
        }
        // SHARPpy sets both effective composites to zero in this case.
        (None, None, Some(prof)) if stp == 0. && scp == 0. && no_effective_inflow(prof, cape)? => {
            None
        }
        _ => return Ok(INSUFFICIENT),
    };
    Ok(classify_hazard_values(cape, wind, stp, scp, ship))
}

fn classify_hazard_values(
    mucape: f64,
    wind: Option<(f64, f64)>,
    stp: f64,
    scp: f64,
    ship: f64,
) -> &'static str {
    if mucape < MUCAPE_MIN_CONVECTION {
        return "none";
    }
    if stp >= STP_TORNADO
        && scp >= SCP_SUPERCELL
        && wind.is_some_and(|(esrh, ebwd)| esrh >= ESRH_TORNADO && ebwd >= EBWD_ORGANIZED)
    {
        return "tornado";
    }
    if scp >= SCP_SUPERCELL || wind.is_some_and(|(_, ebwd)| ebwd >= EBWD_SUPERCELL) {
        return "supercell";
    }
    if ship >= SHIP_HAIL {
        return "hail";
    }
    if mucape >= MUCAPE_WIND && wind.is_some_and(|(_, ebwd)| ebwd >= EBWD_ORGANIZED) {
        return "wind";
    }
    if mucape >= MUCAPE_MARGINAL || wind.is_some_and(|(_, ebwd)| ebwd >= EBWD_MARGINAL) {
        return "marginal";
    }
    "none"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_inputs_keep_the_pinned_decision_table() {
        assert_eq!(
            classify_hazard_values(20.0, Some((200.0, 50.0)), 5.0, 5.0, 5.0),
            "none"
        );
        assert_eq!(
            classify_hazard_values(1500.0, Some((150.0, 35.0)), 1.2, 1.5, 0.5),
            "tornado"
        );
        assert_eq!(
            classify_hazard_values(1500.0, Some((50.0, 45.0)), 0.5, 0.5, 0.5),
            "supercell"
        );
        assert_eq!(
            classify_hazard_values(1500.0, Some((50.0, 25.0)), 0.5, 0.5, 1.2),
            "hail"
        );
        assert_eq!(
            classify_hazard_values(1200.0, Some((50.0, 32.0)), 0.5, 0.5, 0.5),
            "wind"
        );
        assert_eq!(
            classify_hazard_values(600.0, Some((10.0, 10.0)), 0.1, 0.1, 0.1),
            "marginal"
        );
    }

    #[test]
    fn hazard_distinguishes_absent_inflow_from_missing_shear() -> pyo3::PyResult<()> {
        use pyo3::{prelude::*, types::PyDict};
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| {
            let classify = wrap_pyfunction!(classify_hazard_inputs, py)?;
            let namespace = py.import("types")?.getattr("SimpleNamespace")?;
            let prof = namespace.call0()?;
            let mu = namespace.call0()?;
            let masked = py.import("numpy.ma")?.getattr("masked")?;
            prof.setattr("ebottom", &masked)?;
            prof.setattr("etop", &masked)?;
            prof.setattr("mupcl", &mu)?;
            let kwargs = PyDict::new(py);
            kwargs.set_item("profile", &prof)?;
            let evaluate = |cape: f64, cin: f64, ship: Option<f64>| -> PyResult<String> {
                mu.setattr("bplus", cape)?;
                mu.setattr("bminus", cin)?;
                classify
                    .call((cape, py.None(), py.None(), 0., 0., ship), Some(&kwargs))?
                    .extract()
            };

            assert_eq!(evaluate(0., 0., Some(0.))?, "none");
            assert_eq!(evaluate(92.61, -81.74, Some(0.))?, "none");
            assert_eq!(evaluate(100., -249., Some(0.))?, "insufficient data");
            assert_eq!(evaluate(0., 0., None)?, "insufficient data");
            assert_eq!(evaluate(0., -9999., Some(0.))?, "insufficient data");
            assert_eq!(evaluate(100., -250., Some(1.1))?, "hail");
            assert_eq!(evaluate(700., -260., Some(0.))?, "marginal");
            assert_eq!(evaluate(50., f64::NAN, Some(0.))?, INSUFFICIENT);
            prof.setattr("ebottom", 950.)?;
            assert_eq!(evaluate(0., 0., Some(0.))?, "insufficient data");
            Ok(())
        })
    }

    #[test]
    fn absent_or_partial_inputs_do_not_imply_a_stable_profile() -> PyResult<()> {
        for (srh, shear) in [
            (None, None),
            (None, Some(12.)),
            (Some(25.), None),
            (Some(-9999.), Some(20.)),
            (Some(1.), Some(f64::NAN)),
        ] {
            assert_eq!(
                classify_hazard_inputs(Some(0.), srh, shear, Some(0.), Some(0.), Some(0.), None)?,
                INSUFFICIENT,
            );
        }
        Ok(())
    }
}
