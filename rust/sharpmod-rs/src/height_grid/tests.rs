use super::*;

const DOUBLE: Precision = Precision {
    heights_f32: false,
    values_f32: false,
    target_f32: false,
};

#[test]
fn large_batches_preserve_column_order_and_first_finite_brackets() {
    let cells = 32_771;
    let heights: Vec<_> = [0., 500., 0., 500.]
        .into_iter()
        .flat_map(|z| std::iter::repeat_n(z, cells))
        .collect();
    let values: Vec<_> = (0..4 * cells)
        .map(|index| {
            if index < cells && index % 3 == 0 {
                f64::NAN
            } else {
                index as f64
            }
        })
        .collect();
    let mut targets = vec![250.; cells];
    targets[4096] = 750.;
    let result = interpolate(&heights, &values, &targets, 4, DOUBLE, -9999.);
    assert_eq!(result.len(), cells);
    for (col, value) in result.into_iter().enumerate() {
        let expected = if col == 4096 {
            -9999.
        } else {
            col as f64 + if col % 3 == 0 { 2.5 } else { 0.5 } * cells as f64
        };
        assert_eq!(value, expected);
    }
}

#[test]
fn edges_outside_and_missing_brackets_keep_the_first_finite_value() {
    assert_eq!(
        interpolate(
            &[0., 0., 1000., 1000.],
            &[20., 20., 10., 0.],
            &[500., 750.],
            2,
            DOUBLE,
            f64::NAN
        ),
        vec![15., 5.],
    );
    let heights = [0., 1000., 2000., 1000., 3000.];
    let values = [20., 10., f64::NAN, 30., 0.];
    for (target, expected) in [
        (0., 20.),
        (500., 15.),
        (1000., 10.),
        (1500., 22.5),
        (3000., 0.),
    ] {
        assert_eq!(
            interpolate(&heights, &values, &[target], 5, DOUBLE, -9999.),
            vec![expected]
        );
    }
    for target in [-1., 3001., f64::NAN, f64::INFINITY] {
        assert_eq!(
            interpolate(&heights, &values, &[target], 5, DOUBLE, -9999.),
            vec![-9999.]
        );
    }
}

#[test]
fn flat_layers_empty_columns_and_nonfinite_candidates_stay_missing() {
    for (heights, values) in [
        (vec![0., 0.], vec![20., 10.]),
        (vec![0., 1000.], vec![f64::INFINITY, 10.]),
        (vec![f64::NAN, 1000.], vec![20., 10.]),
        (vec![0.], vec![20.]),
        (vec![], vec![]),
    ] {
        assert!(interpolate(&heights, &values, &[0.], heights.len(), DOUBLE, f64::NAN)[0].is_nan());
    }
    assert!(interpolate(&[], &[], &[], 0, DOUBLE, f64::NAN).is_empty());
}

#[test]
fn a_finite_missing_representation_does_not_mean_an_assigned_value() {
    let result = interpolate(
        &[0., 1000., 2000.],
        &[-9999., -9999., 30.],
        &[1000.],
        3,
        DOUBLE,
        -9999.,
    );
    assert_eq!(result, vec![-9999.]);
}

#[test]
fn float32_weights_and_value_deltas_round_before_float64_output() {
    let single = Precision {
        heights_f32: true,
        values_f32: true,
        target_f32: true,
    };
    let result = interpolate(&[0., 3.], &[20., 10.], &[1.], 2, single, f64::NAN);
    assert_eq!(
        result,
        vec![20. + f64::from(-10_f32) * f64::from(1_f32 / 3_f32)]
    );
    assert_ne!(
        result,
        interpolate(&[0., 3.], &[20., 10.], &[1.], 2, DOUBLE, f64::NAN)
    );
    let mixed = Precision {
        target_f32: false,
        ..single
    };
    assert_eq!(
        interpolate(&[0., 3.], &[20., 10.], &[1.], 2, mixed, f64::NAN),
        vec![20. - 10. / 3.]
    );
}

#[test]
fn tiled_f64_and_native_f32_match_column_reference_across_all_precisions() {
    let cells = 4_103;
    let levels = 8;
    let heights_f32: Vec<f32> = (0..levels * cells)
        .map(|i| {
            let lvl = i / cells;
            let cell = i % cells;
            if lvl == 3 && cell % 11 == 0 {
                f32::NAN
            } else if lvl == 2 && cell % 17 == 0 {
                // Non-monotonic inversion / flat bracket
                100.0
            } else {
                (lvl as f32) * 300.0 + ((cell % 29) as f32) * 3.5
            }
        })
        .collect();
    let values_f32: Vec<f32> = (0..levels * cells)
        .map(|i| {
            if i % 19 == 0 {
                f32::NAN
            } else if i % 43 == 0 {
                f32::INFINITY
            } else {
                ((i % 97) as f32) * 0.375 - 12.25
            }
        })
        .collect();
    let target_f32: Vec<f32> = (0..cells)
        .map(|c| match c % 7 {
            0 => -50.0,
            1 => 5000.0,
            2 => f32::NAN,
            _ => ((c * 31) % 2300) as f32 + 0.25,
        })
        .collect();
    let heights_f64: Vec<f64> = heights_f32.iter().map(|&v| f64::from(v)).collect();
    let values_f64: Vec<f64> = values_f32.iter().map(|&v| f64::from(v)).collect();
    let target_f64: Vec<f64> = target_f32
        .iter()
        .enumerate()
        .map(|(i, &v)| f64::from(v) + if i % 5 == 0 { 1e-4 } else { 0.0 })
        .collect();

    let reference = |target: &[f64], precision: Precision, missing: f64| -> Vec<f64> {
        (0..cells)
            .map(|cell| {
                let t = target[cell];
                for level in 0..levels - 1 {
                    let lower = level * cells + cell;
                    let upper = lower + cells;
                    let (low, high) = (heights_f64[lower], heights_f64[upper]);
                    if !(low <= t && t <= high && high > low) {
                        continue;
                    }
                    let depth = if precision.heights_f32 {
                        (high as f32 - low as f32) as f64
                    } else {
                        high - low
                    };
                    let weight = if precision.heights_f32 && precision.target_f32 {
                        ((t as f32 - low as f32) / depth as f32) as f64
                    } else {
                        (t - low) / depth
                    };
                    let delta = if precision.values_f32 {
                        (values_f64[upper] as f32 - values_f64[lower] as f32) as f64
                    } else {
                        values_f64[upper] - values_f64[lower]
                    };
                    let candidate = values_f64[lower] + delta * weight;
                    if candidate.is_finite() {
                        return candidate;
                    }
                }
                (missing as f32) as f64
            })
            .collect()
    };

    for heights_f32_flag in [false, true] {
        for values_f32_flag in [false, true] {
            for target_f32_flag in [false, true] {
                let precision = Precision {
                    heights_f32: heights_f32_flag,
                    values_f32: values_f32_flag,
                    target_f32: target_f32_flag,
                };
                let target_src: Vec<f64> = if target_f32_flag {
                    target_f32.iter().map(|&v| f64::from(v)).collect()
                } else {
                    target_f64.clone()
                };
                let want = reference(&target_src, precision, -9999.0);
                let got = interpolate(
                    &heights_f64,
                    &values_f64,
                    &target_src,
                    levels,
                    precision,
                    -9999.0,
                );
                for i in 0..cells {
                    assert_eq!(got[i].to_bits(), want[i].to_bits());
                }
                if heights_f32_flag && values_f32_flag {
                    let mut got_f32 = vec![0.0_f64; cells];
                    if target_f32_flag {
                        interpolate_f32_into(
                            &heights_f32,
                            &values_f32,
                            TargetSlice::Single(&target_f32),
                            levels,
                            -9999.0,
                            &mut got_f32,
                        );
                    } else {
                        interpolate_f32_into(
                            &heights_f32,
                            &values_f32,
                            TargetSlice::Double(&target_f64),
                            levels,
                            -9999.0,
                            &mut got_f32,
                        );
                    }
                    for i in 0..cells {
                        assert_eq!(got_f32[i].to_bits(), want[i].to_bits());
                    }
                }
            }
        }
    }
}
