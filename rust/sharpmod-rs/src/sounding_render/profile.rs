//! Calibrated quantities for the client-drawn sounding. No Qt geometry or image bytes.
use crate::{
    ecape::{parcel_values, ParcelBounds},
    hodograph::motion::pair,
    interpolation::interpolate_1d,
    parcels::{temperature_at_mix_ratio, theta, wet_lift},
    profile_input::{column, SharppyNumerics},
    skewt_buoyancy::env_on_parcel_core,
    winter::WinterProfile,
};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyList},
};

pub(super) fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

// The native pressure tendency is Pa/s. The sounding strip uses microbars/s.
// Leave the source column in Pa/s for the winter calculations.
fn omega_microbars(pa_per_second: f64) -> Option<f64> {
    finite(pa_per_second * 10.)
}

fn height_marks(pressure: &[f64], height: &[f64]) -> PyResult<Vec<(u8, f64)>> {
    const KM: [u8; 6] = [1, 3, 6, 9, 12, 15];
    let Some(&ground) = height.first().filter(|h| h.is_finite()) else {
        return Ok(Vec::new());
    };
    let targets = KM.map(|km| ground + f64::from(km) * 1000.);
    let logp: Vec<_> = pressure.iter().map(|p| p.log10()).collect();
    let pressures =
        interpolate_1d(&targets, height, &logp, None, true).map_err(PyValueError::new_err)?;
    Ok(KM
        .into_iter()
        .zip(pressures)
        .filter(|&(_, p)| p.is_finite() && p > 0.)
        .collect())
}

fn inflow_layer(surface: f64, bounds: [Option<f64>; 4]) -> Option<[f64; 4]> {
    let [Some(base), Some(cap), Some(bottom), Some(top)] = bounds else {
        return None;
    };
    // The profile already reports both heights above ground. Anchor the
    // surface exactly, even when interpolation introduced round-off.
    let bottom = if base == surface { 0. } else { bottom };
    (surface >= base && base > cap && cap > 0. && top > bottom && bottom >= 0.)
        .then_some([base, cap, bottom, top])
}

fn inflow_winds(
    profile: &Bound<'_, PyAny>,
    inflow: Option<[f64; 4]>,
    surface: f64,
) -> PyResult<[Option<[f64; 2]>; 3]> {
    let Some([base, cap, ..]) = inflow else {
        return Ok([None; 3]);
    };
    // Match Classic's two storm-relative rays and its surface–500 m chord.
    let _warnings = SharppyNumerics::enter(profile.py())?;
    let interp = profile.py().import("sharppy.sharptab.interp")?;
    let wind = |p: f64| pair(&interp.call_method1("components", (profile, p))?, 0);
    let half_km = if base == surface {
        let height = interp.call_method1("to_msl", (profile, 500.))?;
        let p = interp.call_method1("pres", (profile, height))?;
        let pressure: Option<f64> = profile
            .py()
            .import("sharpmod.bridge.params")?
            .call_method1("num", (p,))?
            .extract()?;
        pressure.map(wind).transpose()?.flatten()
    } else {
        None
    };
    Ok([wind(base)?, wind(cap)?, half_km])
}

fn downdraft(
    profile: &Bound<'_, PyAny>,
    prepare: &Bound<'_, PyAny>,
    missing: f64,
) -> PyResult<Vec<Option<[f64; 2]>>> {
    let (Some(p), Some(t)) = (
        profile.getattr_opt("dpcl_ptrace")?,
        profile.getattr_opt("dpcl_ttrace")?,
    ) else {
        return Ok(Vec::new());
    };
    if p.is_none() || t.is_none() {
        return Ok(Vec::new());
    }
    let pressures = column(prepare, &p, "dpcl_ptrace")?;
    let temps = column(prepare, &t, "dpcl_ttrace")?;
    if pressures.len() != temps.len() {
        return Err(PyValueError::new_err("Mismatched downdraft trace lengths."));
    }
    Ok(pressures
        .into_iter()
        .zip(temps)
        .map(|(p, t)| (p.is_finite() && p > 0. && t.is_finite() && t != missing).then_some([p, t]))
        .collect())
}

fn grid(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let grid = PyDict::new(py);
    let pressures: Vec<_> = (4..=42).map(|i| f64::from(i * 25)).collect();
    let lines =
        |starts: std::ops::RangeInclusive<i32>, step: i32, temperature: fn(f64, f64) -> f64| {
            starts
                .map(|i| {
                    pressures
                        .iter()
                        .map(|&p| finite(temperature(f64::from(i * step), p)))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
    grid.set_item("dry", lines(-4..=18, 10, |t, p| theta(1000., t, p)))?;
    grid.set_item("moist", lines(-4..=8, 5, |t, p| wet_lift(1000., t, p)))?;
    grid.set_item("mixing", lines(1..=5, 4, temperature_at_mix_ratio))?;
    grid.set_item("pressure", pressures)?;
    Ok(grid)
}

fn parcel_data<'py>(
    profile: &Bound<'py, PyAny>,
    prepare: &Bound<'py, PyAny>,
    number: &Bound<'py, PyAny>,
    data: &[Vec<f64>],
    surface: usize,
    missing: f64,
) -> PyResult<Bound<'py, PyList>> {
    let py = profile.py();
    let rows = PyList::empty(py);
    let mut bounds = Vec::new();
    let (p, tv): (Vec<_>, Vec<_>) = data[0]
        .iter()
        .copied()
        .zip(data[8].iter().copied())
        .filter(|(p, t)| *p > 0. && p.is_finite() && t.is_finite())
        .unzip();
    let registry = py
        .import("sharpmod.bridge.sounding_analysis")?
        .getattr("PARCELS")?;
    for spec in registry.try_iter()? {
        let spec = spec?;
        let parcel = profile.getattr(spec.get_item(3)?.extract::<String>()?)?;
        let row = PyDict::new(py);
        row.set_item("key", spec.get_item(2)?)?;
        for (key, source) in [
            ("cape", "bplus"),
            ("cin", "bminus"),
            ("cape3", "b3km"),
            ("cape6", "b6km"),
            ("mpl", "mplhght"),
            ("lcl", "lclhght"),
            ("lfc", "lfchght"),
            ("el", "elhght"),
            ("li", "li5"),
            ("lclPressure", "lclpres"),
            ("lfcPressure", "lfcpres"),
            ("elPressure", "elpres"),
            ("mplPressure", "mplpres"),
        ] {
            row.set_item(key, number.call1((parcel.getattr_opt(source)?,))?)?;
        }
        let value = |field: &str| -> PyResult<f64> {
            Ok(row
                .get_item(field)?
                .map(|v| v.extract::<Option<f64>>())
                .transpose()?
                .flatten()
                .unwrap_or(f64::NAN))
        };
        bounds.push(ParcelBounds {
            cape: value("cape")?,
            lfc_agl: value("lfc")?,
            el_agl: value("el")?,
        });
        let trace = PyList::empty(py);
        if let (Some(pressures), Some(values)) =
            (parcel.getattr_opt("ptrace")?, parcel.getattr_opt("ttrace")?)
        {
            if !pressures.is_none() && !values.is_none() && !p.is_empty() {
                let pp = column(prepare, &pressures, "ptrace")?;
                let pt = column(prepare, &values, "ttrace")?;
                if pp.len() != pt.len() {
                    return Err(PyValueError::new_err("Mismatched parcel trace lengths."));
                }
                let env = env_on_parcel_core(&pp, &p, &tv).map_err(PyValueError::new_err)?;
                for ((level, temp), background) in pp.into_iter().zip(pt).zip(env) {
                    if level > 0. && level.is_finite() && temp.is_finite() && temp != -9999. {
                        trace.append((level, temp, finite(background)))?;
                    }
                }
            }
        }
        row.set_item("trace", trace)?;
        rows.append(row)?;
    }
    let values = py.detach(|| {
        parcel_values(
            [0, 1, 2, 3, 6, 7].map(|i| data[i].as_slice()),
            surface,
            missing,
            &bounds,
        )
    });
    for (row, value) in rows.iter().zip(values) {
        row.set_item("ecape", value)?;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_forecast_resolves_derived_hail_layer_and_measured_pressure_velocity() {
        let _guard = crate::lock_python_backend_test();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/soundings/hrrr_point_36.68N_95.66W_f018.npz");
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let profile = py
                .import("sharpmod.io.decoder")?
                .call_method1("load_npz", (file,))?
                .get_item(0)?
                .call_method0("getHighlightedProf")?;
            let plot = sounding_plot_data(&profile, &PyDict::new(py))?;
            super::super::severe::check_forecast(&profile, &plot)?;
            let [base, top]: [f64; 2] = plot.get_item("hailZone")?.unwrap().extract()?;
            let interp = py.import("sharpmod.sharptab.interp")?;
            let sfc: usize = profile.getattr("sfc")?.extract()?;
            let ground: f64 = profile.getattr("hght")?.get_item(sfc)?.extract()?;
            let marks: Vec<(u8, f64)> = plot.get_item("heightMarks")?.unwrap().extract()?;
            assert!(marks.len() >= 5);
            for (km, p) in marks {
                let expected: f64 = interp
                    .call_method1("pres", (&profile, ground + f64::from(km) * 1000.))?
                    .extract()?;
                assert!((p - expected).abs() < 1e-5, "{km} km AGL at {p} hPa");
            }
            let tv: Vec<Option<f64>> = plot
                .get_item("columns")?
                .unwrap()
                .get_item("vtmp")?
                .extract()?;
            assert_eq!(tv.len(), 39);
            let actual: f64 = profile.getattr("vtmp")?.get_item(sfc)?.extract()?;
            assert_eq!(tv[sfc], Some(actual));
            let watch: String = plot.get_item("watchType")?.unwrap().extract()?;
            assert_eq!(watch, "PDS TOR");
            let layer: [f64; 4] = plot.get_item("inflow")?.unwrap().extract()?;
            assert_eq!(layer[2], 0.);
            assert!(layer[3] > 0.);
            let [start, end, half]: [Option<[f64; 2]>; 3] =
                plot.get_item("inflowWinds")?.unwrap().extract()?;
            assert!(half.is_some());
            for (pressure, expected) in [(layer[0], start), (layer[1], end)] {
                assert!(expected.is_some());
                assert_eq!(
                    expected,
                    pair(&interp.call_method1("components", (&profile, pressure))?, 0)?
                );
            }
            let down: Vec<Option<[f64; 2]>> = plot.get_item("downdraft")?.unwrap().extract()?;
            assert!(down.len() > 2);
            let [p, t] = down[0].expect("downdraft origin");
            assert_eq!(
                p,
                profile
                    .getattr("dpcl_ptrace")?
                    .get_item(0)?
                    .extract::<f64>()?
            );
            assert_eq!(
                t,
                profile
                    .getattr("dpcl_ttrace")?
                    .get_item(0)?
                    .extract::<f64>()?
            );
            assert!(down.iter().flatten().last().unwrap()[0] > p);
            assert_eq!(inflow_winds(&profile, None, 985.8)?, [None; 3]);
            let elevated = inflow_winds(&profile, Some([900., 750., 740., 2100.]), 985.8)?;
            assert!(elevated[0].is_some() && elevated[1].is_some() && elevated[2].is_none());
            let expected: f64 = profile.getattr("mupcl")?.getattr("mplpres")?.extract()?;
            let rows = plot.get_item("parcels")?.unwrap();
            let mu = rows
                .try_iter()?
                .find_map(|item| {
                    let row = item.ok()?;
                    (row.get_item("key").ok()?.extract::<String>().ok()? == "MU").then_some(row)
                })
                .expect("most unstable ascent");
            assert_eq!(mu.get_item("mplPressure")?.extract::<f64>()?, expected);
            for (temp, p) in [(-10., base), (-30., top)] {
                let expected: f64 = interp
                    .call_method1("pres_at_isotherm", (&profile, temp))?
                    .extract()?;
                assert!((p - expected).abs() < 1e-5, "{temp} °C at {p} hPa");
            }
            let [bottom, upper, rate]: [f64; 3] = plot.get_item("maxLapse")?.unwrap().extract()?;
            assert!(base > top && bottom > upper && (rate - 7.145).abs() < 0.01);
            let omega: Vec<Option<f64>> = plot
                .get_item("columns")?
                .unwrap()
                .get_item("omega")?
                .extract()?;
            assert_eq!(omega.len(), 39);
            assert!(omega.iter().flatten().any(|&v| v < -20.));
            assert!(omega.iter().flatten().any(|&v| v > 9.));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn inflow_keeps_surface_and_elevated_bounds_without_inventing_missing_layers() {
        let bounds = [Some(975.), Some(950.), Some(-1e-9), Some(217.)];
        assert_eq!(inflow_layer(975., bounds), Some([975., 950., 0., 217.]));
        assert_eq!(
            inflow_layer(990., [Some(975.), Some(950.), Some(125.), Some(342.)]),
            Some([975., 950., 125., 342.])
        );
        assert_eq!(inflow_layer(975., [None; 4]), None);
        assert_eq!(inflow_layer(950., bounds), None);
        assert_eq!(
            inflow_layer(975., [Some(975.), Some(975.), Some(0.), Some(0.)]),
            None
        );
    }

    #[test]
    fn agl_axis_skips_levels_outside_the_profile() {
        assert_eq!(
            height_marks(&[900., 700.], &[500., 2500.]).unwrap().len(),
            1
        );
        assert!(height_marks(&[900., 700.], &[f64::NAN, 2500.])
            .unwrap()
            .is_empty());
    }

    #[test]
    fn omega_preserves_sign_calm_and_missing_values() {
        assert_eq!(omega_microbars(-1.25), Some(-12.5));
        assert_eq!(omega_microbars(0.4), Some(4.));
        assert_eq!(omega_microbars(0.), Some(0.));
        assert_eq!(omega_microbars(f64::NAN), None);
        assert_eq!(omega_microbars(f64::INFINITY), None);
    }

    #[test]
    fn reference_curves_follow_native_lifts_and_are_json_safe() {
        Python::initialize();
        Python::attach(|py| {
            let background = grid(py).unwrap();
            let axis: Vec<f64> = background
                .get_item("pressure")
                .unwrap()
                .unwrap()
                .extract()
                .unwrap();
            let base = axis.iter().position(|&p| p == 1000.).unwrap();
            assert_eq!((axis[0], axis[axis.len() - 1]), (100., 1050.));
            for (name, step) in [("dry", 10.), ("moist", 5.)] {
                let curves: Vec<Vec<f64>> = background
                    .get_item(name)
                    .unwrap()
                    .unwrap()
                    .extract()
                    .unwrap();
                for (i, curve) in curves.iter().enumerate() {
                    assert_eq!(curve.len(), axis.len());
                    assert!(curve.iter().all(|v| v.is_finite()));
                    assert!((curve[base] - (i as f64 - 4.) * step).abs() < 0.001);
                    assert!(curve[base - 4] < curve[base]);
                }
            }
        });
    }
}

#[pyfunction]
pub(super) fn sounding_plot_data<'py>(
    profile: &Bound<'py, PyAny>,
    original: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyDict>> {
    let py = profile.py();
    let prepare = py
        .import("sharpmod.backends._common")?
        .getattr("prepare_1d")?;
    let number = py.import("sharpmod.bridge.params")?.getattr("num")?;
    let scalar = |name: &str| -> PyResult<Option<f64>> {
        number.call1((profile.getattr_opt(name)?,))?.extract()
    };
    let missing: f64 = profile.getattr("missing")?.extract()?;
    let surface: usize = profile.getattr("sfc")?.extract()?;
    let result = PyDict::new(py);
    let columns = PyDict::new(py);
    // The first eight columns are the native WinterProfile input in schema order.
    let mut data: Vec<Vec<f64>> = Vec::new();
    for name in [
        "pres", "hght", "tmpc", "dwpc", "wetbulb", "omeg", "u", "v", "vtmp", "wdir", "wspd", "relh",
    ] {
        let mut values = column(&prepare, &profile.getattr(name)?, name)?;
        if values.len() <= surface
            || values.len() > 10001
            || data.first().is_some_and(|p| values.len() != p.len())
        {
            return Err(PyValueError::new_err("Invalid sounding column length."));
        }
        for v in &mut values {
            if *v == missing {
                *v = f64::NAN;
            }
        }
        if name == "omeg" {
            columns.set_item(
                "omega",
                values
                    .iter()
                    .copied()
                    .map(omega_microbars)
                    .collect::<Vec<_>>(),
            )?;
        } else {
            columns.set_item(name, values.iter().copied().map(finite).collect::<Vec<_>>())?;
        }
        data.push(values);
    }
    result.set_item("surface", surface)?;
    result.set_item("columns", columns)?;
    result.set_item(
        "heightMarks",
        height_marks(&data[0][surface..], &data[1][surface..])?,
    )?;
    let inflow = inflow_layer(
        data[0][surface],
        [
            scalar("ebottom")?,
            scalar("etop")?,
            scalar("ebotm")?,
            scalar("etopm")?,
        ],
    );
    result.set_item("inflow", inflow)?;
    result.set_item(
        "inflowWinds",
        inflow_winds(profile, inflow, data[0][surface])?,
    )?;
    result.set_item("downdraft", downdraft(profile, &prepare, missing)?)?;
    result.set_item("original", original)?;
    result.set_item("grid", grid(py)?)?;
    // The highlighted convective profile owns the parcel and lapse fields.
    // Classic's cached derived profile owns HGZ CAPE, including after edits.
    let derived = py
        .import("sharpmod.viz.SPCWindow")?
        .call_method1("_derived_profile", (profile,))?;
    let hgz_cape = number
        .call1((derived.getattr_opt("hgz_cape")?,))?
        .extract()?;
    result.set_item(
        "hailZone",
        super::diagnostics::hail_zone(&data[0], &data[1], &data[2], hgz_cape)?,
    )?;
    result.set_item(
        "severe",
        super::severe::severe_data(profile, &derived, &number, &data, surface, hgz_cape)?,
    )?;
    result.set_item(
        "parcels",
        parcel_data(profile, &prepare, &number, &data, surface, missing)?,
    )?;
    let winter = WinterProfile::new(&data[..8], surface, missing).ok();
    let source = scalar("plevel")?;
    result.set_item(
        "winter",
        winter
            .as_ref()
            .map(|w| super::winter::winter_data(py, w, source))
            .transpose()?,
    )?;
    super::diagnostics::diagnostics(profile, &number, &result)?;
    result.set_item("station", super::diagnostics::station(profile)?)?;
    // Keep the same mover as the bridge analysis and the shear table.
    // This diagnostic is separate from the SharpTab classification.
    result.set_item("watchType", profile.getattr_opt("right_watch_type")?)?;
    result.set_item(
        "hazard",
        py.import("sharpmod.sharptab.hazard")?
            .call_method1("classify", (profile,))?,
    )?;
    Ok(result)
}
