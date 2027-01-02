use crate::{
    board_formatting::{dirspd_text, uv_dirspd_text},
    hodograph::motion::pair,
    vertical_profile::compute_isotherm_pres_and_hght,
};
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};

// Use the same isotherm crossings and availability gate as the Classic HGZ
// overlay. A resolved layer can have zero buoyancy.
pub(super) fn hail_zone(
    pressure: &[f64],
    height: &[f64],
    temperature: &[f64],
    cape: Option<f64>,
) -> PyResult<Option<[f64; 2]>> {
    if cape.is_none() {
        return Ok(None);
    }
    let logp: Vec<_> = pressure.iter().map(|p| p.log10()).collect();
    let crossing = |t| {
        compute_isotherm_pres_and_hght(temperature, &logp, height, t)
            .map(|level| level.map(|(p, _)| p))
            .map_err(PyValueError::new_err)
    };
    Ok(match (crossing(-10.)?, crossing(-30.)?) {
        (Some(bottom), Some(top)) if bottom > top && top > 0. => Some([bottom, top]),
        _ => None,
    })
}

fn lapse_layer(values: [Option<f64>; 3]) -> Option<[f64; 3]> {
    let [rate, bottom, top] = values;
    let (rate, bottom, top) = (rate?, bottom?, top?);
    (rate >= 4.5 && bottom > top && top > 0.).then_some([bottom, top, rate])
}

// The sounding diagnostics already express layer means in direction/speed.
// Storm motion and shear, in contrast, are U/V components in knots.
pub(super) fn diagnostics(
    profile: &Bound<'_, PyAny>,
    number: &Bound<'_, PyAny>,
    result: &Bound<'_, PyDict>,
) -> PyResult<()> {
    let py = profile.py();
    let vectors = PyDict::new(py);
    let flow = PyDict::new(py);
    let storm = profile.getattr("srwind")?;
    let corfidi = profile.getattr("upshear_downshear")?;
    for (name, field, offset) in [
        ("right", &storm, 0),
        ("left", &storm, 2),
        ("upshear", &corfidi, 0),
        ("downshear", &corfidi, 2),
    ] {
        let vector = pair(field, offset)?;
        vectors.set_item(name, vector)?;
        flow.set_item(name, vector.map(|[u, v]| uv_dirspd_text(u, v, 1.)))?;
    }
    let mean = pair(&profile.getattr("mean_lcl_el")?, 0)?;
    let mean_vector = if let Some([direction, speed]) = mean {
        pair(
            &py.import("sharppy.sharptab.utils")?
                .call_method1("vec2comp", (direction, speed))?,
            0,
        )?
    } else {
        None
    };
    vectors.set_item("mean", mean_vector)?;
    flow.set_item("mean", mean.map(|[d, s]| dirspd_text(d, s)))?;
    result.set_item("vectors", vectors)?;

    let mut lapse = [None; 3];
    if let Some(layer) = profile
        .getattr_opt("max_lapse_rate_2_6")?
        .filter(|v| !v.is_none())
    {
        for (index, value) in lapse.iter_mut().enumerate() {
            *value = number.call1((layer.get_item(index)?,))?.extract()?;
        }
    }
    result.set_item("maxLapse", lapse_layer(lapse))?;

    let metrics = PyDict::new(py);
    for (name, field) in [
        ("pw", "pwat"),
        ("dcape", "dcape"),
        ("stp", "right_stp_cin"),
        ("fixedStp", "right_stp_fixed"),
        ("scp", "right_scp"),
        ("ship", "ship"),
        ("shearEff", "ebwspd"),
        ("angle", "right_critical_angle"),
        ("lowRh", "low_rh"),
        ("midRh", "mid_rh"),
        ("mixing", "mean_mixr"),
        ("lapse03", "lapserate_3km"),
        ("lapse36", "lapserate_3_6km"),
        ("lapse85", "lapserate_850_500"),
        ("lapse75", "lapserate_700_500"),
        ("k", "k_idx"),
        ("tt", "totals_totals"),
        ("convectiveF", "convT"),
        ("maximumF", "maxT"),
    ] {
        metrics.set_item(name, number.call1((profile.getattr_opt(field)?,))?)?;
    }
    for depth in [1, 3, 6, 8] {
        let shear = pair(&profile.getattr(format!("sfc_{depth}km_shear"))?, 0)?;
        metrics.set_item(format!("shear{depth}"), shear.map(|[u, v]| u.hypot(v)))?;
        for (key, field) in [("mean", "mean"), ("relative", "right_srw")] {
            let wind = pair(&profile.getattr(format!("{field}_{depth}km"))?, 0)?;
            flow.set_item(
                format!("{key}{depth}"),
                wind.map(|[d, s]| dirspd_text(d, s)),
            )?;
        }
    }
    for (name, field) in [
        ("srh1", "right_srh1km"),
        ("srh3", "right_srh3km"),
        ("esrh", "right_esrh"),
    ] {
        metrics.set_item(name, number.call1((profile.getattr(field)?.get_item(0)?,))?)?;
    }
    result.set_item("flow", flow)?;
    result.set_item("metrics", metrics)
}

// Older SPC files often carry only a short upper-air site identifier. Resolve
// exact station codes only. A free-text match can put a pin on another site.
pub(super) fn station<'py>(profile: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyDict>>> {
    let py = profile.py();
    let Some(location) = profile.getattr_opt("location")? else {
        return Ok(None);
    };
    let Ok(location) = location.extract::<String>() else {
        return Ok(None);
    };
    let code = location.trim().to_ascii_uppercase();
    let mut id = code.clone();
    if code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        let decoder = py.import("sharpmod.io.uwyo_decoder")?;
        let aliases = decoder.getattr("UWYO_STATIONS")?.cast_into::<PyDict>()?;
        let mut matched = None;
        for (key, item) in aliases.iter() {
            let name = item.get_item(0)?.extract::<String>()?;
            if name.split_whitespace().next() == Some(code.as_str()) {
                if matched.is_some() {
                    return Ok(None);
                }
                matched = Some(key.extract::<String>()?);
            }
        }
        let Some(key) = matched else { return Ok(None) };
        id = key;
    }
    if id.len() != 5 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    let row = py
        .import("sharpmod.io.uwyo_catalog")?
        .call_method1("get_station", (id,))?;
    if row.is_none() {
        return Ok(None);
    }
    let lat: f64 = row.get_item("lat")?.extract()?;
    let lon: f64 = row.get_item("lon")?.extract()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Ok(None);
    }
    let result = PyDict::new(py);
    result.set_item("code", code)?;
    result.set_item("name", row.get_item("name")?)?;
    result.set_item("latitude", lat)?;
    result.set_item("longitude", lon)?;
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_zone_uses_log_pressure_and_requires_both_crossings() {
        let zone = |temperatures: &[f64], cape| {
            hail_zone(
                &[800., 600., 400.],
                &[2000., 4300., 7200.],
                temperatures,
                cape,
            )
            .unwrap()
        };
        let [base, top] = zone(&[0., -20., -40.], Some(0.)).unwrap();
        assert!((base - (800_f64 * 600.).sqrt()).abs() < 1e-6);
        assert!((top - (600_f64 * 400.).sqrt()).abs() < 1e-6);
        assert_eq!(zone(&[0., -20., -40.], None), None);
        assert_eq!(zone(&[0., -20., f64::NAN], Some(10.)), None);
        assert_eq!(zone(&[-40., -20., 0.], Some(10.)), None);
    }

    #[test]
    fn lapse_layer_matches_classic_cutoff_and_pressure_order() {
        assert_eq!(
            lapse_layer([Some(4.5), Some(720.), Some(600.)]),
            Some([720., 600., 4.5])
        );
        assert_eq!(lapse_layer([Some(4.49), Some(720.), Some(600.)]), None);
        assert_eq!(lapse_layer([Some(8.), Some(600.), Some(720.)]), None);
        assert_eq!(lapse_layer([Some(8.), Some(720.), None]), None);
    }
}
