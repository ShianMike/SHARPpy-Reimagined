use super::*;

#[test]
fn cape_clipping_and_heating_match_pinned_soundings() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/convective_temperature.json"
    ))
    .unwrap();
    for source in fixture.as_array().unwrap() {
        let columns = ["pres", "hght", "tmpc", "dwpc", "vtmp"].map(|name| {
            source["columns"][name]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap_or(f64::NAN))
                .collect::<Vec<_>>()
        });
        let profile = TemperatureSearch::new(
            columns.each_ref().map(Vec::as_slice),
            source["sfc"].as_u64().unwrap() as usize,
            None,
        )
        .unwrap();
        for case in source["cape_checks"].as_array().unwrap() {
            let start = (
                source["start_pressure"].as_f64().unwrap(),
                case["temperature_c"].as_f64().unwrap(),
                source["start_dewpoint"].as_f64().unwrap(),
            );
            let actual = profile.cape(start).unwrap();
            for (actual, name) in [(actual.0, "reference_cape"), (actual.1, "reference_cin")] {
                let expected = case[name].as_f64().unwrap();
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "{} {start:?} {name}: {actual} != {expected}",
                    source["sample"]
                );
            }
        }
        let mixing_ratio = profile.mean_mixing_ratio();
        assert!((mixing_ratio - source["mean_mixing_ratio"].as_f64().unwrap()).abs() < 1e-10);
        let actual = profile.convective_temperature(mixing_ratio);
        assert_eq!(actual, source["convective_temperature_c"].as_f64());
        let mut gap_columns = columns.clone();
        gap_columns[3][1] = f64::NAN;
        let gap = TemperatureSearch::new(
            gap_columns.each_ref().map(Vec::as_slice),
            source["sfc"].as_u64().unwrap() as usize,
            None,
        )
        .unwrap();
        let ratio = gap.mean_mixing_ratio();
        assert!((ratio - source["gap_mean_mixing_ratio"].as_f64().unwrap()).abs() < 1e-10);
        assert_eq!(
            gap.convective_temperature(ratio),
            source["gap_convective_temperature_c"].as_f64()
        );
    }
}

#[test]
fn malformed_columns_and_missing_environment_cannot_produce_a_temperature() {
    let p = [1000., 800.];
    let h = [0., 2000.];
    let t = [25., 10.];
    let td = [20., 5.];
    let missing = [f64::NAN; 2];
    assert!(TemperatureSearch::new([&p, &h, &t, &[], &t], 0, None).is_err());
    assert!(TemperatureSearch::new([&p, &h, &t, &td, &t], 2, None).is_err());
    let profile = TemperatureSearch::new([&p, &h, &t, &td, &missing], 0, None).unwrap();
    assert!(profile.cape((1000., 25., 20.)).is_none());
    assert!(profile
        .convective_temperature(profile.mean_mixing_ratio())
        .is_none());
}

#[test]
fn masked_interior_pressure_matches_unmasked_profile_and_preserves_nonpositive_parity() {
    // 1. Masked interior row at `first` (`[1000.0, 800.0, 500.0, 200.0]` with `missing = 800.0`)
    //    must match `[1000.0, 500.0, 200.0]`.
    let masked_first = TemperatureSearch::new(
        [
            &[1000.0, 800.0, 500.0, 200.0],
            &[0.0, 1950.0, 5600.0, 11800.0],
            &[22.0, 14.0, -8.0, -52.0],
            &[18.0, 8.0, -20.0, -65.0],
            &[25.0, 15.5, -7.5, -52.0],
        ],
        0,
        Some(800.0),
    )
    .unwrap();
    let clean_first = TemperatureSearch::new(
        [
            &[1000.0, 500.0, 200.0],
            &[0.0, 5600.0, 11800.0],
            &[22.0, -8.0, -52.0],
            &[18.0, -20.0, -65.0],
            &[25.0, -7.5, -52.0],
        ],
        0,
        None,
    )
    .unwrap();
    let start = (1000.0, 32.0, 18.0);
    let (masked_cape, masked_cin) = masked_first.cape(start).unwrap();
    let (clean_cape, clean_cin) = clean_first.cape(start).unwrap();
    assert!(masked_cape > 0.0);
    assert_eq!(masked_cape.to_bits(), clean_cape.to_bits());
    assert_eq!(masked_cin.to_bits(), clean_cin.to_bits());
    let masked_mixr = masked_first.mean_mixing_ratio();
    let clean_mixr = clean_first.mean_mixing_ratio();
    assert_eq!(masked_mixr.to_bits(), clean_mixr.to_bits());
    assert_eq!(
        masked_first.convective_temperature(masked_mixr),
        clean_first.convective_temperature(clean_mixr)
    );

    // 2. Masked interior rows strictly after `first` and at `last` must also be excluded cleanly.
    let masked_mid = TemperatureSearch::new(
        [
            &[1000.0, 900.0, 800.0, 600.0, 200.0],
            &[0.0, 980.0, 1950.0, 4200.0, 11800.0],
            &[22.0, 18.0, 12.0, -2.0, -52.0],
            &[18.0, 13.0, 6.0, -14.0, -65.0],
            &[25.0, 20.0, 13.0, -1.5, -52.0],
        ],
        0,
        Some(800.0),
    )
    .unwrap();
    let clean_mid = TemperatureSearch::new(
        [
            &[1000.0, 900.0, 600.0, 200.0],
            &[0.0, 980.0, 4200.0, 11800.0],
            &[22.0, 18.0, -2.0, -52.0],
            &[18.0, 13.0, -14.0, -65.0],
            &[25.0, 20.0, -1.5, -52.0],
        ],
        0,
        None,
    )
    .unwrap();
    assert_eq!(masked_mid.cape(start), clean_mid.cape(start));

    let masked_last = TemperatureSearch::new(
        [
            &[1000.0, 700.0, 600.0, 200.0],
            &[0.0, 3000.0, 4200.0, 11800.0],
            &[22.0, 4.0, -2.0, -52.0],
            &[18.0, -6.0, -14.0, -65.0],
            &[25.0, 5.0, -1.5, -52.0],
        ],
        0,
        Some(600.0),
    )
    .unwrap();
    let clean_last = TemperatureSearch::new(
        [
            &[1000.0, 700.0, 200.0],
            &[0.0, 3000.0, 11800.0],
            &[22.0, 4.0, -52.0],
            &[18.0, -6.0, -65.0],
            &[25.0, 5.0, -52.0],
        ],
        0,
        None,
    )
    .unwrap();
    assert_eq!(masked_last.cape(start), clean_last.cape(start));

    // 3. Unmasked nonpositive interior pressure (`p = 0.0`, `missing = None`) preserves
    //    `origin/main` behavior: `0.0 <= 500.0` terminates integration at that row without
    //    skipping past it to accumulate CAPE from later rows.
    let unmasked_zero = TemperatureSearch::new(
        [
            &[1000.0, 0.0, 500.0, 200.0],
            &[0.0, 1950.0, 5600.0, 11800.0],
            &[22.0, 14.0, -8.0, -52.0],
            &[18.0, 8.0, -20.0, -65.0],
            &[25.0, 15.5, -7.5, -52.0],
        ],
        0,
        None,
    )
    .unwrap();
    assert_eq!(unmasked_zero.cape(start), Some((0.0, 0.0)));
}
