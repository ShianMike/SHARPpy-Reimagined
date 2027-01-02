//! Winter layers, level markers and diagnostics shared with the Classic winter view.
use super::profile::finite;
use crate::{
    board_formatting::uv_dirspd_text,
    winter::{Layer, WinterProfile, WARM_BASE_LIMIT_M},
};
use pyo3::{prelude::*, types::PyDict};

fn wind_label([u, v]: [f64; 2]) -> Option<String> {
    let speed = u.hypot(v);
    speed.is_finite().then(|| {
        if speed < 0.5 {
            "Calm".to_owned()
        } else {
            uv_dirspd_text(u, v, 1.)
        }
    })
}

pub(super) fn winter_data<'py>(
    py: Python<'py>,
    winter: &WinterProfile,
    source: Option<f64>,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    let diagnostics = winter.diagnostics(source.unwrap_or(f64::NAN));
    let band = |l: &Layer| [l.bottom.p, l.top.p, l.bottom.z, l.top.z];
    let warm: Vec<_> = winter
        .warm
        .iter()
        .filter(|l| l.bottom.z < WARM_BASE_LIMIT_M)
        .map(band)
        .collect();
    let [rh, rhi, omega] = winter.dgz_means();
    result.set_item("precipitation", diagnostics.ptype)?;
    result.set_item(
        "source",
        diagnostics
            .source
            .filter(|l| l.z.is_finite())
            .map(|l| (l.p, l.z, finite(l.t), finite(l.tw))),
    )?;
    for (key, layers) in [
        ("growth", &winter.dgz),
        ("clouds", &diagnostics.clouds),
        ("icing", &winter.icing),
    ] {
        result.set_item(key, layers.iter().map(band).collect::<Vec<_>>())?;
    }
    result.set_item("melting", warm)?;
    result.set_item(
        "freezing",
        winter.freezing.first().and_then(|l| finite(l.z)),
    )?;
    result.set_item("wetZero", winter.wet_zero.first().and_then(|l| finite(l.z)))?;
    result.set_item(
        "freezingPressure",
        winter.freezing.first().and_then(|l| finite(l.p)),
    )?;
    result.set_item(
        "wetZeroPressure",
        winter.wet_zero.first().and_then(|l| finite(l.p)),
    )?;
    result.set_item("pblPressure", diagnostics.pbl.and_then(|l| finite(l.p)))?;
    result.set_item("pblDepth", diagnostics.pbl.and_then(|l| finite(l.z)))?;
    result.set_item("pblLapse", finite(diagnostics.pbl_lapse))?;
    result.set_item("pblGust", finite(diagnostics.gust))?;
    result.set_item("windChill", diagnostics.chill)?;
    result.set_item("squall", finite(diagnostics.squall))?;
    result.set_item(
        "inversion",
        diagnostics.inversion.and_then(|(t, _)| finite(t)),
    )?;
    result.set_item("fog", diagnostics.fog)?;
    result.set_item("drizzle", diagnostics.drizzle)?;
    result.set_item(
        "wind10",
        diagnostics.wind10.and_then(|l| wind_label([l.u, l.v])),
    )?;
    result.set_item("maxWind", finite(diagnostics.max_wind))?;
    for (key, name, vector) in [
        ("pblWind", "pblMean", diagnostics.pbl_wind),
        ("growthWind", "growthMean", diagnostics.dgz_wind),
    ] {
        let label = wind_label(vector);
        result.set_item(key, label.as_ref().map(|_| vector))?;
        result.set_item(name, label)?;
    }
    result.set_item(
        "growthDepth",
        (!winter.dgz.is_empty()).then(|| winter.dgz.iter().map(Layer::depth).sum::<f64>()),
    )?;
    result.set_item("growthRh", finite(rh))?;
    result.set_item("growthRhi", finite(rhi))?;
    result.set_item("oprh", finite(diagnostics.oprh))?;
    result.set_item("growthOmega", finite(omega))?;
    result.set_item("growthPw", finite(diagnostics.dgz_pw))?;
    result.set_item(
        "snowRatio",
        if diagnostics.ptype.to_ascii_lowercase().contains("snow") {
            winter.snow_ratio().and_then(finite)
        } else {
            None
        },
    )?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winter_plot_preserves_cloud_gaps_and_source_and_limits_warm_layers() {
        let _guard = crate::lock_python_backend_test();
        let t = vec![-4., 3., -4., 3., -15., -20., 4., -4.];
        let mut td = t.clone();
        td[2] = -20.;
        let profile = WinterProfile::new(
            &[
                vec![1000., 900., 800., 700., 600., 500., 400., 300.],
                vec![200., 1200., 2200., 3200., 4200., 5200., 6200., 7200.],
                t.clone(),
                td,
                t,
                vec![-0.25; 8],
                vec![8.; 8],
                vec![4.; 8],
            ],
            0,
            -9999.,
        )
        .unwrap();
        assert_eq!(profile.warm.len(), 3);
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let plot = winter_data(py, &profile, Some(600.))?;
            let bands =
                |name| -> PyResult<Vec<[f64; 4]>> { plot.get_item(name)?.unwrap().extract() };
            let cloud = bands("clouds")?;
            assert_eq!(cloud.len(), 2);
            assert_eq!((cloud[0][0], cloud[0][2]), (1000., 0.));
            assert!(cloud[0][1] > 800. && cloud[1][0] < 800.);
            assert_eq!(bands("melting")?.len(), 2);
            assert_eq!(bands("icing")?.len(), profile.icing.len());
            let source: [f64; 4] = plot.get_item("source")?.unwrap().extract()?;
            assert_eq!(source, [600., 4000., -15., -15.]);
            let omega: f64 = plot.get_item("growthOmega")?.unwrap().extract()?;
            assert!((omega + 2.5).abs() < 1e-9);
            let frz: f64 = plot.get_item("freezingPressure")?.unwrap().extract()?;
            let wb0: f64 = plot.get_item("wetZeroPressure")?.unwrap().extract()?;
            assert_eq!(frz, profile.freezing[0].p);
            assert_eq!(frz, wb0);
            let depth: f64 = plot.get_item("pblDepth")?.unwrap().extract()?;
            let lapse: f64 = plot.get_item("pblLapse")?.unwrap().extract()?;
            assert!(depth > 0. && depth < 1000.);
            assert!((lapse + 7.).abs() < 1e-8);
            let chill: f64 = plot.get_item("windChill")?.unwrap().extract()?;
            assert!(chill < -4.);
            let vector: [f64; 2] = plot.get_item("growthWind")?.unwrap().extract()?;
            assert_eq!(vector, [8., 4.]);
            let fog: Vec<Option<bool>> = plot.get_item("fog")?.unwrap().extract()?;
            assert_eq!(fog, [Some(true), Some(true), Some(false), Some(true)]);
            let missing = winter_data(py, &profile, None)?;
            assert!(missing.get_item("source")?.unwrap().is_none());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn missing_winter_wind_and_moisture_do_not_become_calm_or_negative_checks() {
        let _guard = crate::lock_python_backend_test();
        let absent = vec![-9999.; 3];
        let profile = WinterProfile::new(
            &[
                vec![980., 920., 850.],
                vec![150., 670., 1400.],
                vec![-1., -2., -3.],
                absent.clone(),
                absent.clone(),
                absent.clone(),
                absent.clone(),
                absent,
            ],
            0,
            -9999.,
        )
        .unwrap();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let plot = winter_data(py, &profile, None)?;
            for key in [
                "pblDepth",
                "pblPressure",
                "pblMean",
                "wind10",
                "growthWind",
                "growthDepth",
                "windChill",
                "freezingPressure",
                "wetZeroPressure",
                "oprh",
            ] {
                assert!(plot.get_item(key)?.unwrap().is_none(), "{key}");
            }
            let fog: Vec<Option<bool>> = plot.get_item("fog")?.unwrap().extract()?;
            assert_eq!(fog, [Some(true), None, None, None]);
            let drizzle: Vec<Option<bool>> = plot.get_item("drizzle")?.unwrap().extract()?;
            assert_eq!(drizzle, [None; 5]);
            Ok(())
        })
        .unwrap();
        assert_eq!(wind_label([0., 0.]).as_deref(), Some("Calm"));
    }
}
