use super::*;

#[test]
fn ehi_keeps_signed_helicity_scaling_and_missing_inputs() {
    assert_eq!(evaluate(Diagnostic::Ehi, &[1600.0f64, 200.0]), 2.0);
    assert_eq!(evaluate(Diagnostic::Ehi, &[1600.0f32, -100.0]), -1.0);
    assert!(evaluate(Diagnostic::Ehi, &[f64::NAN, 200.0]).is_nan());
}

#[test]
fn supercell_shear_gate_and_saturation_match_the_fixed_layer_definition() {
    for (shear, expected) in [(9.99, 0.0), (10.0, 1.0), (20.0, 2.0), (50.0, 2.0)] {
        assert_eq!(
            evaluate(Diagnostic::Scp, &[1000.0f64, 100.0, shear, 0.0]),
            expected
        );
    }
    assert_eq!(
        evaluate(Diagnostic::Scp, &[-100.0f32, 100.0, 20.0, 0.0]),
        0.0
    );
    assert!(evaluate(Diagnostic::Scp, &[f64::NAN, 100.0, 20.0, 0.0]).is_nan());
    assert!(evaluate(Diagnostic::Scp, &[1000.0, 100.0, f64::NAN, 0.0]).is_nan());
}

#[test]
fn tornado_lcl_cin_and_shear_terms_preserve_their_thresholds() {
    let base = [1500.0f64, 1000.0, 150.0, 20.0, 0.0, -50.0];
    assert_eq!(evaluate(Diagnostic::Stp, &base), 1.0);
    for (index, value, expected) in [
        (1, 1500.0, 0.5),
        (1, 2000.0, 0.0),
        (3, 12.49, 0.0),
        (3, 30.0, 1.5),
        (3, 40.0, 1.5),
        (5, -125.0, 0.5),
        (5, -200.0, 0.0),
    ] {
        let mut values = base;
        values[index] = value;
        assert_eq!(evaluate(Diagnostic::Stp, &values), expected);
    }
    for index in 0..base.len() {
        let mut values = base;
        values[index] = f64::NAN;
        assert!(evaluate(Diagnostic::Stp, &values).is_nan());
    }
}

#[test]
fn stp_surface_lcl_derives_lifting_condensation_level_from_two_metre_spread() {
    // 8 C dewpoint depression -> 1000 m LCL -> LCL term = 1.0 -> STP = 1.0.
    assert_eq!(
        evaluate(
            Diagnostic::StpSurfaceLcl,
            &[1500.0f64, 293.15, 285.15, 150.0, 20.0, 0.0, -50.0],
        ),
        1.0
    );
    // Supersaturated input clamps spread at 0 m -> LCL term = 1.0 -> STP = 1.0.
    assert_eq!(
        evaluate(
            Diagnostic::StpSurfaceLcl,
            &[1500.0f64, 290.15, 291.15, 150.0, 20.0, 0.0, -50.0],
        ),
        1.0
    );
    // 12 C spread -> 1500 m LCL -> LCL term = 0.5 -> STP = 0.5.
    assert_eq!(
        evaluate(
            Diagnostic::StpSurfaceLcl,
            &[1500.0f64, 297.15, 285.15, 150.0, 20.0, 0.0, -50.0],
        ),
        0.5
    );
    // >= 16 C spread -> >= 2000 m LCL -> LCL term = 0.0 -> STP = 0.0.
    assert_eq!(
        evaluate(
            Diagnostic::StpSurfaceLcl,
            &[1500.0f64, 301.15, 285.15, 150.0, 20.0, 0.0, -50.0],
        ),
        0.0
    );
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(evaluate(
            Diagnostic::StpSurfaceLcl,
            &[1500.0f64, invalid, 285.15, 150.0, 20.0, 0.0, -50.0],
        )
        .is_nan());
        assert!(evaluate(
            Diagnostic::StpSurfaceLcl,
            &[1500.0f64, 293.15, invalid, 150.0, 20.0, 0.0, -50.0],
        )
        .is_nan());
    }
}

#[test]
fn surface_lcl_converts_kelvin_dewpoint_depression_to_metres() {
    let kind = Diagnostic::parse("surface-lcl").expect("surface-lcl diagnostic");
    assert_eq!(kind.arity(), 2);
    assert_eq!(evaluate(kind, &[293.15f64, 285.15]), 1000.0);
    assert_eq!(evaluate(kind, &[285.15f64, 290.15]), 0.0);
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(evaluate(kind, &[invalid, 285.15]).is_nan());
        assert!(evaluate(kind, &[293.15, invalid]).is_nan());
    }
}

#[test]
fn lapse_uses_geopotential_thickness_and_refuses_collapsed_layers() {
    assert_eq!(
        evaluate(Diagnostic::Lapse, &[280.0f32, 260.0, 3000.0, 5500.0]),
        8.0
    );
    for top in [2900.0, 3000.0, 3100.0, f64::NAN] {
        assert!(evaluate(Diagnostic::Lapse, &[280.0f64, 260.0, 3000.0, top]).is_nan());
    }
}

#[test]
fn precipitation_type_is_a_flag_and_keeps_invalid_cells_missing() {
    assert_eq!(
        evaluate(Diagnostic::PrecipitationType, &[0.001f64, 1.0]),
        3.6
    );
    assert_eq!(
        evaluate(Diagnostic::PrecipitationType, &[0.001f32, 0.0]),
        0.0
    );
    for pair in [
        [-0.001, 1.0],
        [f64::INFINITY, 1.0],
        [0.001, 0.5],
        [0.001, 2.0],
        [0.001, f64::NAN],
    ] {
        assert!(evaluate(Diagnostic::PrecipitationType, &pair).is_nan());
    }
    assert!(precipitation_type(0.001f32, 1.0 + 1e-12).is_nan());
}

#[test]
fn thetae_reuses_bolton_liquid_water_physics_and_requires_actual_surface_pressure() {
    let result = evaluate(Diagnostic::ThetaE, &[85000.0f64, 293.15, 291.15]);
    assert!((result - 353.898874).abs() < 0.000001);
    for pressure in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(evaluate(Diagnostic::ThetaE, &[pressure, 293.15, 288.15]).is_nan());
    }
    assert!(evaluate(Diagnostic::ThetaE, &[100000.0f64, 0.0, 288.15]).is_nan());
}

#[test]
fn single_rate_uses_the_original_double_flag_even_at_a_chunk_boundary() {
    let mut flags = vec![1.0; 4098];
    flags[4095] = 1.0 + f64::EPSILON;
    flags[4096] = f64::MIN_POSITIVE;
    flags[4097] = 0.0;
    let views = [BufferView::Single(&[0.5]), BufferView::Double(&flags)];
    let OutputBuffer::Single(rates) =
        evaluate_views(Diagnostic::PrecipitationType, &views, flags.len(), true)
    else {
        panic!("rate precision must determine the output type");
    };
    assert_eq!(rates[4094], 1800.0);
    assert!(rates[4095].is_nan());
    assert!(rates[4096].is_nan());
    assert_eq!(rates[4097], 0.0);
}

#[test]
fn specialized_evaluate_views_matches_scalar_reference_bit_for_bit() {
    use crate::numeric_grid::{BufferView, OutputBuffer};

    let n = 5_000usize;
    let f32_cols: Vec<Vec<f32>> = (0..7)
        .map(|k| {
            (0..n)
                .map(|i| {
                    if i % 37 == k {
                        f32::NAN
                    } else if i % 71 == k {
                        f32::INFINITY
                    } else {
                        match k {
                            0 => (i as f32 * 0.7) - 50.0,   // cape / rate / p
                            1 => 275.0 + (i % 40) as f32,   // tmp2m / lcl / srh / flag
                            2 => 268.0 + (i % 35) as f32,   // dpt2m / u / z700
                            3 => 15.0 + (i % 50) as f32,    // srh / v / z500
                            4 => -10.0 + (i % 40) as f32,   // shr_u
                            5 => -220.0 + (i % 250) as f32, // cin / shr_v
                            _ => -180.0 + (i % 200) as f32, // cin for stp_surface_lcl
                        }
                    }
                })
                .collect()
        })
        .collect();
    let f64_cols: Vec<Vec<f64>> = f32_cols
        .iter()
        .map(|col| col.iter().map(|&v| f64::from(v) + 1e-7).collect())
        .collect();
    let flags_f32: Vec<f32> = (0..n).map(|i| (i % 3) as f32).collect();
    let flags_f64: Vec<f64> = (0..n).map(|i| (i % 3) as f64).collect();
    let p_pa: Vec<f32> = (0..n)
        .map(|i| 70_000.0 + (i % 350) as f32 * 100.0)
        .collect();
    let p_pa_f64: Vec<f64> = p_pa.iter().map(|&v| f64::from(v) + 1e-4).collect();

    for kind in [
        Diagnostic::Ehi,
        Diagnostic::Scp,
        Diagnostic::Stp,
        Diagnostic::StpSurfaceLcl,
        Diagnostic::SurfaceLcl,
        Diagnostic::Lapse,
        Diagnostic::PrecipitationType,
        Diagnostic::ThetaE,
    ] {
        let arity = kind.arity();
        // 1. Full f32 slice fast path
        let views_f32: Vec<BufferView<'_>> = match kind {
            Diagnostic::PrecipitationType => vec![
                BufferView::Single(&f32_cols[0]),
                BufferView::Single(&flags_f32),
            ],
            Diagnostic::ThetaE => vec![
                BufferView::Single(&p_pa),
                BufferView::Single(&f32_cols[1]),
                BufferView::Single(&f32_cols[2]),
            ],
            _ => (0..arity)
                .map(|k| BufferView::Single(&f32_cols[k]))
                .collect(),
        };
        let check_single = |views: &[BufferView<'_>]| {
            let OutputBuffer::Single(actual_values) = evaluate_views(kind, views, n, true) else {
                panic!("expected Single output");
            };
            for (i, &actual) in actual_values.iter().enumerate() {
                let expected = if matches!(kind, Diagnostic::PrecipitationType) {
                    precipitation_type(views[0].value(i) as f32, views[1].value(i))
                } else {
                    let mut v = [0.0f32; 7];
                    for (slot, view) in v.iter_mut().zip(views) {
                        *slot = view.value(i) as f32;
                    }
                    evaluate(kind, &v)
                };
                assert_eq!(actual.is_nan(), expected.is_nan());
                if !expected.is_nan() {
                    assert_eq!(actual.to_bits(), expected.to_bits());
                }
            }
            assert!(actual_values.iter().any(|v| v.is_finite()));
        };
        check_single(&views_f32);

        // 2. Scalar-broadcast f32 (or mixed single rate + f64 flag for PrecipitationType)
        let scalar_flag = [1.0_f64];
        let scalar_val = [285.0_f32];
        let mut mixed_views = views_f32.clone();
        mixed_views[1] = if matches!(kind, Diagnostic::PrecipitationType) {
            BufferView::Double(&scalar_flag)
        } else {
            BufferView::Single(&scalar_val)
        };
        check_single(&mixed_views);

        // 3. Double precision path
        let views_f64: Vec<BufferView<'_>> = match kind {
            Diagnostic::PrecipitationType => vec![
                BufferView::Double(&f64_cols[0]),
                BufferView::Double(&flags_f64),
            ],
            Diagnostic::ThetaE => vec![
                BufferView::Double(&p_pa_f64),
                BufferView::Double(&f64_cols[1]),
                BufferView::Double(&f64_cols[2]),
            ],
            _ => (0..arity)
                .map(|k| BufferView::Double(&f64_cols[k]))
                .collect(),
        };
        let check_double = |views: &[BufferView<'_>]| {
            let OutputBuffer::Double(got_f64) = evaluate_views(kind, views, n, false) else {
                panic!("expected Double output");
            };
            for (i, &actual) in got_f64.iter().enumerate() {
                let expected = if matches!(kind, Diagnostic::PrecipitationType) {
                    precipitation_type(views[0].value(i), views[1].value(i))
                } else {
                    let mut v = [0.0f64; 7];
                    for (slot, view) in v.iter_mut().zip(views) {
                        *slot = view.value(i);
                    }
                    evaluate(kind, &v)
                };
                assert_eq!(actual.is_nan(), expected.is_nan());
                if !expected.is_nan() {
                    assert_eq!(actual.to_bits(), expected.to_bits());
                }
            }
            assert!(got_f64.iter().any(|v| v.is_finite()));
        };
        check_double(&views_f64);
        let mut mixed = views_f64;
        mixed[1] = if matches!(kind, Diagnostic::PrecipitationType) {
            BufferView::Single(&[1.0])
        } else {
            BufferView::Single(&scalar_val)
        };
        check_double(&mixed);
    }
}
