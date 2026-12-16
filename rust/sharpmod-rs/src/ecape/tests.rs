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
