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

fn column_reference(
    heights: &[f64],
    values: &[f64],
    target: &[f64],
    levels: usize,
    precision: Precision,
    missing: f64,
) -> Vec<f64> {
    let cells = target.len();
    (0..cells)
        .map(|cell| {
            let t = target[cell];
            for level in 0..levels.saturating_sub(1) {
                let lower = level * cells + cell;
                let upper = lower + cells;
                let (low, high) = (heights[lower], heights[upper]);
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
                    (values[upper] as f32 - values[lower] as f32) as f64
                } else {
                    values[upper] - values[lower]
                };
                let candidate = values[lower] + delta * weight;
                if candidate.is_finite() {
                    return candidate;
                }
            }
            (missing as f32) as f64
        })
        .collect()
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
    let heights_f64_from_f32: Vec<f64> = heights_f32.iter().map(|&v| f64::from(v)).collect();
    let values_f64_from_f32: Vec<f64> = values_f32.iter().map(|&v| f64::from(v)).collect();
    let eps = f64::exp2(-30.0);
    let mut heights_f64_genuine: Vec<f64> = heights_f64_from_f32
        .iter()
        .enumerate()
        .map(|(i, &v)| if i % 3 == 0 { v + eps } else { v })
        .collect();
    let mut values_f64_genuine: Vec<f64> = values_f64_from_f32
        .iter()
        .enumerate()
        .map(|(i, &v)| if i % 2 == 1 { v + eps } else { v })
        .collect();
    let mut target_f64: Vec<f64> = target_f32
        .iter()
        .enumerate()
        .map(|(i, &v)| f64::from(v) + if i % 5 == 0 { 1e-4 } else { 0.0 })
        .collect();

    // Dedicated f64 bracket where f32 rounding of the value delta changes the result.
    let probe_cell = TILE_CELLS + 5;
    heights_f64_genuine[probe_cell] = 0.0;
    heights_f64_genuine[cells + probe_cell] = 2.0;
    values_f64_genuine[probe_cell] = 0.0;
    values_f64_genuine[cells + probe_cell] = 1.0 + eps;
    target_f64[probe_cell] = 1.0;

    let probe_double = interpolate(&[0.0, 2.0], &[0.0, 1.0 + eps], &[1.0], 2, DOUBLE, -9999.0);
    let probe_ref = column_reference(&[0.0, 2.0], &[0.0, 1.0 + eps], &[1.0], 2, DOUBLE, -9999.0);
    let probe_f32_delta = interpolate(
        &[0.0, 2.0],
        &[0.0, 1.0 + eps],
        &[1.0],
        2,
        Precision {
            heights_f32: false,
            values_f32: true,
            target_f32: false,
        },
        -9999.0,
    );
    assert_eq!(probe_double[0].to_bits(), probe_ref[0].to_bits());
    assert_eq!(
        probe_double[0].to_bits(),
        (0.5 + f64::exp2(-31.0)).to_bits()
    );
    assert_ne!(probe_double[0].to_bits(), probe_f32_delta[0].to_bits());

    for heights_f32_flag in [false, true] {
        for values_f32_flag in [false, true] {
            for target_f32_flag in [false, true] {
                let precision = Precision {
                    heights_f32: heights_f32_flag,
                    values_f32: values_f32_flag,
                    target_f32: target_f32_flag,
                };
                let heights_src = if heights_f32_flag {
                    &heights_f64_from_f32
                } else {
                    &heights_f64_genuine
                };
                let values_src = if values_f32_flag {
                    &values_f64_from_f32
                } else {
                    &values_f64_genuine
                };
                let target_src: Vec<f64> = if target_f32_flag {
                    target_f32.iter().map(|&v| f64::from(v)).collect()
                } else {
                    target_f64.clone()
                };
                let want = column_reference(
                    heights_src,
                    values_src,
                    &target_src,
                    levels,
                    precision,
                    -9999.0,
                );
                let got = interpolate(
                    heights_src,
                    values_src,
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

#[test]
fn sparse_unresolved_tiles_and_first_block_fallbacks_match_column_reference() {
    let cells = TILE_CELLS * 2 + 1;
    let levels = 12;
    let heights_f32: Vec<f32> = (0..levels * cells)
        .map(|i| {
            let lvl = i / cells;
            let cell = i % cells;
            (lvl as f32) * 100.0 + ((cell % 7) as f32) * 2.0
        })
        .collect();
    let mut values_f32: Vec<f32> = (0..levels * cells)
        .map(|i| ((i % 53) as f32) * 0.5 - 10.0)
        .collect();
    let mut target_f32 = vec![50.0_f32; cells];

    // Tile 0: almost all cells resolve on level 0; two sparse cells stay unresolved across
    // intermediate levels (one resolves on the last pair, one stays missing).
    target_f32[17] = 1050.0;
    target_f32[TILE_CELLS - 3] = 5000.0;

    // Tile 1: cells in block 0..SCAN_BLOCK stay high so first_block > 0 on levels 0 and 1.
    // On level 0 only a cell after SCAN_BLOCK brackets, with a NaN value so zero cells resolve
    // and the tile must stay on the all-unresolved scan path for level 1.
    for t in &mut target_f32[TILE_CELLS..TILE_CELLS * 2] {
        *t = 850.0;
    }
    let nonfinite_probe = TILE_CELLS + SCAN_BLOCK + 9;
    target_f32[nonfinite_probe] = 50.0;
    values_f32[nonfinite_probe] = f32::NAN;
    let late_prefix_probe = TILE_CELLS + SCAN_BLOCK * 2 + 5;
    target_f32[late_prefix_probe] = 150.0;
    let missing_probe = TILE_CELLS + 3;
    target_f32[missing_probe] = 9000.0;

    // Tile 2: single-cell trailing tile resolving on the final pair.
    target_f32[TILE_CELLS * 2] = 1050.0;

    let heights_f64: Vec<f64> = heights_f32.iter().map(|&v| f64::from(v)).collect();
    let values_f64: Vec<f64> = values_f32.iter().map(|&v| f64::from(v)).collect();
    let target_f64_from_f32: Vec<f64> = target_f32.iter().map(|&v| f64::from(v)).collect();
    let target_f64_double: Vec<f64> = target_f64_from_f32
        .iter()
        .enumerate()
        .map(|(i, &v)| v + if i % 9 == 0 { f64::exp2(-28.0) } else { 0.0 })
        .collect();

    let single = Precision {
        heights_f32: true,
        values_f32: true,
        target_f32: true,
    };
    let mixed = Precision {
        target_f32: false,
        ..single
    };

    let want_double = column_reference(
        &heights_f64,
        &values_f64,
        &target_f64_double,
        levels,
        DOUBLE,
        -9999.0,
    );
    let got_double = interpolate(
        &heights_f64,
        &values_f64,
        &target_f64_double,
        levels,
        DOUBLE,
        -9999.0,
    );
    let want_single = column_reference(
        &heights_f64,
        &values_f64,
        &target_f64_from_f32,
        levels,
        single,
        -9999.0,
    );
    let mut got_single = vec![0.0_f64; cells];
    interpolate_f32_into(
        &heights_f32,
        &values_f32,
        TargetSlice::Single(&target_f32),
        levels,
        -9999.0,
        &mut got_single,
    );
    let want_mixed = column_reference(
        &heights_f64,
        &values_f64,
        &target_f64_double,
        levels,
        mixed,
        -9999.0,
    );
    let mut got_mixed = vec![0.0_f64; cells];
    interpolate_f32_into(
        &heights_f32,
        &values_f32,
        TargetSlice::Double(&target_f64_double),
        levels,
        -9999.0,
        &mut got_mixed,
    );

    for i in 0..cells {
        assert_eq!(got_double[i].to_bits(), want_double[i].to_bits());
        assert_eq!(got_single[i].to_bits(), want_single[i].to_bits());
        assert_eq!(got_mixed[i].to_bits(), want_mixed[i].to_bits());
    }
    assert_eq!(got_single[TILE_CELLS - 3], -9999.0);
    assert_eq!(got_single[nonfinite_probe], -9999.0);
    assert_eq!(got_single[missing_probe], -9999.0);
    assert_ne!(got_single[17], -9999.0);
    assert_ne!(got_single[late_prefix_probe], -9999.0);
    assert_ne!(got_single[TILE_CELLS * 2], -9999.0);
}
