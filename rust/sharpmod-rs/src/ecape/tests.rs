use super::*;
use serde_json::Value;

fn fixtures() -> Value {
    serde_json::from_str(include_str!("../../tests/data/ecape_metpy171.json")).unwrap()
}

fn columns(case: &Value) -> [Vec<f64>; 6] {
    std::array::from_fn(|index| {
        case["columns"][index]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect()
    })
}

#[test]
fn recorded_real_and_synthetic_profiles_match_metpy_171_workspace() {
    for case in fixtures()["cases"].as_array().unwrap() {
        let actual = building_blocks(columns(case)).unwrap();
        let expected = &case["blocks"];
        if expected.is_null() {
            assert!(actual.is_none(), "{}: {actual:?}", case["name"]);
            continue;
        }
        let actual = actual.unwrap_or_else(|| panic!("{}: missing workspace", case["name"]));
        // The reference uses LSODA. Bound its numerical solver difference far
        // below the published ECAPE allowance of max(5%, 10 J/kg).
        assert!(
            (actual.cape - expected["cape"].as_f64().unwrap()).abs() < 0.1,
            "{}: {actual:?}, expected {expected}",
            case["name"]
        );
        for (name, value, tolerance) in [
            ("ncape", actual.ncape, 1e-7),
            ("sr_wind", actual.sr_wind, 1e-9),
            ("el_z", actual.el_z, 1e-8),
        ] {
            match (value, expected[name].as_f64()) {
                (Some(a), Some(b)) => assert!(
                    (a - b).abs() < tolerance,
                    "{} {name}: {a} versus {b}",
                    case["name"]
                ),
                (None, None) => {}
                values => panic!("{} {name}: {values:?}", case["name"]),
            }
        }
    }
}

#[test]
fn parcel_and_condensation_levels_match_the_independent_reference() {
    for case in fixtures()["cases"].as_array().unwrap() {
        let [p, _, mut t, mut td, _, _] = columns(case);
        for value in t.iter_mut().chain(&mut td) {
            *value += 273.15;
        }
        for i in 0..td.len() {
            td[i] = thermodynamics::dewpoint_from_humidity(
                p[i],
                thermodynamics::specific_humidity(p[i], td[i]),
            );
        }
        let index = buoyancy::most_unstable(&p, &t, &td).unwrap();
        assert_eq!(
            index as u64,
            case["mu_index"].as_u64().unwrap(),
            "{}",
            case["name"]
        );
        let (pl, tl) = thermodynamics::lcl(p[0], t[index], td[index]).unwrap();
        assert!(
            (pl - case["lcl"][0].as_f64().unwrap()).abs() < 1e-8,
            "{}: {pl}",
            case["name"]
        );
        assert!(
            (tl - case["lcl"][1].as_f64().unwrap()).abs() < 1e-8,
            "{}: {tl}",
            case["name"]
        );
        let trace = thermodynamics::parcel_profile(&p, t[index], td[index]).unwrap();
        let error = trace
            .iter()
            .zip(case["parcel_trace_k"].as_array().unwrap())
            .map(|(actual, expected)| (actual - expected.as_f64().unwrap()).abs())
            .fold(0_f64, f64::max);
        assert!(
            error < 0.0001,
            "{}: parcel temperature error {error}",
            case["name"]
        );
    }
}

#[test]
fn malformed_columns_fail_at_the_native_boundary() {
    let data = fixtures();
    let valid = columns(&data["cases"][0]);
    let mut short = valid.clone();
    short[1].pop();
    assert!(building_blocks(short).is_err());
    for invalid in [f64::NAN, f64::INFINITY, 0., -9999.] {
        let mut changed = valid.clone();
        changed[0][0] = invalid;
        assert!(building_blocks(changed).is_err());
    }
    let mut reversed = valid;
    reversed[0].reverse();
    assert!(building_blocks(reversed).is_err());
    assert!(building_blocks(std::array::from_fn(|_| vec![1., 2.])).is_err());
}

#[test]
fn profile_above_the_freezing_stratosphere_keeps_the_same_integral() {
    let data = fixtures();
    let cases = data["cases"].as_array().unwrap();
    let get = |name: &str| {
        building_blocks(columns(cases.iter().find(|c| c["name"] == name).unwrap()))
            .unwrap()
            .unwrap()
    };
    let original = get("unstable");
    let extended = get("upper_stratosphere");
    assert!((original.cape - extended.cape).abs() < 1e-8);
    assert_eq!(original.ncape, extended.ncape);
    assert_eq!(original.el_z, extended.el_z);
}

#[test]
fn sparse_and_duplicate_pressure_profiles_do_not_panic() {
    assert_eq!(
        buoyancy::most_unstable(
            &[1000., 1000., 600.],
            &[300., 300., 230.],
            &[290., 290., 210.]
        ),
        Some(0)
    );
    let data = fixtures();
    let valid = columns(&data["cases"][6]);
    let mut duplicate = valid.clone();
    for column in &mut duplicate {
        column.insert(2, column[1]);
    }
    let a = building_blocks(valid.clone()).unwrap().unwrap();
    let b = building_blocks(duplicate).unwrap().unwrap();
    assert!((a.cape - b.cape).abs() < 0.02);
    // NCAPE deliberately uses a reported-level cumulative mean, so duplicating
    // a level can change NCAPE; do not incorrectly assert resampling invariance.
    for length in 3..valid[0].len() {
        let clipped = valid.clone().map(|mut column| {
            column.truncate(length);
            column
        });
        let _ = building_blocks(clipped).unwrap();
    }
}

#[test]
fn ecape_uses_each_parcels_ascent_and_preserves_missing_values() {
    let fixture = fixtures();
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "unstable")
        .unwrap();
    let data = columns(case);
    let parcels = [
        ParcelBounds {
            cape: 2000.,
            lfc_agl: 900.,
            el_agl: 9000.,
        },
        ParcelBounds {
            cape: 1700.,
            lfc_agl: 900.,
            el_agl: 9000.,
        },
        ParcelBounds {
            cape: 2300.,
            lfc_agl: 800.,
            el_agl: 10000.,
        },
        ParcelBounds {
            cape: 2000.,
            lfc_agl: 1700.,
            el_agl: 10000.,
        },
        ParcelBounds {
            cape: 0.,
            lfc_agl: f64::NAN,
            el_agl: f64::NAN,
        },
        ParcelBounds {
            cape: 1000.,
            lfc_agl: 700.,
            el_agl: f64::NAN,
        },
        ParcelBounds {
            cape: 1000.,
            lfc_agl: 700.,
            el_agl: 100000.,
        },
    ];
    let values = parcel_values(data.each_ref().map(Vec::as_slice), 0, -9999., &parcels);
    for (value, parcel) in values[..4].iter().zip(&parcels) {
        assert!(
            value.is_some_and(|value| value > 0. && value <= parcel.cape),
            "{values:?}"
        );
    }
    assert!(values[0] > values[1] && values[2] > values[3]);
    assert_ne!(values[0], values[3]);
    assert_eq!(&values[4..], &[Some(0.), None, None]);

    let mut missing_upper_winds = data.clone();
    for (index, &height) in data[1].iter().enumerate() {
        if height - data[1][0] > 7000. {
            missing_upper_winds[4][index] = -9999.;
            missing_upper_winds[5][index] = f64::NAN;
        }
    }
    let without_upper_winds = parcel_values(
        missing_upper_winds.each_ref().map(Vec::as_slice),
        0,
        -9999.,
        &parcels,
    );
    assert_eq!(without_upper_winds, values);

    for (index, &height) in data[1].iter().enumerate() {
        if height - data[1][0] > 5000. {
            missing_upper_winds[4][index] = -9999.;
        }
    }
    let without_deep_winds = parcel_values(
        missing_upper_winds.each_ref().map(Vec::as_slice),
        0,
        -9999.,
        &parcels,
    );
    assert_eq!(
        without_deep_winds,
        [None, None, None, None, Some(0.), None, None]
    );

    let shallow = data.map(|column| column.into_iter().take(4).collect::<Vec<_>>());
    let values = parcel_values(shallow.each_ref().map(Vec::as_slice), 0, -9999., &parcels);
    assert_eq!(values, [None, None, None, None, Some(0.), None, None]);
}

#[test]
fn zero_cape_and_duplicate_wind_pressure_profiles_preserve_exact_ecape_semantics() {
    let fixture = fixtures();
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "unstable")
        .unwrap();
    let data = columns(case);

    // Zero-CAPE fast path returns Some(0.0) per zero-CAPE parcel without requiring deep winds.
    let zero_parcels = [
        ParcelBounds {
            cape: 0.,
            lfc_agl: f64::NAN,
            el_agl: f64::NAN,
        },
        ParcelBounds {
            cape: -0.0,
            lfc_agl: 500.,
            el_agl: 8000.,
        },
    ];
    let shallow = data
        .clone()
        .map(|c| c.into_iter().take(2).collect::<Vec<_>>());
    assert_eq!(
        parcel_values(
            shallow.each_ref().map(Vec::as_slice),
            0,
            -9999.,
            &zero_parcels
        ),
        vec![Some(0.), Some(0.)]
    );

    // Non-surface MU start (start > 0) and elevated stratosphere truncation in parcel_values
    // match the untruncated dilution integral bit-for-bit.
    let mut elevated = data.clone();
    elevated[2][0] -= 12.0; // cool surface so MU starts above index 0
    elevated[3][0] -= 12.0;
    let elevated_blocks = building_blocks(elevated).unwrap().unwrap();
    assert!(elevated_blocks.cape > 0.0 && elevated_blocks.ncape.is_some());

    let deep_case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "upper_stratosphere")
        .unwrap();
    let deep_data = columns(deep_case);
    let active_parcels = [
        ParcelBounds {
            cape: 2200.,
            lfc_agl: 850.,
            el_agl: 9500.,
        },
        ParcelBounds {
            cape: 1400.,
            lfc_agl: 1400.,
            el_agl: 7800.,
        },
    ];
    let base_vals = parcel_values(
        data.each_ref().map(Vec::as_slice),
        0,
        -9999.,
        &active_parcels,
    );
    let deep_vals = parcel_values(
        deep_data.each_ref().map(Vec::as_slice),
        0,
        -9999.,
        &active_parcels,
    );
    assert_eq!(base_vals, deep_vals);
}

#[test]
fn nonmonotonic_heights_preserve_scalar_inflow_membership_and_table_rejection() {
    fn reference_interpolate(x: &[f64], y: &[f64], target: f64) -> f64 {
        let upper = x.partition_point(|&v| v < target);
        if upper == 0 {
            return y[0];
        }
        if upper == x.len() {
            return y[y.len() - 1];
        }
        let lo = upper - 1;
        y[lo] + (y[upper] - y[lo]) * (target - x[lo]) / (x[upper] - x[lo])
    }

    fn reference_mean(
        p: &[f64],
        z: &[f64],
        u: &[f64],
        v: &[f64],
        bottom: f64,
        top: f64,
    ) -> Option<[f64; 2]> {
        if bottom < z[0] || top > z[z.len() - 1] && !thermodynamics::close(top, z[z.len() - 1]) {
            return None;
        }
        let pb = reference_interpolate(z, p, bottom);
        let pt = reference_interpolate(z, p, top);
        let mut pressures: Vec<_> = p
            .iter()
            .copied()
            .filter(|&pres| {
                (pres < pb || thermodynamics::close(pres, pb))
                    && (pres > pt || thermodynamics::close(pres, pt))
            })
            .collect();
        for bound in [pb, pt] {
            if !pressures
                .iter()
                .any(|&pres| thermodynamics::close(bound, pres))
            {
                pressures.push(bound);
            }
        }
        pressures.sort_by(|a, b| a.total_cmp(b));
        let logp: Vec<_> = p.iter().rev().map(|pres| pres.ln()).collect();
        let columns = [u, v].map(|data| data.iter().rev().copied().collect::<Vec<_>>());
        Some(columns.map(|data| {
            let values: Vec<_> = pressures
                .iter()
                .map(|pres| reference_interpolate(&logp, &data, pres.ln()))
                .collect();
            pressures
                .windows(2)
                .zip(values.windows(2))
                .map(|(pr, w)| (w[0] + w[1]) * 0.5 * (pr[1] - pr[0]))
                .sum::<f64>()
                / (pressures[pressures.len() - 1] - pressures[0])
        }))
    }

    fn reference_storm_relative(
        p: &[f64],
        z: &[f64],
        u: &[f64],
        v: &[f64],
    ) -> Option<(f64, [f64; 2])> {
        let base = z[0];
        let motion = reference_mean(p, z, u, v, base, base + 6000.)?;
        let lower = reference_mean(p, z, u, v, base, base + 500.)?;
        let upper = reference_mean(p, z, u, v, base + 5500., base + 6000.)?;
        let shear = [upper[0] - lower[0], upper[1] - lower[1]];
        let magnitude = shear[0].hypot(shear[1]);
        let storm = [
            motion[0] + 7.5 * shear[1] / magnitude,
            motion[1] - 7.5 * shear[0] / magnitude,
        ];
        let mut sum = 0.;
        let mut count = 0;
        for i in 0..z.len() {
            if z[i] >= base && z[i] <= base + 1000. {
                sum += (u[i] - storm[0]).hypot(v[i] - storm[1]);
                count += 1;
            }
        }
        let mean = sum / f64::from(count);
        mean.is_finite().then_some((mean, storm))
    }

    let fixture = fixtures();
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "unstable")
        .unwrap();
    let mut nonmonotonic = columns(case);
    // Level 1 jumps above 1 km AGL (1250 m) before level 2 dips back inside
    // the 0-1 km inflow layer (850 m) with a distinct wind vector.
    nonmonotonic[1][1] = 1250.0;
    nonmonotonic[1][2] = 850.0;
    nonmonotonic[4][2] = -35.0;
    nonmonotonic[5][2] = 42.0;

    let u_mps: Vec<f64> = nonmonotonic[4]
        .iter()
        .map(|&val| val / KNOTS_PER_MPS)
        .collect();
    let v_mps: Vec<f64> = nonmonotonic[5]
        .iter()
        .map(|&val| val / KNOTS_PER_MPS)
        .collect();
    let (expected_sr, storm) =
        reference_storm_relative(&nonmonotonic[0], &nonmonotonic[1], &u_mps, &v_mps).unwrap();
    let truncated_first_only = (u_mps[0] - storm[0]).hypot(v_mps[0] - storm[1]);
    assert!(
        (expected_sr - truncated_first_only).abs() > 5.0,
        "post-excursion 0-1 km wind must materially alter storm-relative inflow"
    );

    let blocks = building_blocks(nonmonotonic.clone()).unwrap().unwrap();
    assert!(blocks.cape > 0.0);
    assert_eq!(
        blocks.sr_wind.unwrap().to_bits(),
        expected_sr.to_bits(),
        "building_blocks must preserve full 0-1 km layer membership on non-monotonic heights"
    );

    // The parcel-table path validates monotonic heights for positive-CAPE rows
    // while preserving zero ECAPE on zero-CAPE rows.
    let table_parcels = [
        ParcelBounds {
            cape: 2000.,
            lfc_agl: 900.,
            el_agl: 9000.,
        },
        ParcelBounds {
            cape: 0.,
            lfc_agl: f64::NAN,
            el_agl: f64::NAN,
        },
    ];
    assert_eq!(
        parcel_values(
            nonmonotonic.each_ref().map(Vec::as_slice),
            0,
            -9999.,
            &table_parcels
        ),
        vec![None, Some(0.)]
    );

    // Also verify bit-exact parity with the un-truncated reference when heights
    // reverse across the 5.5-6 km bound with a near-6 km top level.
    let p_edge = [1000.0, 900.0, 800.0, 700.0, 600.0, 500.0];
    let z_edge = [0.0, 1400.0, 700.0, 6400.0, 5600.0, 5999.99];
    let u_edge = [-4.0, 8.0, -12.0, 22.0, 18.0, 27.0];
    let v_edge = [6.0, 14.0, 19.0, 9.0, 4.0, -3.0];
    let (expected_edge, _) = reference_storm_relative(&p_edge, &z_edge, &u_edge, &v_edge).unwrap();
    let actual_edge = inflow::storm_relative(&p_edge, &z_edge, &u_edge, &v_edge).unwrap();
    assert_eq!(actual_edge.to_bits(), expected_edge.to_bits());

    // Re-enter the 0-1 km layer at index 4 (850.0 m), beyond the prepared wind
    // prefix ending at index 3, and verify full-column 0-1 km inflow membership.
    let mut z_reentry = z_edge;
    z_reentry[4] = 850.0;
    let (expected_reentry, reentry_storm) =
        reference_storm_relative(&p_edge, &z_reentry, &u_edge, &v_edge).unwrap();
    let prefix_only_reentry = [0_usize, 2]
        .into_iter()
        .map(|i| (u_edge[i] - reentry_storm[0]).hypot(v_edge[i] - reentry_storm[1]))
        .sum::<f64>()
        / 2.0;
    assert_ne!(
        expected_reentry.to_bits(),
        prefix_only_reentry.to_bits(),
        "index 4 beyond the wind prefix must alter the 0-1 km inflow mean"
    );
    let actual_reentry = inflow::storm_relative(&p_edge, &z_reentry, &u_edge, &v_edge).unwrap();
    assert_eq!(actual_reentry.to_bits(), expected_reentry.to_bits());

    let mut deep_reentry = columns(case);
    let reentry_idx = deep_reentry[1].len() - 2;
    assert!(deep_reentry[1][reentry_idx] - deep_reentry[1][0] > 7000.0);
    deep_reentry[1][reentry_idx] = deep_reentry[1][0] + 850.0;
    deep_reentry[4][reentry_idx] = -40.0;
    deep_reentry[5][reentry_idx] = 45.0;
    let deep_u_mps: Vec<f64> = deep_reentry[4]
        .iter()
        .map(|&val| val / KNOTS_PER_MPS)
        .collect();
    let deep_v_mps: Vec<f64> = deep_reentry[5]
        .iter()
        .map(|&val| val / KNOTS_PER_MPS)
        .collect();
    let (expected_deep_sr, _) =
        reference_storm_relative(&deep_reentry[0], &deep_reentry[1], &deep_u_mps, &deep_v_mps)
            .unwrap();
    let deep_blocks = building_blocks(deep_reentry).unwrap().unwrap();
    assert_eq!(
        deep_blocks.sr_wind.unwrap().to_bits(),
        expected_deep_sr.to_bits()
    );

    // Tied ln(p) across the 6 km pressure-filter boundary: 499.99499999000005 is
    // `close` to 500 hPa (an integration sample), while two repeated copies of
    // 499.99499999 are outside `close` (excluded from integration samples) yet
    // share the exact same `ln(p)`. The prepared wind lookup must retain all tied
    // boundary wind levels (and any deeper bracket) without admitting them as
    // integration samples.
    assert!(thermodynamics::close(499.99499999000005, 500.0));
    assert!(!thermodynamics::close(499.99499999, 500.0));
    assert_eq!(
        499.99499999000005_f64.ln().to_bits(),
        499.99499999_f64.ln().to_bits()
    );

    let p_tied = [
        1000.0,
        850.0,
        700.0,
        500.0,
        499.99499999000005,
        499.99499999,
        499.99499999,
    ];
    let z_tied = [0.0, 1500.0, 3000.0, 6000.0, 6050.0, 6100.0, 6150.0];
    let u_tied = [2.0, 6.0, 12.0, 18.0, 20.0, -25.0, 35.0];
    let v_tied = [4.0, 8.0, 10.0, 14.0, 15.0, 30.0, -20.0];
    let (expected_tied, _) = reference_storm_relative(&p_tied, &z_tied, &u_tied, &v_tied).unwrap();
    let mut u_first_copy_only = u_tied;
    let mut v_first_copy_only = v_tied;
    u_first_copy_only[6] = u_tied[5];
    v_first_copy_only[6] = v_tied[5];
    let (first_copy_sr, _) =
        reference_storm_relative(&p_tied, &z_tied, &u_first_copy_only, &v_first_copy_only).unwrap();
    assert_ne!(
        expected_tied.to_bits(),
        first_copy_sr.to_bits(),
        "second tied 499.99499999 level must change the full-column storm-relative inflow"
    );
    let actual_tied = inflow::storm_relative(&p_tied, &z_tied, &u_tied, &v_tied).unwrap();
    assert_eq!(actual_tied.to_bits(), expected_tied.to_bits());

    // Also verify bit-exact parity when deeper upper-air levels follow the tied
    // boundary copies.
    let p_tied_deep = [
        1000.0,
        850.0,
        700.0,
        500.0,
        499.99499999000005,
        499.99499999,
        499.99499999,
        400.0,
        300.0,
    ];
    let z_tied_deep = [
        0.0, 1500.0, 3000.0, 6000.0, 6050.0, 6100.0, 6150.0, 7200.0, 9100.0,
    ];
    let u_tied_deep = [2.0, 6.0, 12.0, 18.0, 20.0, -25.0, 0.1, 100.0, 200.0];
    let v_tied_deep = [4.0, 8.0, 10.0, 14.0, 15.0, 30.0, -0.1, -100.0, -200.0];
    let (expected_tied_deep, _) =
        reference_storm_relative(&p_tied_deep, &z_tied_deep, &u_tied_deep, &v_tied_deep).unwrap();
    let actual_tied_deep =
        inflow::storm_relative(&p_tied_deep, &z_tied_deep, &u_tied_deep, &v_tied_deep).unwrap();
    assert_eq!(actual_tied_deep.to_bits(), expected_tied_deep.to_bits());
}
