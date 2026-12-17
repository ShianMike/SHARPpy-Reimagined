use super::{
    explicit_parcel, profile_convective_parcels, profile_dcape, profile_parcels,
    profile_thermodynamic_diagnostics, profile_thermodynamics, CONVECTIVE_PARCEL_COUNT,
    PARCEL_COUNT, PARCEL_WIDTH,
};
use super::{ParcelProfile, PressureSeries};

#[test]
fn sampled_log_pressures_keep_masked_brackets_ties_and_endpoint_tolerance() {
    let pressures = [1000., 925., 850., 850., 700., 500.];
    let temperature = PressureSeries::new(&pressures, &[27., 20., 17., 16., 12., -9.], None);
    let dewpoint = PressureSeries::new(&pressures, &[19., -9999., 10., 8., 3., -20.], Some(-9999.));
    let mut temp_at = temperature.log_sampler();
    let mut dew_at = dewpoint.log_sampler();
    for p in [
        1010.0_f64,
        1000.001,
        949.,
        948.,
        925.,
        924.,
        850.,
        850.,
        849.,
        701.,
        500.,
        490.,
        0.,
        f64::NAN,
        700.,
        851.,
        999.,
    ] {
        let logp = p.log10();
        for (sampled, expected) in [
            (temp_at(logp), temperature.at(p)),
            (dew_at(logp), dewpoint.at(p)),
        ] {
            assert!(
                (sampled.is_nan() && expected.is_nan()) || sampled.to_bits() == expected.to_bits()
            );
        }
    }
    assert_eq!(temp_at(850.0_f64.log10()), 16.);
    assert_eq!(dew_at(850.0_f64.log10()), 8.);
}

#[test]
fn bundled_soundings_preserve_thermodynamic_diagnostics() {
    for (name, text) in [
        (
            "observed_oax",
            include_str!("../../../../examples/soundings/14061619.OAX"),
        ),
        (
            "forecast_hrrr",
            include_str!("../../../../examples/soundings/hrrr_point_36.68N_95.66W_f018.spc"),
        ),
    ] {
        let raw = text
            .split_once("%RAW%")
            .unwrap()
            .1
            .split_once("%END%")
            .unwrap()
            .0;
        let rows = crate::parsing::parse_sounding_rows(raw, -9999.0).unwrap();
        let columns: [Vec<f64>; 4] =
            std::array::from_fn(|column| rows.iter().map(|row| row[column]).collect());
        let [pressure, height, temperature, dewpoint] = columns;
        let surface = temperature
            .iter()
            .position(|value| value.is_finite() && *value != -9999.0)
            .unwrap();
        let result = profile_thermodynamics(
            &pressure,
            &height,
            &temperature,
            &dewpoint,
            surface,
            Some(-9999.0),
        )
        .unwrap();
        let compact = profile_thermodynamic_diagnostics(
            &pressure,
            &height,
            &temperature,
            &dewpoint,
            surface,
            Some(-9999.0),
        )
        .unwrap();
        // Reference CAPE/CIN from these bundled soundings before endpoint reuse.
        let expected = if name == "observed_oax" {
            [
                [5769.227600989068, -0.6446882423912884],
                [5209.442837428716, -0.3146990965285444],
                [5769.227600989068, -0.6446882423912884],
                [4205.978162098738, -59.01525997809417],
                [3066.066746662548, -105.54983920643541],
            ]
        } else {
            [
                [2993.8044866739724, -47.83477703560904],
                [3451.8446199549085, 0.0],
                [2993.8044866739724, -47.83477703560904],
                [2465.4150227329797, -25.56174471883464],
                [1610.6352143958434, -6.048700997701934],
            ]
        };
        let mut fingerprint = 0xcbf29ce484222325_u64;
        for ((parcel, summary), expected) in result
            .convective
            .parcels
            .iter()
            .zip(compact.convective_parcels)
            .zip(expected)
        {
            for (&actual, expected) in parcel.diagnostics[10..12].iter().zip(expected) {
                assert!(
                    (actual - expected).abs() < 1.0e-8,
                    "{name}: {actual} != {expected}"
                );
            }
            for (&left, right) in parcel.diagnostics.iter().zip(summary) {
                assert!((left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits());
            }
            for value in parcel
                .diagnostics
                .iter()
                .chain(&parcel.pressure_trace)
                .chain(&parcel.temperature_trace)
            {
                let bits = if value.is_nan() {
                    f64::NAN.to_bits()
                } else {
                    value.to_bits()
                };
                fingerprint = (fingerprint ^ bits).wrapping_mul(0x100000001b3);
            }
            eprintln!("{name} parcel: {:?}", parcel.diagnostics);
        }
        eprintln!(
            "{name} levels={} surface={surface} fingerprint={fingerprint:016x} bounds={:?} downdraft={:?}",
            pressure.len(),
            [result.convective.effective_bottom_pressure, result.convective.effective_top_pressure],
            [result.downdraft.cape, result.downdraft.source_pressure, result.downdraft.downrush_temperature],
        );
    }
}

fn unstable_profile() -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
    let height: Vec<f64> = (0..17).map(|index| index as f64 * 1_000.0).collect();
    let pressure: Vec<f64> = height
        .iter()
        .map(|height| 1_000.0 * (-height / 8_000.0).exp())
        .collect();
    let temperature: Vec<f64> = height
        .iter()
        .map(|height| 30.0 - 7.0 * height / 1_000.0)
        .collect();
    let dewpoint: Vec<f64> = temperature
        .iter()
        .enumerate()
        .map(|(index, value)| value - 3.0 - index as f64)
        .collect();
    (pressure, height, temperature, dewpoint)
}

#[test]
fn saturated_surface_lcl_keeps_its_height_and_lfc() {
    let (mut pressure, height, mut temperature, mut dewpoint) = unstable_profile();
    for index in 0..height.len() {
        pressure[index] *= 0.925;
        temperature[index] = if height[index] <= 12_000.0 {
            25.0 - 7.0 * height[index] / 1_000.0
        } else {
            -59.0 + (height[index] - 12_000.0) / 1_000.0
        };
        dewpoint[index] = temperature[index] - 5.0;
    }
    dewpoint[0] = temperature[0];
    let result = profile_parcels(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    assert_eq!(result[0][5], 0.0);
    assert!(result[0][6].is_finite() && result[0][7].is_finite());
    let series = PressureSeries::new(&[925.0, 850.0], &[0.0, 800.0], None);
    assert!(
        series.at(930.0).is_nan(),
        "real extrapolation remains unavailable"
    );
}

#[test]
fn mixed_layer_uses_independent_temperature_and_dewpoint_masks() {
    let height: Vec<f64> = [0., 250., 500., 750., 1000., 2000., 3000., 4000., 5000.].into();
    let pressure: Vec<_> = height
        .iter()
        .map(|z| 1000.0 * (-z / 8000.0).exp())
        .collect();
    let mut temperature: Vec<_> = height.iter().map(|z| 30.0 - 7.0 * z / 1000.0).collect();
    let mut dewpoint: Vec<_> = temperature.iter().map(|t| t - 3.0).collect();
    temperature[2] = 32.0;
    dewpoint[2] = f64::NAN;
    let profile = ParcelProfile::new(&pressure, &height, &temperature, &dewpoint, 0, None)
        .unwrap()
        .unwrap();
    assert!((profile.mixed_layer_start().temperature - 33.220112).abs() < 0.000001);
    let moisture = profile.exact_layer_means(1000., 900.);
    temperature[1] = f64::NAN;
    let profile = ParcelProfile::new(&pressure, &height, &temperature, &dewpoint, 0, None)
        .unwrap()
        .unwrap();
    let independent = profile.exact_layer_means(1000., 900.);
    assert_eq!(independent.1, moisture.1);
    assert_eq!(independent.2, moisture.2);
}

#[test]
fn missing_terminal_temperature_keeps_the_last_usable_cape_layer() {
    let pressure = [1000., 950., 900., 800., 700., 600.];
    let height = [0., 400., 800., 1800., 2800., 4000.];
    let temperature = [30., 27., 24., 15., 6., f64::NAN];
    let dewpoint = [27., 24., 21., 12., 3., -7.];
    let result = profile_parcels(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    assert!((result[0][10] - 430.594602).abs() < 0.000001);
}

#[test]
fn partial_cape_includes_a_profile_top_at_the_requested_height() {
    let (pressure, mut height, temperature, dewpoint) = unstable_profile();
    // Verify the diagnostic is relative to the surface even over elevated terrain.
    for z in &mut height {
        *z += 375.;
    }
    let full = profile_parcels(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    for (top, diagnostic) in [(3, 12), (6, 13)] {
        let to_top = |height: &[f64]| {
            profile_parcels(
                &pressure[..=top],
                &height[..=top],
                &temperature[..=top],
                &dewpoint[..=top],
                0,
                None,
            )
            .unwrap()[0][diagnostic]
        };
        let full_cape = full[0][diagnostic];
        assert!(full_cape > 0.);
        let cape_at_top = to_top(&height);
        assert!(
            (cape_at_top - full_cape).abs() < 1e-8,
            "{top} km: {cape_at_top} != {full_cape}"
        );

        let mut short_height = height.clone();
        short_height[top] -= 1.;
        assert!(to_top(&short_height).is_nan());
    }
}

#[test]
fn unstable_profile_produces_three_finite_parcels() {
    let (pressure, height, temperature, dewpoint) = unstable_profile();
    let result = profile_parcels(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();

    assert_eq!(result.len(), PARCEL_COUNT);
    assert_eq!(result[0].len(), PARCEL_WIDTH);
    assert!(result[0][4].is_finite());
    assert!(result[0][10].is_finite());
    assert!(result[1][0].is_finite());
    assert!(result[2][0].is_finite());
}

#[test]
fn extended_workspace_and_explicit_ascent_include_traces() {
    let (pressure, height, temperature, dewpoint) = unstable_profile();
    let result =
        profile_convective_parcels(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    assert_eq!(result.parcels.len(), CONVECTIVE_PARCEL_COUNT);
    assert!(result
        .parcels
        .iter()
        .all(|parcel| parcel.pressure_trace.len() == parcel.temperature_trace.len()));
    assert!(result.parcels[0].pressure_trace.len() > 2);

    let user = explicit_parcel(
        &pressure,
        &height,
        &temperature,
        &dewpoint,
        pressure[2],
        temperature[2],
        dewpoint[2],
        0,
        None,
    )
    .unwrap();
    assert!(user.diagnostics[10].is_finite());
    assert_eq!(user.pressure_trace.len(), user.temperature_trace.len());
}

#[test]
fn downdraft_workspace_has_finite_summary_and_trace() {
    let (pressure, height, temperature, dewpoint) = unstable_profile();
    let result = profile_dcape(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    assert!(result.cape.is_finite());
    assert!(result.source_pressure.is_finite());
    assert!(result.downrush_temperature.is_finite());
    assert!(result.pressure_trace.len() > 2);
    assert_eq!(result.pressure_trace.len(), result.temperature_trace.len());
}

#[test]
fn shared_thermodynamic_workspace_matches_standalone_results() {
    let (pressure, height, temperature, dewpoint) = unstable_profile();
    let combined =
        profile_thermodynamics(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    let convective =
        profile_convective_parcels(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    let downdraft = profile_dcape(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();

    let assert_row = |left: &[f64; PARCEL_WIDTH], right: &[f64; PARCEL_WIDTH]| {
        assert!(left
            .iter()
            .zip(right)
            .all(|(left, right)| left == right || (left.is_nan() && right.is_nan())));
    };
    assert_row(&combined.parcels[0], &convective.parcels[0].diagnostics);
    assert_row(&combined.parcels[1], &convective.parcels[2].diagnostics);
    assert_row(&combined.parcels[2], &convective.parcels[3].diagnostics);
    assert_eq!(
        combined.convective.effective_bottom_pressure,
        convective.effective_bottom_pressure
    );
    assert_eq!(
        combined.convective.effective_top_pressure,
        convective.effective_top_pressure
    );
    assert_eq!(combined.downdraft.cape, downdraft.cape);
    assert_eq!(combined.downdraft.pressure_trace, downdraft.pressure_trace);
    assert_eq!(
        combined.downdraft.temperature_trace,
        downdraft.temperature_trace
    );
}

#[test]
fn trace_free_thermodynamics_matches_traced_diagnostics_bit_for_bit() {
    let (pressure, height, temperature, dewpoint) = unstable_profile();
    let traced =
        profile_thermodynamics(&pressure, &height, &temperature, &dewpoint, 0, None).unwrap();
    let compact =
        profile_thermodynamic_diagnostics(&pressure, &height, &temperature, &dewpoint, 0, None)
            .unwrap();
    let same = |left: f64, right: f64| {
        (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
    };
    for (left, right) in compact.parcels.iter().zip(&traced.parcels) {
        assert!(left
            .iter()
            .zip(right)
            .all(|(&left, &right)| same(left, right)));
    }
    for (left, right) in compact
        .convective_parcels
        .iter()
        .zip(&traced.convective.parcels)
    {
        assert!(left
            .iter()
            .zip(&right.diagnostics)
            .all(|(&left, &right)| same(left, right)));
    }
    assert!(same(
        compact.effective_bottom_pressure,
        traced.convective.effective_bottom_pressure,
    ));
    assert!(same(
        compact.effective_top_pressure,
        traced.convective.effective_top_pressure,
    ));
    assert!(same(compact.downdraft[0], traced.downdraft.cape));
    assert!(same(compact.downdraft[1], traced.downdraft.source_pressure,));
    assert!(same(
        compact.downdraft[2],
        traced.downdraft.downrush_temperature,
    ));
}

#[test]
fn configured_sentinels_match_nan_in_all_trace_free_diagnostics() {
    let (pressure, height, mut sentinel_temperature, mut sentinel_dewpoint) = unstable_profile();
    sentinel_temperature[5] = -9_999.0;
    sentinel_dewpoint[9] = -9_999.0;
    let mut nan_temperature = sentinel_temperature.clone();
    let mut nan_dewpoint = sentinel_dewpoint.clone();
    nan_temperature[5] = f64::NAN;
    nan_dewpoint[9] = f64::NAN;

    let sentinel = profile_thermodynamic_diagnostics(
        &pressure,
        &height,
        &sentinel_temperature,
        &sentinel_dewpoint,
        0,
        Some(-9_999.0),
    )
    .unwrap();
    let nan = profile_thermodynamic_diagnostics(
        &pressure,
        &height,
        &nan_temperature,
        &nan_dewpoint,
        0,
        Some(-9_999.0),
    )
    .unwrap();
    let same = |left: f64, right: f64| {
        (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
    };

    assert!(sentinel
        .parcels
        .iter()
        .flatten()
        .zip(nan.parcels.iter().flatten())
        .all(|(&left, &right)| same(left, right)));
    assert!(sentinel
        .convective_parcels
        .iter()
        .flatten()
        .zip(nan.convective_parcels.iter().flatten())
        .all(|(&left, &right)| same(left, right)));
    assert!(same(
        sentinel.effective_bottom_pressure,
        nan.effective_bottom_pressure,
    ));
    assert!(same(
        sentinel.effective_top_pressure,
        nan.effective_top_pressure,
    ));
    assert!(sentinel
        .downdraft
        .iter()
        .zip(nan.downdraft.iter())
        .all(|(&left, &right)| same(left, right)));
}

#[test]
fn invalid_and_shallow_profiles_are_handled() {
    assert!(profile_parcels(
        &[1_000.0, 900.0],
        &[0.0],
        &[20.0, 10.0],
        &[15.0, 5.0],
        0,
        None,
    )
    .is_err());
    let shallow = profile_parcels(
        &[1_000.0, 900.0],
        &[0.0, 1_000.0],
        &[20.0, 10.0],
        &[15.0, 5.0],
        0,
        None,
    )
    .unwrap();
    assert!(shallow.iter().flatten().all(|value| value.is_nan()));
}

#[test]
fn prepared_pressure_factors_preserve_each_wet_lift() {
    use super::{wet_lift, Level};

    for pressure in [1009.7, 1000.0, 951.2, 730.125, 500.0, 123.4] {
        let source = Level::new(pressure, 0.0, 0.0);
        for target in [1000.0, 999.9995, 999.99, 913.3, 612.56, 125.0] {
            let destination = Level::new(target, 0.0, 0.0);
            for temperature in [-70.0, -12.25, 0.0, 24.3, 40.0] {
                assert_eq!(
                    source.lift_to(temperature, destination).to_bits(),
                    wet_lift(pressure, temperature, target).to_bits(),
                    "from {pressure} to {target} hPa at {temperature} C"
                );
            }
        }
    }
}

fn reference_ungated_effective_layer(
    profile: &ParcelProfile<'_>,
    sfc: usize,
    most_unstable: &super::ParcelAscent,
) -> (f64, f64) {
    let cape = most_unstable.diagnostics[10];
    let cin = most_unstable.diagnostics[11];
    if !cape.is_finite() || !cin.is_finite() || cape < 100.0 || cin <= -250.0 {
        return (f64::NAN, f64::NAN);
    }
    let mut bottom_index = None;
    for index in sfc..profile.pressure.len().saturating_sub(1) {
        let start = super::ParcelStart {
            pressure: profile.pressure[index],
            temperature: profile.temperature[index],
            dewpoint: profile.dewpoint[index],
        };
        if [start.pressure, start.temperature, start.dewpoint]
            .iter()
            .any(|value| super::is_missing(*value, profile.missing))
        {
            continue;
        }
        let parcel = super::lift_parcel::<false, false, false>(profile, start);
        if parcel.diagnostics[10] >= 100.0 && parcel.diagnostics[11] > -250.0 {
            bottom_index = Some(index);
            break;
        }
    }
    let Some(bottom_index) = bottom_index else {
        return (f64::NAN, f64::NAN);
    };
    let bottom = profile.pressure[bottom_index];
    let mut previous_valid_pressure = bottom;
    for index in (bottom_index + 1)..profile.pressure.len().saturating_sub(1) {
        let start = super::ParcelStart {
            pressure: profile.pressure[index],
            temperature: profile.temperature[index],
            dewpoint: profile.dewpoint[index],
        };
        if [start.pressure, start.temperature, start.dewpoint]
            .iter()
            .any(|value| super::is_missing(*value, profile.missing))
        {
            continue;
        }
        let parcel = super::lift_parcel::<false, false, false>(profile, start);
        if parcel.diagnostics[10] < 100.0 || parcel.diagnostics[11] <= -250.0 {
            return (bottom, previous_valid_pressure.min(bottom));
        }
        previous_valid_pressure = start.pressure;
    }
    (f64::NAN, f64::NAN)
}

#[test]
fn effective_layer_gating_matches_ungated_reference_across_regimes() {
    let same = |a: f64, b: f64| (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits();

    // 1. Strongly capped surface (CIN <= -250 early-abort) with elevated unstable inflow layer,
    //    followed by a dry stable cap above 750 hPa.
    let (p_cap, h_cap, mut t_cap, mut td_cap) = unstable_profile();
    t_cap[0] = 10.0;
    td_cap[0] = 5.0;
    t_cap[1] = 28.0; // strong inversion at 1 km creating elevated inflow above surface cap
    td_cap[1] = 23.0;

    // 2. Shallow profile terminating above 500 hPa (`can_gate_effective == false`).
    let p_shallow = p_cap[..6].to_vec();
    let h_shallow = h_cap[..6].to_vec();
    let t_shallow = vec![31.0, 24.0, 17.0, 10.0, 2.0, -5.0];
    let td_shallow = vec![26.0, 19.0, 11.0, -15.0, -25.0, -30.0];

    // 3. Duplicate surface pressures where row 0 is cold/stable and row 1 is warm/unstable
    //    (verifies surface reuse checks exact start temperature & dewpoint bits, not just pressure).
    let (mut p_dup, mut h_dup, mut t_dup, mut td_dup) = unstable_profile();
    p_dup.insert(0, p_dup[0]);
    h_dup.insert(0, h_dup[0]);
    t_dup.insert(0, 6.0);
    td_dup.insert(0, 1.0);

    for (name, (pres, hght, tmpc, dwpc)) in [
        ("elevated_capped", (p_cap, h_cap.clone(), t_cap, td_cap)),
        (
            "shallow_above_500",
            (p_shallow, h_shallow, t_shallow, td_shallow),
        ),
        ("duplicate_surface", (p_dup, h_dup, t_dup, td_dup)),
    ] {
        let profile = ParcelProfile::new(&pres, &hght, &tmpc, &dwpc, 0, Some(-9999.0))
            .unwrap()
            .unwrap();
        let workspace =
            profile_convective_parcels(&pres, &hght, &tmpc, &dwpc, 0, Some(-9999.0)).unwrap();
        let (expected_bot, expected_top) =
            reference_ungated_effective_layer(&profile, 0, &workspace.parcels[2]);
        assert!(
            same(workspace.effective_bottom_pressure, expected_bot)
                && same(workspace.effective_top_pressure, expected_top),
            "{name}: got ({}, {}), expected ({expected_bot}, {expected_top})",
            workspace.effective_bottom_pressure,
            workspace.effective_top_pressure
        );
    }
}

#[test]
fn effective_layer_top_scan_continues_past_above_top_lcl_candidates() {
    let same = |a: f64, b: f64| (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits();

    // Row 0 qualifies as the effective bottom. Row 1 has finite (p, t, td),
    // but its ultra-dry dewpoint puts its LCL above the observed profile top
    // so `lift_parcel` returns `(NaN, NaN)` for CAPE and CIN.
    let (pres_continue, hght_continue, mut tmpc_continue, mut dwpc_continue) = unstable_profile();
    dwpc_continue[1] = -95.0;
    for idx in 3..pres_continue.len().saturating_sub(1) {
        tmpc_continue[idx] = -25.0;
        dwpc_continue[idx] = -35.0;
    }

    // Also verify the case where the row immediately after the above-top-LCL
    // candidate fails the threshold: `previous_valid_pressure` must advance to
    // row 1's pressure just as in `origin/main`.
    let mut tmpc_advance = tmpc_continue.clone();
    let mut dwpc_advance = dwpc_continue.clone();
    tmpc_advance[2] = -20.0;
    dwpc_advance[2] = -30.0;

    for (name, tmpc, dwpc, expected_top_index) in [
        (
            "continues_to_higher_qualifying_row",
            &tmpc_continue,
            &dwpc_continue,
            2usize,
        ),
        (
            "advances_previous_valid_pressure",
            &tmpc_advance,
            &dwpc_advance,
            1usize,
        ),
    ] {
        let profile =
            ParcelProfile::new(&pres_continue, &hght_continue, tmpc, dwpc, 0, Some(-9999.0))
                .unwrap()
                .unwrap();
        let dry_candidate = super::lift_parcel::<false, false, false>(
            &profile,
            super::ParcelStart {
                pressure: pres_continue[1],
                temperature: tmpc[1],
                dewpoint: dwpc[1],
            },
        );
        assert!(
            dry_candidate.diagnostics[10].is_nan() && dry_candidate.diagnostics[11].is_nan(),
            "{name}: expected above-top LCL candidate to produce (NaN, NaN)"
        );

        let workspace = profile_convective_parcels(
            &pres_continue,
            &hght_continue,
            tmpc,
            dwpc,
            0,
            Some(-9999.0),
        )
        .unwrap();
        let (expected_bot, expected_top) =
            reference_ungated_effective_layer(&profile, 0, &workspace.parcels[2]);
        assert_eq!(expected_bot, pres_continue[0], "{name} bottom");
        assert_eq!(
            expected_top, pres_continue[expected_top_index],
            "{name} expected top"
        );
        assert!(
            same(workspace.effective_bottom_pressure, expected_bot)
                && same(workspace.effective_top_pressure, expected_top),
            "{name}: got ({}, {}), expected ({expected_bot}, {expected_top})",
            workspace.effective_bottom_pressure,
            workspace.effective_top_pressure
        );
    }
}

fn reference_full_theta_e_dcape(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> super::DowndraftDiagnostics {
    let profile = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)
        .unwrap()
        .unwrap();
    let theta_e_values: Vec<f64> = pres
        .iter()
        .enumerate()
        .map(|(index, &pressure)| {
            if super::is_missing(pressure, missing)
                || super::is_missing(tmpc[index], missing)
                || super::is_missing(dwpc[index], missing)
            {
                f64::NAN
            } else {
                super::theta_e(pressure, tmpc[index], dwpc[index])
            }
        })
        .collect();
    let theta_e_series = PressureSeries::new(pres, &theta_e_values, missing);
    let lower_bound = profile.surface_pressure - 400.0;
    let mut minimum = 1_000.0;
    let mut source_pressure = f64::NAN;
    for index in sfc..pres.len() {
        let pressure = pres[index];
        if pressure < lower_bound
            || super::is_missing(pressure, missing)
            || !theta_e_values[index].is_finite()
        {
            continue;
        }
        let mean = super::mean_theta_e(&theta_e_series, pressure, pressure - 100.0);
        if mean.is_finite() && mean < minimum {
            minimum = mean;
            source_pressure = pressure - 50.0;
        }
    }
    let mut valid_levels: Vec<super::Level> = profile
        .levels
        .iter()
        .copied()
        .filter(|level| {
            level.pressure <= profile.surface_pressure
                && level.pressure >= source_pressure
                && profile.temp_series.at(level.pressure).is_finite()
        })
        .collect();
    valid_levels.sort_by(|left, right| {
        left.pressure
            .partial_cmp(&right.pressure)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let source_temperature = super::wet_bulb(
        source_pressure,
        profile.temp_series.at(source_pressure),
        profile.dewpoint_series.at(source_pressure),
    );
    let mut pressure_trace = vec![source_pressure];
    let mut temperature_trace = vec![source_temperature];
    let mut previous_pressure = source_pressure;
    let mut previous_temperature = source_temperature;
    let mut previous_environment = profile.temp_series.at(source_pressure);
    let mut previous_height = profile.height_series.at(source_pressure);
    let mut cape = 0.0;
    for level in valid_levels {
        let parcel_temperature =
            super::wet_lift(previous_pressure, previous_temperature, level.pressure);
        let environment_temperature = profile.temp_series.at(level.pressure);
        let def1 = (previous_temperature - previous_environment)
            / (previous_environment + super::ZERO_C_K);
        let def2 = (parcel_temperature - environment_temperature)
            / (environment_temperature + super::ZERO_C_K);
        let energy = 9.8 * (def1 + def2) / 2.0 * (level.height - previous_height);
        if energy.is_finite() {
            cape += energy;
        }
        pressure_trace.push(level.pressure);
        temperature_trace.push(parcel_temperature);
        previous_pressure = level.pressure;
        previous_temperature = parcel_temperature;
        previous_environment = environment_temperature;
        previous_height = level.height;
    }
    super::DowndraftDiagnostics {
        cape,
        source_pressure,
        downrush_temperature: previous_temperature,
        pressure_trace,
        temperature_trace,
    }
}

#[test]
fn dcape_theta_e_pruning_matches_full_profile_reference_bit_for_bit() {
    // 1. Level immediately below `lower_bound - 100.0` (`499.999 hPa` when `surface = 1000.0`),
    //    exercising `PressureSeries::at_log` endpoint tolerance so pruning cannot snap `500.0`.
    let p_near_boundary = vec![
        1000.0, 925.0, 850.0, 700.0, 600.0, 501.0, 499.999, 450.0, 300.0, 200.0, 100.0,
    ];
    let h_near_boundary = vec![
        100.0, 750.0, 1450.0, 3000.0, 4200.0, 5580.0, 5600.0, 6300.0, 9100.0, 11800.0, 16100.0,
    ];
    let t_near_boundary = vec![
        31.0, 24.0, 18.0, 6.0, -3.0, -11.0, -14.5, -19.0, -38.0, -54.0, -64.0,
    ];
    let td_near_boundary = vec![
        21.0, 16.0, 9.0, -8.0, -19.0, -25.0, -39.0, -42.0, -52.0, -65.0, -78.0,
    ];

    // 2. Non-monotonic / shuffled upper levels with masked entries and duplicate bracket pressures.
    let p_unsorted = vec![
        1000.0, 850.0, 300.0, 700.0, -9999.0, 420.0, 420.0, 600.0, 150.0, 520.0,
    ];
    let h_unsorted = vec![
        100.0, 1450.0, 9100.0, 3000.0, 5000.0, 6800.0, 6810.0, 4200.0, 13600.0, 5300.0,
    ];
    let t_unsorted = vec![
        30.0, 18.0, -38.0, 5.0, -9999.0, -21.0, -22.5, -3.0, -58.0, -10.0,
    ];
    let td_unsorted = vec![
        20.0, 10.0, -50.0, -10.0, -9999.0, -34.0, -38.0, -18.0, -70.0, -24.0,
    ];

    for (name, (pres, hght, tmpc, dwpc)) in [
        (
            "near_500_boundary",
            (
                p_near_boundary,
                h_near_boundary,
                t_near_boundary,
                td_near_boundary,
            ),
        ),
        (
            "unsorted_with_duplicates",
            (p_unsorted, h_unsorted, t_unsorted, td_unsorted),
        ),
    ] {
        let actual = profile_dcape(&pres, &hght, &tmpc, &dwpc, 0, Some(-9999.0)).unwrap();
        let expected = reference_full_theta_e_dcape(&pres, &hght, &tmpc, &dwpc, 0, Some(-9999.0));
        assert_eq!(
            actual.cape.to_bits(),
            expected.cape.to_bits(),
            "{name} cape"
        );
        assert_eq!(
            actual.source_pressure.to_bits(),
            expected.source_pressure.to_bits(),
            "{name} source_pressure"
        );
        assert_eq!(
            actual.downrush_temperature.to_bits(),
            expected.downrush_temperature.to_bits(),
            "{name} downrush_temperature"
        );
        assert_eq!(
            actual.pressure_trace, expected.pressure_trace,
            "{name} p trace"
        );
        for (a, b) in actual
            .temperature_trace
            .iter()
            .zip(&expected.temperature_trace)
        {
            assert_eq!(a.to_bits(), b.to_bits(), "{name} t trace");
        }
    }
}

#[test]
fn dcape_pruning_skips_bracket_theta_e_matching_missing_sentinel() {
    let pres_ordered = [1000.0, 600.0, 490.0, 450.0];
    let hght_ordered = [100.0, 4200.0, 5750.0, 6350.0];
    let tmpc_ordered = [30.0, -2.0, -14.0, -19.0];
    let dwpc_ordered = [20.0, -16.0, -28.0, -34.0];

    let pres_shuffled = [1000.0, 600.0, 450.0, 490.0];
    let hght_shuffled = [100.0, 4200.0, 6350.0, 5750.0];
    let tmpc_shuffled = [30.0, -2.0, -19.0, -14.0];
    let dwpc_shuffled = [20.0, -16.0, -34.0, -28.0];

    let sentinel = super::theta_e(490.0, -14.0, -28.0);
    assert!(sentinel.is_finite());

    for (name, pres, hght, tmpc, dwpc) in [
        (
            "ordered",
            &pres_ordered,
            &hght_ordered,
            &tmpc_ordered,
            &dwpc_ordered,
        ),
        (
            "shuffled",
            &pres_shuffled,
            &hght_shuffled,
            &tmpc_shuffled,
            &dwpc_shuffled,
        ),
    ] {
        let actual = profile_dcape(pres, hght, tmpc, dwpc, 0, Some(sentinel)).unwrap();
        let expected = reference_full_theta_e_dcape(pres, hght, tmpc, dwpc, 0, Some(sentinel));
        assert!(actual.cape.is_finite(), "{name} cape should be finite");
        assert_eq!(actual.source_pressure, 550.0, "{name} source_pressure");
        assert_eq!(
            actual.cape.to_bits(),
            expected.cape.to_bits(),
            "{name} cape"
        );
        assert_eq!(
            actual.downrush_temperature.to_bits(),
            expected.downrush_temperature.to_bits(),
            "{name} downrush_temperature"
        );
        assert_eq!(
            actual.pressure_trace, expected.pressure_trace,
            "{name} p trace"
        );
        for (a, b) in actual
            .temperature_trace
            .iter()
            .zip(&expected.temperature_trace)
        {
            assert_eq!(a.to_bits(), b.to_bits(), "{name} t trace");
        }
    }
}
