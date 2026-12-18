use super::*;

fn profile(t: &[f64], tw: &[f64]) -> WinterProfile {
    let n = t.len();
    let c = vec![
        (0..n).map(|i| 1000. - i as f64 * 100.).collect(),
        (0..n).map(|i| i as f64 * 1000.).collect(),
        t.to_vec(),
        t.to_vec(),
        tw.to_vec(),
        vec![-0.3; n],
        vec![10.; n],
        vec![0.; n],
    ];
    WinterProfile::new(&c, 0, -9999.).unwrap()
}

#[test]
fn saturated_dgz_has_exact_interpolated_boundaries_and_pressure_weighted_moisture() {
    let p = profile(&[-5., -10., -20., -30.], &[-5., -10., -20., -30.]);
    assert_eq!(p.dgz.len(), 1);
    let l = &p.dgz[0];
    assert!((l.bottom.z - 1200.).abs() < 1e-8);
    assert!((l.top.z - 1800.).abs() < 1e-8);
    assert!((l.means()[0] - 100.).abs() < 1e-8);
    assert!(l.means()[1] > 110.);
    assert!((l.means()[2] + 3.).abs() < 1e-8);
}

#[test]
fn warm_nose_and_surface_refreeze_integrate_exact_zero_crossings() {
    let p = profile(&[-4., 4., -4., -20.], &[-4., 4., -4., -20.]);
    assert_eq!(p.warm.len(), 1);
    let warm = &p.warm[0];
    assert_eq!(warm.bottom.z, 500.);
    assert_eq!(warm.top.z, 1500.);
    assert!((warm.energy - 9.80665 / 273.15 * 2000.).abs() < 1e-8);
    let diagnostics = p.diagnostics(700.);
    let surface_cold = diagnostics
        .thermal
        .iter()
        .find(|l| l.bottom.z == 0.)
        .unwrap();
    assert!((surface_cold.energy + 9.80665 / 273.15 * 1000.).abs() < 1e-8);
    assert_eq!(p.wet_zero.len(), 2);
}

#[test]
fn missing_temperature_does_not_bridge_layers_or_fabricate_zero() {
    let p = profile(
        &[-12., -15., f64::NAN, -15., -18.],
        &[-12., -15., f64::NAN, -15., -18.],
    );
    assert_eq!(p.dgz.len(), 2);
    assert_eq!(p.warm.len(), 0);
    assert!(p.wet_zero.is_empty());
}

#[test]
fn multiple_dgz_crossings_stay_separate() {
    let p = profile(&[-5., -20., -5., -25.], &[-5., -20., -5., -25.]);
    assert_eq!(p.dgz.len(), 3);
}

#[test]
fn vapor_pressure_and_wind_chill_match_reference_values() {
    assert!((vapor(0., false) - 611.213).abs() < 0.1);
    assert!((vapor(-20., true) - 103.252).abs() < 0.1);
    // NWS chart: 0 F and 10 mph is approximately -16 F.
    let chill = wind_chill(-32. / 1.8, 10. / 1.150779448).unwrap() * 1.8 + 32.;
    assert!((chill + 15.9).abs() < 0.2);
    assert!(wind_chill(11., 20.).is_none());
    assert!(wind_chill(-10., 0.).is_none());
}

#[test]
fn no_dgz_and_truncated_profiles_are_explicitly_unavailable() {
    let p = profile(&[15., 10., 5.], &[12., 8., 3.]);
    assert!(p.dgz.is_empty());
    assert!(p.dgz_means()[0].is_nan());
    assert!(p.snow_ratio().is_none());
    assert!(WinterProfile::new(&[], 0, -9999.).is_err());
}

#[test]
fn zero_isotherm_does_not_create_melting_or_refreezing_energy() {
    let p = profile(&[0., 0., 0.], &[0., 0., 0.]);
    assert!(p.warm.is_empty());
    assert!(p.diagnostics(800.).thermal.is_empty());
}

#[test]
fn winter_precipitation_tracks_snow_melting_and_deep_refreezing() {
    let snow = profile(&[-4., -8., -12., -20.], &[-4., -8., -12., -20.]);
    assert_eq!(snow.diagnostics(750.).ptype, "Snow");
    let rain = profile(&[-1., 4., -12., -20.], &[-1., 4., -12., -20.]);
    assert_eq!(rain.diagnostics(750.).ptype, "Freezing rain");
    let pellets = profile(&[-15., -12., 4., -12., -20.], &[-15., -12., 4., -12., -20.]);
    assert_eq!(pellets.diagnostics(650.).ptype, "Ice pellets");
    let drizzle = profile(&[-2., -3., -4.], &[-2., -3., -4.]);
    assert_eq!(drizzle.diagnostics(850.).ptype, "Freezing drizzle");
    assert_eq!(drizzle.diagnostics(-9999.).ptype, "No saturated source");
}

#[test]
fn winter_diagnostics_reject_missing_coverage_and_incomplete_omega() {
    let mut p = profile(&[-4., -8., -14., -20.], &[-4., -8., -14., -20.]);
    let d = p.diagnostics(750.);
    assert!(d.oprh < 0. && d.dgz_pw > 0.);
    assert_eq!(d.dgz_wind, [10., 0.]);
    assert!(d.max_wind == 10.);
    p.levels[1].u = f64::NAN;
    assert!(p.diagnostics(750.).max_wind.is_nan());
    p.levels[1].z = f64::NAN;
    assert!(p.section(0., 2000.).is_none());
    assert_eq!(p.diagnostics(750.).ptype, "Unavailable");
    let short = profile(&[-4., -8.], &[-4., -8.]);
    let d = short.diagnostics(950.);
    assert!(d.squall.is_nan() && d.max_wind.is_nan());
    assert_eq!(d.drizzle[1], None); // Cloud continues above the truncated profile.
    assert_eq!(d.drizzle[2], None);
}

#[test]
fn winter_squall_matches_banacos_equation_and_warm_surface_gate() {
    let mut p = profile(&[-1., -10., -20., -30.], &[-1., -10., -20., -30.]);
    let dtheta = p.levels[2].theta_e() - p.levels[0].theta_e();
    let expected = (100. - 60.) / 15. * ((4. - dtheta) / 4.).max(0.) * (10. * 0.514444 / 9.);
    assert!((p.diagnostics(750.).squall - expected).abs() < 1e-10);
    p.levels[0].tw = 2.;
    assert_eq!(p.diagnostics(750.).squall, 0.);
    p.levels[1].rh = f64::NAN;
    assert!(p.diagnostics(750.).squall.is_nan());
}

#[test]
fn winter_fog_and_drizzle_checks_keep_unknowns_distinct_from_unmet() {
    let mut p = profile(&[-4., -2., -12., -20.], &[-4., -2., -12., -20.]);
    for l in &mut p.levels {
        l.u = 4.;
    }
    let d = p.diagnostics(750.);
    assert_eq!(d.fog, [Some(true); 4]);
    assert!(d.pbl.unwrap().z > 0. && d.pbl.unwrap().z < 1000.);
    assert_eq!(d.drizzle[1], None); // Still saturated at the profile top.
    p.levels[0].u = f64::NAN;
    assert_eq!(p.diagnostics(750.).fog[2], None);
}

#[test]
fn winter_interpolation_preserves_dgz_humidity_across_zero_celsius() {
    let p = profile(&[2., -20., -30.], &[2., -20., -30.]);
    assert!(p.dgz_means()[1] > 100.);
    assert!((p.dgz_means()[0] - 100.).abs() < 1e-8);
    let at = p.at_pressure(950.).unwrap();
    assert!(at.z > 0. && at.z < 1000.);
    assert!(p.at_pressure(1100.).is_none());
}

#[test]
fn streaming_winter_diagnostics_match_section_reference_bit_for_bit() {
    fn ref_snow_ratio(p: &WinterProfile) -> Option<f64> {
        if p.levels.last()?.p > 500. {
            return None;
        }
        let values: Vec<_> = p.levels.iter().filter(|l| l.p >= 500.).collect();
        if values.is_empty() || values.iter().any(|l| !l.t.is_finite()) {
            return None;
        }
        let endpoint = p.at_pressure(500.)?.t;
        if !endpoint.is_finite() {
            return None;
        }
        let max = values.iter().map(|l| l.t).fold(endpoint, f64::max);
        let delta = 271.16 - (max + 273.15);
        Some((12. + delta * if delta < 0. { 2. } else { 1. }).max(0.))
    }

    fn ref_mean(p: &WinterProfile, bottom: f64, top: f64, value: fn(Level) -> f64) -> f64 {
        p.section(bottom, top).map_or(f64::NAN, |levels| {
            levels
                .windows(2)
                .map(|w| (value(w[0]) + value(w[1])) * 0.5 * (w[1].z - w[0].z))
                .sum::<f64>()
                / (top - bottom)
        })
    }

    fn ref_max_wind(p: &WinterProfile, top: f64) -> f64 {
        p.section(0., top).map_or(f64::NAN, |levels| {
            if levels.iter().any(|l| !l.speed().is_finite()) {
                return f64::NAN;
            }
            levels.iter().map(|l| l.speed()).fold(0., f64::max)
        })
    }

    fn ref_layer_water(p: &WinterProfile, layer: &Layer) -> f64 {
        p.section(layer.bottom.z, layer.top.z)
            .map_or(f64::NAN, |levels| {
                levels
                    .windows(2)
                    .map(|w| {
                        (w[0].specific_humidity() + w[1].specific_humidity())
                            * 0.5
                            * (w[0].p - w[1].p)
                            * 100.
                            / 9.80665
                            / 25.4
                    })
                    .sum()
            })
    }

    // Multiple DGZs, negative zero winds/temps, and equal inversion peaks.
    let n = 10usize;
    let mut cols = vec![
        (0..n).map(|i| 1000. - i as f64 * 60.).collect::<Vec<_>>(),
        (0..n).map(|i| i as f64 * 500.).collect::<Vec<_>>(),
        vec![-2., -2., -13., -15., -20., -14., -16., -22., -28., -35.],
        vec![-2., -2., -13., -15., -20., -14., -16., -22., -28., -35.],
        vec![-2., -2., -13., -15., -20., -14., -16., -22., -28., -35.],
        vec![-0.3; n],
        vec![-0.0; n],
        vec![-0.0; n],
    ];
    let wp = WinterProfile::new(&cols, 0, -9999.).unwrap();
    let d = wp.diagnostics(760.);
    assert_eq!(
        wp.snow_ratio().map(f64::to_bits),
        ref_snow_ratio(&wp).map(f64::to_bits)
    );
    assert_eq!(
        wp.mean(0., 2000., |l| l.u).to_bits(),
        ref_mean(&wp, 0., 2000., |l| l.u).to_bits()
    );
    let pbl_l = d.pbl.unwrap();
    assert_eq!(
        d.pbl_wind[0].to_bits(),
        ref_mean(&wp, 0., pbl_l.z, |l| l.u).to_bits()
    );
    assert_eq!(d.gust.to_bits(), ref_max_wind(&wp, pbl_l.z).to_bits());
    assert_eq!(d.max_wind.to_bits(), ref_max_wind(&wp, 2000.).to_bits());
    let ref_pw: f64 = wp.dgz.iter().map(|l| ref_layer_water(&wp, l)).sum();
    assert_eq!(d.dgz_pw.to_bits(), ref_pw.to_bits());
    // Last max temperature height wins in inversion tie (500.0 m).
    let ref_inv = wp
        .section(0., 1500.)
        .unwrap()
        .iter()
        .max_by(|a, b| a.t.total_cmp(&b.t))
        .map(|m| (m.t - wp.levels[0].t, m.z));
    assert_eq!(
        d.inversion.map(|(a, b)| (a.to_bits(), b.to_bits())),
        ref_inv.map(|(a, b)| (a.to_bits(), b.to_bits()))
    );
    // Lower and upper snap collisions at 0.0005 m are rejected by both section() and mean().
    cols[1][0] = 0.0005;
    let wp_snap = WinterProfile::new(&cols, 0, -9999.).unwrap();
    assert!(wp_snap.section(-0.0005, 1000.).is_none());
    assert!(wp_snap.mean(-0.0005, 1000., |l| l.t).is_nan());
    assert!(wp_snap.section(0., 1000.).is_none());
    assert!(wp_snap.mean(0., 1000., |l| l.t).is_nan());

    // Direct bit-exact parity for vapor() and rh_and_rhi() across t > 0, +0.0, -0.0, t < 0, and NaN,
    // exercising both WinterProfile::new and Level::between (via at_height).
    fn ref_vapor(c: f64, ice: bool) -> f64 {
        if !(-100. ..=65.).contains(&c) {
            return f64::NAN;
        }
        let t = c + 273.15;
        if ice {
            (9.550426 - 5723.265 / t + 3.53068 * t.ln() - 0.00728332 * t).exp()
        } else {
            (54.842763 - 6763.22 / t - 4.210 * t.ln()
                + 0.000367 * t
                + (0.0415 * (t - 218.8)).tanh()
                    * (53.878 - 1331.22 / t - 9.44523 * t.ln() + 0.014025 * t))
                .exp()
        }
    }
    let temps = [12.0, 4.0, 0.0, -0.0, -5.0, -25.0, f64::NAN];
    let dews = [10.0, 2.0, -1.0, -1.0, -7.0, -27.0, -30.0];
    let m = temps.len();
    let moisture_cols = vec![
        (0..m).map(|i| 1000. - i as f64 * 100.).collect(),
        (0..m).map(|i| i as f64 * 1000.).collect(),
        temps.to_vec(),
        dews.to_vec(),
        dews.to_vec(),
        vec![-0.3; m],
        vec![10.; m],
        vec![0.; m],
    ];
    let moisture_wp = WinterProfile::new(&moisture_cols, 0, -9999.).unwrap();
    for (idx, l) in moisture_wp.levels.iter().enumerate() {
        let e = ref_vapor(l.td, false);
        let exp_rh = 100. * e / ref_vapor(l.t, false);
        let exp_rhi = 100. * e / ref_vapor(l.t, l.t <= 0.);
        assert_eq!(
            l.rh.to_bits(),
            exp_rh.to_bits(),
            "level rh mismatch at {idx}"
        );
        assert_eq!(
            l.rhi.to_bits(),
            exp_rhi.to_bits(),
            "level rhi mismatch at {idx}"
        );
    }
    for (idx, z) in [500., 1500., 2500., 3500., 4500., 5500.]
        .into_iter()
        .enumerate()
    {
        let l = moisture_wp.at_height(z).unwrap();
        let e = ref_vapor(l.td, false);
        let exp_rh = 100. * e / ref_vapor(l.t, false);
        let exp_rhi = 100. * e / ref_vapor(l.t, l.t <= 0.);
        assert_eq!(
            l.rh.to_bits(),
            exp_rh.to_bits(),
            "interp rh mismatch at {idx}"
        );
        assert_eq!(
            l.rhi.to_bits(),
            exp_rhi.to_bits(),
            "interp rhi mismatch at {idx}"
        );
    }
}
