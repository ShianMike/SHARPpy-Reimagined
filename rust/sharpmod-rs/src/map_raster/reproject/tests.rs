use super::*;
use numpy::ndarray::{array, Array1, ShapeBuilder};

#[test]
fn product_band_edges_and_neighbors_match_the_division_rule() {
    for stride in [10.0_f64, 100.0, 1.1] {
        for band in 0..=4 {
            let edge = (f64::from(band) * stride) as f32;
            for value in [edge.next_down(), edge, edge.next_up(), -0.0, f32::MAX] {
                let v = f64::from(value);
                let cat = ((v / stride).floor() as i32).clamp(0, 3) as usize;
                let (actual, rate) = decode_ptype(value, stride);
                assert_eq!(actual, Some(cat));
                assert_eq!(rate.to_bits(), (v - cat as f64 * stride).max(0.0).to_bits());
            }
        }
        for missing in [f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
            assert_eq!(decode_ptype(missing, stride), (None, 0.0));
        }
    }
}

#[test]
fn interior_ptype_sampling_matches_the_same_stencil_at_a_wrapped_seam() {
    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let field = Array2::from_shape_fn((5, 6), |(y, x)| {
        if x == 1 && y == 1 {
            f32::NAN
        } else {
            ((x + y) % 4) as f32 * 10.0 + 0.25 * x as f32
        }
    });
    let global =
        regular_global_ptype(field.view(), (6, 4), (-180., 180., -90., 90.), scale).unwrap();
    let padded = Array2::from_shape_fn((5, 9), |(y, x)| field[[y, (x + 5) % 6]]);
    let x = Array1::from_shape_fn(24, |i| (i % 6) as f64 + 1.5);
    let y = Array1::from_shape_fn(24, |i| (i / 6) as f64 + 0.5);
    let regional = regional_ptype(padded.view(), x.view(), y.view(), (6, 4), scale).unwrap();
    assert_eq!(regional.mapv(f32::to_bits), global.mapv(f32::to_bits));
}

#[test]
fn missing_corners_have_no_category_even_with_a_zero_rate_floor() {
    let scale = PtypeScale {
        stride: 100.0,
        floor: 0.0,
        clamp: 80.0,
    };
    let mut field = Array2::from_elem((5, 6), 70.0);
    field[[1, 1]] = f32::NAN;
    field[[1, 2]] = f32::INFINITY;
    field[[2, 1]] = f32::NEG_INFINITY;
    field[[2, 2]] = f32::NAN;
    let global =
        regular_global_ptype(field.view(), (6, 4), (-180., 180., -90., 90.), scale).unwrap();
    assert!(global[[1, 1]].is_nan());
    let x = array![1.5, 2.5, -0.5];
    let y = array![1.5, 1.5, 0.0];
    let regional = regional_ptype(field.view(), x.view(), y.view(), (3, 1), scale).unwrap();
    assert!(regional[[0, 0]].is_nan());
    assert!(regional[[0, 1]].is_finite());
    assert_eq!(regional[[0, 2]], 70.0);
}

#[test]
fn invisible_ptype_cells_skip_the_outer_stencil() {
    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let invisible = bicubic_ptype(
        [f32::NAN, 0.004, 20.002, 0.0],
        (0.25, 0.75),
        scale,
        |_, _| panic!("invisible cell should skip cubic sampling"),
    );
    assert!(invisible.is_nan());
}

#[test]
fn upsampling_reconstructs_the_gradient_without_repeating_cells() {
    let source = array![[0.0, 90.0, 180.0, 270.0], [180.0, 270.0, 360.0, 450.0]];
    let projected = regular_global(source.view(), (4, 2), (-180.0, 0.0, -90.0, 90.0)).unwrap();
    // Interior columns [2, 3] reconstruct the linear ramp identically;
    // column [0, 1] smooth across the 270 -> 0 wrap seam without overshooting.
    assert_eq!(projected[[0, 2]], 157.5);
    assert_eq!(projected[[0, 3]], 202.5);
    assert_eq!(projected[[1, 2]], 247.5);
    assert_eq!(projected[[1, 3]], 292.5);
    assert!((0.0..=270.0).contains(&projected[[0, 0]]));
    assert!((0.0..=270.0).contains(&projected[[0, 1]]));
    assert!((0.0..=270.0).contains(&projected[[1, 0]]));
    assert!((0.0..=270.0).contains(&projected[[1, 1]]));
    assert!(projected[[0, 0]] < projected[[0, 1]] && projected[[0, 1]] < projected[[0, 2]]);
    assert!(projected[[1, 0]] < projected[[1, 1]] && projected[[1, 1]] < projected[[1, 2]]);
}

#[test]
fn full_stencil_falls_back_on_missing_outer_or_inner_samples() {
    let mut field = array![
        [0., 0., 0., 0.],
        [0., 4., 8., 0.],
        [0., 12., 16., 0.],
        [0., 0., 0., 0.],
    ];
    let sample = |f: &Array2<f32>| {
        regional(f.view(), array![1.25].view(), array![1.25].view(), (1, 1)).unwrap()[[0, 0]]
    };
    assert_ne!(sample(&field), 7.0);
    for missing in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        field[[0, 0]] = missing;
        assert_eq!(sample(&field), 7.0);
    }
    field[[0, 0]] = 0.0;
    field[[2, 2]] = f32::NAN;
    assert_eq!(sample(&field), 6.4);
    field[[1, 1]] = f32::NAN;
    assert!(sample(&field).is_nan());
}

#[test]
fn bicubic_preserves_native_nodes_and_clamps_overshoot() {
    // Step jump across column 1->2: Catmull-Rom would ring without inner 2x2 clamping.
    let source = array![[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 100.0, 100.0],];
    // Native grid nodes at tx = 0 stay exact; points in each interval stay inside [low, high].
    let x = array![0.0, 0.25, 1.0, 1.25, 1.75, 2.0, 2.75, 3.0];
    let y = Array1::from_elem(8, 0.0);
    let out = regional(source.view(), x.view(), y.view(), (8, 1)).unwrap();
    assert_eq!(out[[0, 0]], 0.0);
    assert_eq!(out[[0, 1]], 0.0);
    assert_eq!(out[[0, 2]], 0.0);
    assert!((0.0..=100.0).contains(&out[[0, 3]]));
    assert!((0.0..=100.0).contains(&out[[0, 4]]));
    assert_eq!(out[[0, 5]], 100.0);
    assert_eq!(out[[0, 6]], 100.0);
    assert_eq!(out[[0, 7]], 100.0);
}

#[test]
fn bilinear_neighborhood_wraps_across_the_antimeridian() {
    let source = array![[20.0, 40.0, 60.0, 100.0], [20.0, 40.0, 60.0, 100.0]];
    let left = regular_global(source.view(), (2, 1), (90.0, 180.0, -1.0, 1.0)).unwrap();
    let right = regular_global(source.view(), (2, 1), (-180.0, -90.0, -1.0, 1.0)).unwrap();
    let seam = regular_global(source.view(), (1, 1), (179.5, 180.5, -1.0, 1.0)).unwrap();
    assert!((left[[0, 0]] - 86.09375).abs() < 1e-4);
    assert!((left[[0, 1]] - 35.78125).abs() < 1e-4);
    assert_eq!(seam, array![[20.0]]);
    assert_eq!(right[[0, 0]], 20.0);
    assert!((right[[0, 1]] - 32.65625).abs() < 1e-4);
}

#[test]
fn missing_samples_keep_their_footprint_and_never_bleed_into_valid_pixels() {
    let source = array![[10.0, f32::NAN, 30.0, 40.0], [90.0, 70.0, 60.0, 50.0]];
    let projected = regular_global(source.view(), (2, 2), (-180.0, -90.0, -90.0, 90.0)).unwrap();
    assert!(projected[[0, 1]].is_nan());
    assert!((projected[[0, 0]] - 430.0 / 13.0).abs() < 1e-5);
    assert!((10.0..=90.0).contains(&projected[[1, 0]]));
    assert!((10.0..=90.0).contains(&projected[[1, 1]]));
}

#[test]
fn regional_sampling_keeps_domain_edges_and_projected_cell_positions() {
    let source = array![[10.0, 40.0], [90.0, 120.0]];
    let x = array![-0.51, -0.50, 0.25, 1.49, 1.50, f64::INFINITY];
    let y = array![0.25, 0.25, 0.25, 0.75, 0.75, 0.25];
    let values = regional(source.view(), x.view(), y.view(), (3, 2)).unwrap();
    assert!(values[[0, 0]].is_nan());
    assert_eq!(values[[0, 1]], 30.0);
    assert_eq!(values[[0, 2]], 37.5);
    assert_eq!(values[[1, 0]], 100.0);
    assert!(values[[1, 1]].is_nan());
    assert!(values[[1, 2]].is_nan());
}

#[test]
fn ptype_reprojection_never_invents_categories_or_lets_heavy_rain_swallow_frzr() {
    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    // Col 0: Sleet (30.3), Col 1: Rain (0.3) -> never produces Snow (10..) or Frzr (20..).
    let mix_and_rain = array![[30.3, 0.3], [30.3, 0.3]];
    let x = array![0.0, 0.25, 0.75, 1.0];
    let y = Array1::from_elem(4, 0.5);
    let out = regional_ptype(mix_and_rain.view(), x.view(), y.view(), (4, 1), scale).unwrap();
    for &v in out.iter() {
        assert!(v.is_finite());
        let cat = (v / 10.0).floor() as i32;
        assert!(cat == 0 || cat == 3, "unexpected category {cat} in {v}");
    }
    assert_eq!((out[[0, 1]] / 10.0).floor() as i32, 3);
    assert_eq!((out[[0, 2]] / 10.0).floor() as i32, 0);

    // Thin light freezing rain (20.04) next to heavy rain (0.40) stays Frzr until midpoint.
    let frzr_and_rain = array![[20.04, 0.40], [20.04, 0.40]];
    let x2 = array![0.0, 0.4, 0.5, 0.6, 1.0];
    let y2 = Array1::from_elem(5, 0.5);
    let band = regional_ptype(frzr_and_rain.view(), x2.view(), y2.view(), (5, 1), scale).unwrap();
    assert_eq!((band[[0, 0]] / 10.0).floor() as i32, 2);
    assert_eq!((band[[0, 1]] / 10.0).floor() as i32, 2);
    // Tie at x=0.5 resolves to Frzr (2) by hazard precedence.
    assert_eq!((band[[0, 2]] / 10.0).floor() as i32, 2);
    assert_eq!((band[[0, 3]] / 10.0).floor() as i32, 0);
    assert_eq!((band[[0, 4]] / 10.0).floor() as i32, 0);
}

#[test]
fn magnified_precipitation_matches_individual_pixels_across_gaps_and_wraps() {
    let scale = PtypeScale {
        stride: 10.,
        floor: 0.01,
        clamp: 9.9,
    };
    let field = Array2::from_shape_fn((7, 16), |(y, x)| match x {
        0..=1 => 12.5,
        4..=7 => f32::NAN,
        9..=12 => 0.0,
        _ => ((x + y) % 4) as f32 * 10. + (x + y) as f32 / 4.,
    });
    let bounds = (90., 450., -60., 60.);
    let frame = regular_global_ptype(field.view(), (64, 12), bounds, scale).unwrap();
    for y in 0..12 {
        let (top, ty) = global_row(y, 12, -60., 60., 7);
        for x in 0..64 {
            let col = global_column(x, 64, 90., 360., 16);
            let [_, left, right, _] = col.xs;
            let inner = [
                field[[top, left]],
                field[[top, right]],
                field[[top + 1, left]],
                field[[top + 1, right]],
            ];
            let expected = bicubic_ptype(inner, (col.tx, ty), scale, |sx, oy| {
                extrap_axis(top as isize + oy, 7, |row| {
                    decode_ptype(field[[row, col.xs[sx]]], scale.stride).1
                })
                .max(0.)
            });
            assert_eq!(
                frame[[y, x]].to_bits(),
                expected.to_bits(),
                "pixel ({x}, {y})"
            );
        }
    }
}

#[test]
fn ptype_feathers_wet_to_dry_edges_on_global_and_dbz_grids() {
    let rate_scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let dry_edge = array![
        [0.25, f32::NAN, f32::NAN, f32::NAN],
        [0.25, f32::NAN, f32::NAN, f32::NAN],
    ];
    // Native node at x=0 stays 0.25; x=0.25 decays smoothly rather than hard-chopping; x=0.99 drops below floor -> NaN.
    let x = array![0.0, 0.25, 0.99];
    let y = Array1::from_elem(3, 0.5);
    let feathered =
        regional_ptype(dry_edge.view(), x.view(), y.view(), (3, 1), rate_scale).unwrap();
    assert!((feathered[[0, 0]] - 0.25).abs() < 1e-5);
    assert!(feathered[[0, 1]].is_finite() && feathered[[0, 1]] > 0.01 && feathered[[0, 1]] < 0.25);
    assert!(feathered[[0, 2]].is_nan());

    // Global rate & HRRR 100-stride dBZ test.
    let global_ptype = array![
        [10.20, 10.20, 0.40, 0.40],
        [10.20, f32::NAN, 0.40, f32::NAN],
    ];
    let global_out = regular_global_ptype(
        global_ptype.view(),
        (8, 4),
        (-180.0, 180.0, -90.0, 90.0),
        rate_scale,
    )
    .unwrap();
    assert_eq!(global_out.dim(), (4, 8));
    assert!(global_out.iter().any(|v| v.is_finite()));

    let dbz_scale = PtypeScale {
        stride: 100.0,
        floor: 5.0,
        clamp: 80.0,
    };
    let dbz_grid = array![[135.0, f32::NAN], [135.0, 325.0]];
    let dx = array![0.0, 0.3, 1.0, 1.4];
    let dy = array![0.0, 0.0, 1.0, 0.5];
    let dbz_out = regional_ptype(dbz_grid.view(), dx.view(), dy.view(), (4, 1), dbz_scale).unwrap();
    assert!((dbz_out[[0, 0]] - 135.0).abs() < 1e-4);
    assert!(dbz_out[[0, 1]] > 105.0 && dbz_out[[0, 1]] < 135.0);
    assert!((dbz_out[[0, 2]] - 325.0).abs() < 1e-4);
    assert!(!dbz_out[[0, 3]].is_finite() || (dbz_out[[0, 3]] as i32) / 100 != 2);
}

#[test]
fn precipitation_floor_decision_matches_row_outer_reference_across_all_paths() {
    let scale = PtypeScale {
        stride: 100.0,
        floor: 7.5,
        clamp: 80.0,
    };
    // Interior 4x4 case where column-first binary64 rounding drops to
    // 7.499999999999999 (< floor) while the base row-outer order stays
    // 7.500000000000001 (>= floor) and retains the finite 7.5 pixel.
    let mut field = Array2::from_elem((4, 4), 7.5_f32);
    field[[1, 2]] = 8.5;
    field[[2, 2]] = 6.5;
    let mut field_f = Array2::<f32>::zeros((4, 4).f());
    field_f.assign(&field);
    assert!(field.as_slice().is_some());
    assert!(field_f.as_slice().is_none());

    let x = array![1.2];
    let y = array![1.5];
    let reg_contig = regional_ptype(field.view(), x.view(), y.view(), (1, 1), scale).unwrap();
    let reg_strided = regional_ptype(field_f.view(), x.view(), y.view(), (1, 1), scale).unwrap();
    assert!(reg_contig[[0, 0]].is_finite());
    assert!(reg_strided[[0, 0]].is_finite());
    assert_eq!(reg_contig[[0, 0]].to_bits(), 7.5_f32.to_bits());
    assert_eq!(reg_strided[[0, 0]].to_bits(), 7.5_f32.to_bits());

    // 1x1 global frame exercises `GlobalColumns::OnTheFly` at the same (1.2, 1.5) sample.
    let glob_1x1 =
        regular_global_ptype(field.view(), (1, 1), (-73.0, -71.0, -1.0, 1.0), scale).unwrap();
    let glob_1x1_f =
        regular_global_ptype(field_f.view(), (1, 1), (-73.0, -71.0, -1.0, 1.0), scale).unwrap();
    assert!(glob_1x1[[0, 0]].is_finite());
    assert!(glob_1x1_f[[0, 0]].is_finite());
    assert_eq!(glob_1x1[[0, 0]].to_bits(), 7.5_f32.to_bits());
    assert_eq!(glob_1x1_f[[0, 0]].to_bits(), 7.5_f32.to_bits());

    // 4x4 global frame exercises `GlobalColumns::Cached` at pixel (row = 2, col = 1).
    let glob_4x4 =
        regular_global_ptype(field.view(), (4, 4), (-75.0, -67.0, -3.0, 5.0), scale).unwrap();
    let glob_4x4_f =
        regular_global_ptype(field_f.view(), (4, 4), (-75.0, -67.0, -3.0, 5.0), scale).unwrap();
    assert!(glob_4x4[[2, 1]].is_finite());
    assert!(glob_4x4_f[[2, 1]].is_finite());
    assert_eq!(glob_4x4[[2, 1]].to_bits(), 7.5_f32.to_bits());
    assert_eq!(glob_4x4_f[[2, 1]].to_bits(), 7.5_f32.to_bits());

    // Boundary-extrapolated 3x4 grid (`top = 1`, `top + 2 == rows`) at `(1.2, 1.5)` / `-45°`:
    // row 2 extrap gives `2 * 6.5 - 8.5 = 4.5`, paired with `10.5` at row 0 so the
    // vertical average is again 7.5 right on the floor boundary.
    let mut edge = Array2::from_elem((3, 4), 7.5_f32);
    edge[[0, 2]] = 10.5;
    edge[[1, 2]] = 8.5;
    edge[[2, 2]] = 6.5;
    let mut edge_f = Array2::<f32>::zeros((3, 4).f());
    edge_f.assign(&edge);

    let ref_edge = {
        let wx = catmull_rom_weights(1.2_f64 - 1.0);
        let wy = catmull_rom_weights(0.5);
        let inner = [edge[[1, 1]], edge[[1, 2]], edge[[2, 1]], edge[[2, 2]]];
        let decoded = inner.map(|v| decode_ptype(v, scale.stride));
        let mut cubic = 0.0;
        for (uy, &wy_val) in wy.iter().enumerate() {
            let oy = uy as isize - 1;
            for (ux, &wx_val) in wx.iter().enumerate() {
                let rate =
                    extrap_axis(1 + oy, 3, |ry| decode_ptype(edge[[ry, ux]], scale.stride).1)
                        .max(0.0);
                cubic += rate * wx_val * wy_val;
            }
        }
        finish_bicubic_ptype(decoded, 6.5, 8.5, 1.2_f64 - 1.0, 0.5, scale, cubic)
    };
    assert_eq!(ref_edge, 7.5);

    let edge_reg = regional_ptype(edge.view(), x.view(), y.view(), (1, 1), scale).unwrap();
    let edge_reg_f = regional_ptype(edge_f.view(), x.view(), y.view(), (1, 1), scale).unwrap();
    let edge_glob =
        regular_global_ptype(edge.view(), (1, 1), (-73.0, -71.0, -46.0, -44.0), scale).unwrap();
    let edge_glob_f =
        regular_global_ptype(edge_f.view(), (1, 1), (-73.0, -71.0, -46.0, -44.0), scale).unwrap();
    assert_eq!(edge_reg[[0, 0]], 7.5);
    assert_eq!(edge_reg_f[[0, 0]], 7.5);
    assert_eq!(edge_glob[[0, 0]], 7.5);
    assert_eq!(edge_glob_f[[0, 0]], 7.5);
}

#[test]
fn bounded_global_column_stencils_and_scratch_fallbacks_preserve_exact_outputs() {
    let budget = OptionalMemoryBudget::global();
    assert!(GlobalColumns::new(64, 4, -180.0, 360.0, 36, budget)
        .cached()
        .is_some());
    assert!(GlobalColumns::new(64, 3, -180.0, 360.0, 36, budget)
        .cached()
        .is_none());
    assert!(GlobalColumns::new(
        MAX_PRECOMPUTED_GLOBAL_COLUMNS + 1,
        8,
        -180.0,
        360.0,
        36,
        budget,
    )
    .cached()
    .is_none());

    let on_the_fly = GlobalColumns::new(64, 2, -180.0, 360.0, 36, budget);
    assert!(try_separable_runs(&on_the_fly, 64, 128, 36, budget).is_none());
    let cached = GlobalColumns::new(8, 4, -180.0, 360.0, 72, budget);
    // `columns (72) > cells (32)` skips per-worker separable scratch for tiny frames.
    assert!(try_separable_runs(&cached, 8, 32, 72, budget).is_none());
    let too_many_cols = GlobalColumns::new(64, 512, -10.0, 20.0, MAX_SEPARABLE_COLUMNS + 1, budget);
    assert!(try_separable_runs(
        &too_many_cols,
        64,
        64 * 512,
        MAX_SEPARABLE_COLUMNS + 1,
        budget
    )
    .is_none());

    let field = Array2::from_shape_fn((8, 20), |(r, c)| {
        if r == 2 && c == 5 {
            f32::NAN
        } else {
            250.0 + (r as f32 * 0.31).sin() * 15.0 + (c as f32 * 0.23).cos() * 9.0
        }
    });
    let mut field_f = Array2::<f32>::zeros((8, 20).f());
    field_f.assign(&field);

    // Exercise `OnTheFly` (> MAX_PRECOMPUTED_GLOBAL_COLUMNS) across antimeridian wrap & pole rows.
    let wide = (MAX_PRECOMPUTED_GLOBAL_COLUMNS + 19, 5);
    let bounds = (120.0, 480.0, -90.0, 90.0);
    let scalar_wide = regular_global(field.view(), wide, bounds).unwrap();
    let scalar_wide_f = regular_global(field_f.view(), wide, bounds).unwrap();
    assert_eq!(
        scalar_wide.mapv(f32::to_bits),
        scalar_wide_f.mapv(f32::to_bits)
    );

    // Exercise the actual `regular_global` row callback (`sample_global_scalar_output_row`)
    // when per-worker scratch allocation fails (`col_y == None`), and compare its full written
    // output buffer against the `Some(&mut scratch)` separable path.
    let (sep_w, sep_h) = (48usize, 12usize);
    let sep_bounds = (140.0, 230.0, -90.0, 90.0);
    let sep_cols = GlobalColumns::new(sep_w, sep_h, 140.0, 90.0, 20, budget);
    let sep_runs = try_separable_runs(&sep_cols, sep_w, sep_w * sep_h, 20, budget).unwrap();
    let cached_cols = sep_cols.cached().unwrap();
    let sep_out = regular_global(field.view(), (sep_w, sep_h), sep_bounds).unwrap();
    let flat = field.as_slice().unwrap();

    let mut callback_none_out = Array2::from_elem((sep_h, sep_w), f32::NEG_INFINITY);
    let mut callback_some_out = Array2::from_elem((sep_h, sep_w), f32::NEG_INFINITY);
    let mut scratch = vec![0.0_f64; 20];
    for y in 0..sep_h {
        let row_pos = global_row(y, sep_h, -90.0, 90.0, 8);
        sample_global_scalar_output_row(
            flat,
            (8, 20),
            row_pos,
            cached_cols,
            &sep_runs.runs,
            None,
            callback_none_out.row_mut(y).as_slice_mut().unwrap(),
        );
        sample_global_scalar_output_row(
            flat,
            (8, 20),
            row_pos,
            cached_cols,
            &sep_runs.runs,
            Some(scratch.as_mut_slice()),
            callback_some_out.row_mut(y).as_slice_mut().unwrap(),
        );
    }
    assert_eq!(
        sep_out.mapv(f32::to_bits),
        callback_some_out.mapv(f32::to_bits)
    );
    assert_eq!(
        sep_out.mapv(f32::to_bits),
        callback_none_out.mapv(f32::to_bits)
    );

    // Separate algorithm check: direct `sample_global_scalar_row_direct` vs separable `sep_out`.
    for y in 0..sep_h {
        let mut direct_row = vec![f32::NEG_INFINITY; sep_w];
        sample_global_scalar_row_direct(
            flat,
            8,
            20,
            global_row(y, sep_h, -90.0, 90.0, 8),
            (0..sep_w).map(|x| global_column(x, sep_w, 140.0, 90.0, 20)),
            &mut direct_row,
        );
        for x in 0..sep_w {
            assert_eq!(sep_out[[y, x]].to_bits(), direct_row[x].to_bits());
        }
    }

    // Exercise `OnTheFly` (> MAX_PRECOMPUTED_GLOBAL_COLUMNS) for `regular_global_ptype`.
    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let ptype = Array2::from_shape_fn((8, 20), |(r, c)| match (r % 4, c % 5) {
        (0, 0..=1) => f32::NAN,
        (1..=2, 2..=3) => 21.5,
        _ => ((r + c) % 4) as f32 * 10.0 + ((r * 2 + c) % 7) as f32 * 0.2,
    });
    let mut ptype_f = Array2::<f32>::zeros((8, 20).f());
    ptype_f.assign(&ptype);
    let ptype_wide = regular_global_ptype(ptype.view(), wide, bounds, scale).unwrap();
    let ptype_wide_f = regular_global_ptype(ptype_f.view(), wide, bounds, scale).unwrap();
    assert_eq!(
        ptype_wide.mapv(f32::to_bits),
        ptype_wide_f.mapv(f32::to_bits)
    );
}

#[test]
fn contiguous_and_strided_fast_paths_match_bit_for_bit_across_all_modes() {
    let field = Array2::from_shape_fn((24, 36), |(r, c)| {
        if (r == 5 && c == 7) || (r == 0 && c == 0) || (r == 23 && c == 35) {
            f32::NAN
        } else if r == 11 && c == 18 {
            f32::INFINITY
        } else {
            280.0 + 18.0 * (r as f32 * 0.21).sin() * (c as f32 * 0.17).cos()
        }
    });
    // Fortran-ordered copy forces `as_slice() == None` (the strided fallback path).
    let mut fortran = Array2::<f32>::zeros((24, 36).f());
    fortran.assign(&field);
    assert!(field.as_slice().is_some());
    assert!(fortran.as_slice().is_none());

    // 1. regular_global: separable global, separable zoomed, and direct downsampled (`touched >= 3*width`)
    for (size, bounds) in [
        ((72, 48), (-180.0, 180.0, -90.0, 90.0)),
        ((48, 32), (140.0, 230.0, -85.0, 85.0)),
        ((6, 12), (-180.0, 180.0, -90.0, 90.0)),
    ] {
        let a = regular_global(field.view(), size, bounds).unwrap();
        let b = regular_global(fortran.view(), size, bounds).unwrap();
        assert_eq!(a.mapv(f32::to_bits), b.mapv(f32::to_bits));
    }

    // 2. regional: > 4,096 cells to cover a full 4,096-cell chunk and a partial second chunk
    // across interior stencils, boundary extrapolation, out-of-domain edges, and NaN/Inf footprints.
    let (w, h) = (73usize, 64usize);
    assert!(w * h > 4096);
    let x = Array1::from_shape_fn(w * h, |i| -0.75 + (i % w) as f64 * (37.5 / (w - 1) as f64));
    let y = Array1::from_shape_fn(w * h, |i| -0.75 + (i / w) as f64 * (24.5 / (h - 1) as f64));
    let ra = regional(field.view(), x.view(), y.view(), (w, h)).unwrap();
    let rb = regional(fortran.view(), x.view(), y.view(), (w, h)).unwrap();
    assert_eq!(ra.mapv(f32::to_bits), rb.mapv(f32::to_bits));
    let ra_tail = &ra.as_slice().unwrap()[4096..];
    assert!(ra_tail.iter().any(|v| v.is_finite()));
    assert!(ra_tail.iter().any(|v| v.is_nan()));

    // 3. regular_global_ptype and regional_ptype: dry, constant wet, mixed categories, boundary rows
    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let ptype = Array2::from_shape_fn((24, 36), |(r, c)| match (r % 6, c % 7) {
        (0..=1, 0..=2) => f32::NAN,
        (2..=3, 3..=5) => 12.5, // constant wet interior blocks
        _ => ((r + c) % 4) as f32 * 10.0 + ((r * 3 + c) % 9) as f32 * 0.25,
    });
    let mut ptype_f = Array2::<f32>::zeros((24, 36).f());
    ptype_f.assign(&ptype);
    for (size, bounds) in [
        ((72, 48), (-180.0, 180.0, -90.0, 90.0)),
        ((48, 32), (140.0, 230.0, -90.0, 90.0)),
        ((8, 16), (-180.0, 180.0, -90.0, 90.0)),
    ] {
        let a = regular_global_ptype(ptype.view(), size, bounds, scale).unwrap();
        let b = regular_global_ptype(ptype_f.view(), size, bounds, scale).unwrap();
        assert_eq!(a.mapv(f32::to_bits), b.mapv(f32::to_bits));
    }
    let pa = regional_ptype(ptype.view(), x.view(), y.view(), (w, h), scale).unwrap();
    let pb = regional_ptype(ptype_f.view(), x.view(), y.view(), (w, h), scale).unwrap();
    assert_eq!(pa.mapv(f32::to_bits), pb.mapv(f32::to_bits));
    let pa_tail = &pa.as_slice().unwrap()[4096..];
    assert!(pa_tail.iter().any(|v| v.is_finite()));
    assert!(pa_tail.iter().any(|v| v.is_nan()));

    // Verify zero/negative-zero constant squares with zero floor match strided path bit-for-bit.
    let zero_scale = PtypeScale {
        stride: 10.0,
        floor: 0.0,
        clamp: 9.9,
    };
    let signed_zeros = array![[0.0, -0.0, 0.0, -0.0], [-0.0, 0.0, -0.0, 0.0]];
    let mut signed_zeros_f = Array2::<f32>::zeros((2, 4).f());
    signed_zeros_f.assign(&signed_zeros);
    let zx = array![0.25, 1.5, 2.75];
    let zy = array![0.5, 0.5, 0.5];
    let za = regional_ptype(
        signed_zeros.view(),
        zx.view(),
        zy.view(),
        (3, 1),
        zero_scale,
    )
    .unwrap();
    let zb = regional_ptype(
        signed_zeros_f.view(),
        zx.view(),
        zy.view(),
        (3, 1),
        zero_scale,
    )
    .unwrap();
    assert_eq!(za.mapv(f32::to_bits), zb.mapv(f32::to_bits));

    // Verify separable vs non-separable 16-term scalar sum achieves 0-ULP bit-exact
    // parity with identical NaN footprints across interior, boundary, and wrapped pixels.
    let ref_bicubic = |inner: [f32; 4],
                       (tx, ty): (f64, f64),
                       (nx, ny): (usize, usize),
                       sample: &dyn Fn(usize, isize) -> f64|
     -> f32 {
        if !inner[2 * ny + nx].is_finite() {
            return f32::NAN;
        }
        let wx = catmull_rom_weights(tx);
        let wy = catmull_rom_weights(ty);
        let mut cubic = 0.0;
        for (uy, &wy_val) in wy.iter().enumerate() {
            let oy = uy as isize - 1;
            for (ux, &wx_val) in wx.iter().enumerate() {
                cubic += sample(ux, oy) * wx_val * wy_val;
            }
        }
        finish_bicubic_scalar(inner, tx, ty, cubic)
    };
    let global_out = regular_global(field.view(), (48, 32), (140.0, 230.0, -90.0, 90.0)).unwrap();
    for row_idx in 0..32 {
        let (top, ty) = global_row(row_idx, 32, -90.0, 90.0, 24);
        let bottom = (top + 1).min(23);
        let near_y = usize::from(ty >= 0.5);
        for col_idx in 0..48 {
            let col = global_column(col_idx, 48, 140.0, 90.0, 36);
            let [_, left, right, _] = col.xs;
            let inner = [
                field[[top, left]],
                field[[top, right]],
                field[[bottom, left]],
                field[[bottom, right]],
            ];
            let expected = ref_bicubic(inner, (col.tx, ty), (col.near_x, near_y), &|sx, oy| {
                extrap_axis(top as isize + oy, 24, |ry| {
                    f64::from(field[[ry, col.xs[sx]]])
                })
            });
            let actual = global_out[[row_idx, col_idx]];
            assert_eq!(actual.is_nan(), expected.is_nan());
            if !actual.is_nan() {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
        }
    }
}

#[test]
fn scalar_cancellation_and_rounding_midpoint_stencils_match_row_outer_reference() {
    let assert_forced_scratch_rows =
        |source: &Array2<f32>, bounds: (f64, f64, f64, f64), expected_frame: &Array2<f32>| {
            let (rows, columns) = source.dim();
            let (height, width) = expected_frame.dim();
            let (west, east, south, north) = bounds;
            let counter = AtomicUsize::new(0);
            let budget = OptionalMemoryBudget {
                in_use: &counter,
                limit: MAX_GLOBAL_OPTIONAL_BYTES,
            };
            let cols_map = GlobalColumns::new(width, height, west, east - west, columns, budget);
            let sep_runs =
                try_separable_runs(&cols_map, width, width * height, columns, budget).unwrap();
            let cached_cols = cols_map.cached().unwrap();
            let flat = source.as_slice().unwrap();

            let mut out_none = Array2::from_elem((height, width), f32::NEG_INFINITY);
            let mut out_some = Array2::from_elem((height, width), f32::NEG_INFINITY);
            let mut scratch = vec![0.0_f64; columns];
            for row_idx in 0..height {
                let row_pos = global_row(row_idx, height, south, north, rows);
                sample_global_scalar_output_row(
                    flat,
                    (rows, columns),
                    row_pos,
                    cached_cols,
                    &sep_runs.runs,
                    None,
                    out_none.row_mut(row_idx).as_slice_mut().unwrap(),
                );
                sample_global_scalar_output_row(
                    flat,
                    (rows, columns),
                    row_pos,
                    cached_cols,
                    &sep_runs.runs,
                    Some(scratch.as_mut_slice()),
                    out_some.row_mut(row_idx).as_slice_mut().unwrap(),
                );
            }
            assert_eq!(
                out_none.mapv(f32::to_bits),
                expected_frame.mapv(f32::to_bits)
            );
            assert_eq!(
                out_some.mapv(f32::to_bits),
                expected_frame.mapv(f32::to_bits)
            );
        };

    let field = array![
        [0.0_f32, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 1.0],
        [0.0, 0.0, -1.0, -1.0],
        [0.0, 0.0, 0.0, 0.0],
    ];
    let mut field_f = Array2::<f32>::zeros((4, 4).f());
    field_f.assign(&field);
    assert!(field.as_slice().is_some());
    assert!(field_f.as_slice().is_none());

    let tx = 1.2_f64 - 1.0;
    let ty = 0.5_f64;
    let wx = catmull_rom_weights(tx);
    let wy = catmull_rom_weights(ty);
    let mut cubic_ref = 0.0_f64;
    for (uy, &wy_val) in wy.iter().enumerate() {
        for (ux, &wx_val) in wx.iter().enumerate() {
            cubic_ref += f64::from(field[[uy, ux]]) * wx_val * wy_val;
        }
    }
    let expected = finish_bicubic_scalar(
        [field[[1, 1]], field[[1, 2]], field[[2, 1]], field[[2, 2]]],
        tx,
        ty,
        cubic_ref,
    );
    assert_ne!(expected, 0.0_f32);
    assert_eq!(expected.to_bits(), (1.7347235e-18_f32).to_bits());

    // 1. Regional scalar `(1.2, 1.5)` across contiguous and strided layouts.
    let x = array![1.2];
    let y = array![1.5];
    let reg_contig = regional(field.view(), x.view(), y.view(), (1, 1)).unwrap();
    let reg_strided = regional(field_f.view(), x.view(), y.view(), (1, 1)).unwrap();
    assert_eq!(reg_contig[[0, 0]].to_bits(), expected.to_bits());
    assert_eq!(reg_strided[[0, 0]].to_bits(), expected.to_bits());

    // 2. Global scalar 1x1 `(-73, -71, -1, 1)` (`OnTheFly` direct) across contiguous and strided.
    let glob_1x1 = regular_global(field.view(), (1, 1), (-73.0, -71.0, -1.0, 1.0)).unwrap();
    let glob_1x1_f = regular_global(field_f.view(), (1, 1), (-73.0, -71.0, -1.0, 1.0)).unwrap();
    assert_eq!(glob_1x1[[0, 0]].to_bits(), expected.to_bits());
    assert_eq!(glob_1x1_f[[0, 0]].to_bits(), expected.to_bits());

    // 3. Global scalar 4x4 `(-75, -67, -3, 5)` (`Cached` separable path at pixel `[2, 1]`)
    // plus explicit `sample_global_scalar_output_row` calls with `Some(&mut scratch)` and `None`.
    let interior_bounds = (-75.0, -67.0, -3.0, 5.0);
    let glob_4x4 = regular_global(field.view(), (4, 4), interior_bounds).unwrap();
    let glob_4x4_f = regular_global(field_f.view(), (4, 4), interior_bounds).unwrap();
    assert_eq!(glob_4x4[[2, 1]].to_bits(), expected.to_bits());
    assert_eq!(glob_4x4_f[[2, 1]].to_bits(), expected.to_bits());
    assert_eq!(glob_4x4.mapv(f32::to_bits), glob_4x4_f.mapv(f32::to_bits));
    assert_forced_scratch_rows(&field, interior_bounds, &glob_4x4_f);

    // 4. Boundary-extrapolated 3x4 cancellation grid (`top = 1`, `top + 2 == rows == 3`)
    // where vertical-first cancels `3*(-0.0625) + 1*0.5625 + (-1)*0.5625 + (-3)*(-0.0625) == 0.0`.
    let edge = array![
        [0.0_f32, 0.0, 3.0, 3.0],
        [0.0, 0.0, 1.0, 1.0],
        [0.0, 0.0, -1.0, -1.0],
    ];
    let mut edge_f = Array2::<f32>::zeros((3, 4).f());
    edge_f.assign(&edge);
    let mut edge_cubic_ref = 0.0_f64;
    for (uy, &wy_val) in wy.iter().enumerate() {
        let oy = uy as isize - 1;
        for (ux, &wx_val) in wx.iter().enumerate() {
            let val = extrap_axis(1 + oy, 3, |ry| f64::from(edge[[ry, ux]]));
            edge_cubic_ref += val * wx_val * wy_val;
        }
    }
    let expected_edge = finish_bicubic_scalar(
        [edge[[1, 1]], edge[[1, 2]], edge[[2, 1]], edge[[2, 2]]],
        tx,
        ty,
        edge_cubic_ref,
    );
    assert_ne!(expected_edge, 0.0_f32);
    let edge_bounds = (-75.0, -67.0, -48.0, -40.0);
    let edge_reg = regional(edge.view(), x.view(), y.view(), (1, 1)).unwrap();
    let edge_reg_f = regional(edge_f.view(), x.view(), y.view(), (1, 1)).unwrap();
    let edge_glob_1x1 = regular_global(edge.view(), (1, 1), (-73.0, -71.0, -46.0, -44.0)).unwrap();
    let edge_glob_4x4 = regular_global(edge.view(), (4, 4), edge_bounds).unwrap();
    let edge_glob_4x4_f = regular_global(edge_f.view(), (4, 4), edge_bounds).unwrap();
    assert_eq!(edge_reg[[0, 0]].to_bits(), expected_edge.to_bits());
    assert_eq!(edge_reg_f[[0, 0]].to_bits(), expected_edge.to_bits());
    assert_eq!(edge_glob_1x1[[0, 0]].to_bits(), expected_edge.to_bits());
    assert_eq!(edge_glob_4x4[[2, 1]].to_bits(), expected_edge.to_bits());
    assert_eq!(edge_glob_4x4_f[[2, 1]].to_bits(), expected_edge.to_bits());
    assert_eq!(
        edge_glob_4x4.mapv(f32::to_bits),
        edge_glob_4x4_f.mapv(f32::to_bits)
    );
    assert_forced_scratch_rows(&edge, edge_bounds, &edge_glob_4x4_f);

    // 5. `f32` rounding-midpoint tie away from zero (`tx = ty = 0.5` at pixel `[2, 1]`):
    // direct row-outer binary64 sum rounds to `0x3f80_0000` (`1.0_f32`) while an unguarded
    // collapsed separable sum lands just above `1.0 + 2^-24` and would round to `0x3f80_0001`.
    let midpoint = array![
        [(1.0 + 2.0_f64.powi(-16)) as f32, 2.0, 1.0, 1.0],
        [1.0, 2.0, 0.0, (-2.0_f64.powi(-48)) as f32],
        [1.0, 1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
    ];
    let mut midpoint_f = Array2::<f32>::zeros((4, 4).f());
    midpoint_f.assign(&midpoint);

    let w_half = catmull_rom_weights(0.5);
    let unguarded_sep = {
        let cy: [f64; 4] = std::array::from_fn(|ux| {
            f64::from(midpoint[[0, ux]]) * w_half[0]
                + f64::from(midpoint[[1, ux]]) * w_half[1]
                + f64::from(midpoint[[2, ux]]) * w_half[2]
                + f64::from(midpoint[[3, ux]]) * w_half[3]
        });
        cy[0] * w_half[0] + cy[1] * w_half[1] + cy[2] * w_half[2] + cy[3] * w_half[3]
    };
    assert_eq!((unguarded_sep as f32).to_bits(), 0x3f80_0001);

    let midpoint_bounds = (-48.0, -40.0, -3.0, 5.0);
    let mid_x = array![1.5];
    let mid_y = array![1.5];
    let mid_reg = regional(midpoint.view(), mid_x.view(), mid_y.view(), (1, 1)).unwrap();
    let mid_reg_f = regional(midpoint_f.view(), mid_x.view(), mid_y.view(), (1, 1)).unwrap();
    let mid_glob_1x1 = regular_global(midpoint.view(), (1, 1), (-46.0, -44.0, -1.0, 1.0)).unwrap();
    let mid_glob_1x1_f =
        regular_global(midpoint_f.view(), (1, 1), (-46.0, -44.0, -1.0, 1.0)).unwrap();
    let mid_glob_4x4 = regular_global(midpoint.view(), (4, 4), midpoint_bounds).unwrap();
    let mid_glob_4x4_f = regular_global(midpoint_f.view(), (4, 4), midpoint_bounds).unwrap();
    assert_eq!(mid_reg[[0, 0]].to_bits(), 0x3f80_0000);
    assert_eq!(mid_reg_f[[0, 0]].to_bits(), 0x3f80_0000);
    assert_eq!(mid_glob_1x1[[0, 0]].to_bits(), 0x3f80_0000);
    assert_eq!(mid_glob_1x1_f[[0, 0]].to_bits(), 0x3f80_0000);
    assert_eq!(mid_glob_4x4[[2, 1]].to_bits(), 0x3f80_0000);
    assert_eq!(mid_glob_4x4_f[[2, 1]].to_bits(), 0x3f80_0000);
    assert_eq!(
        mid_glob_4x4.mapv(f32::to_bits),
        mid_glob_4x4_f.mapv(f32::to_bits)
    );
    assert_forced_scratch_rows(&midpoint, midpoint_bounds, &mid_glob_4x4_f);

    // 6. All-`-0.0_f32` stencil (`row_max_abs == 0.0`, `bound == 0.0`) at `tx = ty = 0.0`
    // (pixel `[1, 1]` on `(-93, -85, 25, 33)`): unguarded separable collapse evaluates to
    // `-0.0_f32` (`0x8000_0000`), verifying the zero-bound guard still triggers row-outer
    // recomputation to `+0.0_f32` (`0x0000_0000`).
    let neg_zeros = Array2::from_elem((4, 4), -0.0_f32);
    let mut neg_zeros_f = Array2::<f32>::zeros((4, 4).f());
    neg_zeros_f.assign(&neg_zeros);
    let w_zero = catmull_rom_weights(0.0);
    let unguarded_nz_sep = {
        let cy: [f64; 4] = std::array::from_fn(|ux| {
            f64::from(neg_zeros[[0, ux]]) * w_zero[0]
                + f64::from(neg_zeros[[1, ux]]) * w_zero[1]
                + f64::from(neg_zeros[[2, ux]]) * w_zero[2]
                + f64::from(neg_zeros[[3, ux]]) * w_zero[3]
        });
        cy[0] * w_zero[0] + cy[1] * w_zero[1] + cy[2] * w_zero[2] + cy[3] * w_zero[3]
    };
    assert_eq!((unguarded_nz_sep as f32).to_bits(), 0x8000_0000);

    let nz_bounds = (-93.0, -85.0, 25.0, 33.0);
    assert_eq!(
        global_column(1, 4, nz_bounds.0, nz_bounds.1 - nz_bounds.0, 4).tx,
        0.0
    );
    assert_eq!(global_row(1, 4, nz_bounds.2, nz_bounds.3, 4), (1, 0.0));
    let nz_glob = regular_global(neg_zeros.view(), (4, 4), nz_bounds).unwrap();
    let nz_glob_f = regular_global(neg_zeros_f.view(), (4, 4), nz_bounds).unwrap();
    assert_eq!(nz_glob[[1, 1]].to_bits(), 0x0000_0000);
    assert_eq!(nz_glob_f[[1, 1]].to_bits(), 0x0000_0000);
    assert_eq!(nz_glob.mapv(f32::to_bits), nz_glob_f.mapv(f32::to_bits));
    assert_forced_scratch_rows(&neg_zeros, nz_bounds, &nz_glob_f);
}

#[test]
fn optional_memory_budget_exhaustion_falls_back_cleanly_with_identical_outputs() {
    // Verify the process-wide static budget enforces `MAX_GLOBAL_OPTIONAL_BYTES` and releases on drop.
    let global_budget = OptionalMemoryBudget::global();
    assert!(global_budget
        .try_acquire(MAX_GLOBAL_OPTIONAL_BYTES + 1)
        .is_none());
    {
        let small_permit = global_budget.try_acquire(1024).unwrap();
        assert!(GLOBAL_OPTIONAL_BYTES_IN_USE.load(Ordering::Acquire) >= 1024);
        drop(small_permit);
    }

    let field = Array2::from_shape_fn((10, 24), |(r, c)| {
        if r == 3 && c == 6 {
            f32::NAN
        } else {
            275.0 + (r as f32 * 0.29).sin() * 12.0 + (c as f32 * 0.19).cos() * 7.0
        }
    });
    let mut field_f = Array2::<f32>::zeros((10, 24).f());
    field_f.assign(&field);

    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let ptype = Array2::from_shape_fn((10, 24), |(r, c)| match (r % 5, c % 6) {
        (0, 0..=1) => f32::NAN,
        (2..=3, 2..=3) => 11.25,
        _ => ((r + c) % 4) as f32 * 10.0 + ((r * 2 + c) % 8) as f32 * 0.2,
    });
    let mut ptype_f = Array2::<f32>::zeros((10, 24).f());
    ptype_f.assign(&ptype);

    let size = (48usize, 16usize);
    let bounds = (120.0, 240.0, -90.0, 90.0);
    let baseline_scalar = regular_global(field.view(), size, bounds).unwrap();
    let baseline_ptype = regular_global_ptype(ptype.view(), size, bounds, scale).unwrap();

    // Exhaust an isolated `OptionalMemoryBudget` via an RAII `OptionalMemoryPermit` so
    // concurrent unit tests sharing `GLOBAL_OPTIONAL_BYTES_IN_USE` never race.
    let counter = AtomicUsize::new(0);
    let budget = OptionalMemoryBudget {
        in_use: &counter,
        limit: MAX_GLOBAL_OPTIONAL_BYTES,
    };
    let held_full_permit = budget.try_acquire(MAX_GLOBAL_OPTIONAL_BYTES).unwrap();
    assert_eq!(counter.load(Ordering::Acquire), MAX_GLOBAL_OPTIONAL_BYTES);
    assert!(budget.try_acquire(1).is_none());
    assert!(GlobalColumns::new(size.0, size.1, 120.0, 120.0, 24, budget)
        .cached()
        .is_none());

    let exhausted_scalar = regular_global_with_budget(field.view(), size, bounds, budget).unwrap();
    let exhausted_scalar_f =
        regular_global_with_budget(field_f.view(), size, bounds, budget).unwrap();
    let exhausted_ptype =
        regular_global_ptype_with_budget(ptype.view(), size, bounds, scale, budget).unwrap();
    let exhausted_ptype_f =
        regular_global_ptype_with_budget(ptype_f.view(), size, bounds, scale, budget).unwrap();
    assert_eq!(counter.load(Ordering::Acquire), MAX_GLOBAL_OPTIONAL_BYTES);
    assert_eq!(
        baseline_scalar.mapv(f32::to_bits),
        exhausted_scalar.mapv(f32::to_bits)
    );
    assert_eq!(
        baseline_scalar.mapv(f32::to_bits),
        exhausted_scalar_f.mapv(f32::to_bits)
    );
    assert_eq!(
        baseline_ptype.mapv(f32::to_bits),
        exhausted_ptype.mapv(f32::to_bits)
    );
    assert_eq!(
        baseline_ptype.mapv(f32::to_bits),
        exhausted_ptype_f.mapv(f32::to_bits)
    );

    drop(held_full_permit);
    assert_eq!(counter.load(Ordering::Acquire), 0);

    // Partial budget: enough room for `GlobalColumns::Cached` and `try_separable_runs`,
    // but too small for any per-worker `col_y` scratch (`24 * 8 = 192` B > `24` B freed from `used`),
    // exercising the Rayon `for_each_init` -> `None` fallback end-to-end.
    let col_bytes = size.0 * size_of::<GlobalColumn>();
    let used_and_runs_bytes = 24 * size_of::<bool>() + 2 * size_of::<(usize, usize)>();
    let partial_budget = OptionalMemoryBudget {
        in_use: &counter,
        limit: col_bytes + used_and_runs_bytes,
    };
    {
        let probe_cols = GlobalColumns::new(size.0, size.1, 120.0, 120.0, 24, partial_budget);
        assert!(probe_cols.cached().is_some());
        assert!(
            try_separable_runs(&probe_cols, size.0, size.0 * size.1, 24, partial_budget).is_some()
        );
    }
    assert_eq!(counter.load(Ordering::Acquire), 0);
    let partial_scalar =
        regular_global_with_budget(field.view(), size, bounds, partial_budget).unwrap();
    assert_eq!(counter.load(Ordering::Acquire), 0);
    assert_eq!(
        baseline_scalar.mapv(f32::to_bits),
        partial_scalar.mapv(f32::to_bits)
    );
}

#[cfg(target_pointer_width = "64")]
#[test]
fn fallible_output_allocation_returns_oom_without_aborting() {
    let field = array![[1.0_f32, 2.0], [3.0, 4.0]];
    let scale = PtypeScale {
        stride: 10.0,
        floor: 0.01,
        clamp: 9.9,
    };
    let huge_size = (64usize, 1usize << 52);
    assert!(frame_cells(huge_size.0, huge_size.1).is_ok());
    assert_eq!(
        allocate_output_frame(huge_size.0 * huge_size.1),
        Err(ReprojectError::OutOfMemory)
    );

    let counter = AtomicUsize::new(0);
    let budget = OptionalMemoryBudget {
        in_use: &counter,
        limit: MAX_GLOBAL_OPTIONAL_BYTES,
    };
    assert_eq!(
        regular_global_with_budget(
            field.view(),
            huge_size,
            (-180.0, 180.0, -90.0, 90.0),
            budget
        ),
        Err(ReprojectError::OutOfMemory)
    );
    assert_eq!(
        regular_global_ptype_with_budget(
            field.view(),
            huge_size,
            (-180.0, 180.0, -90.0, 90.0),
            scale,
            budget
        ),
        Err(ReprojectError::OutOfMemory)
    );
    assert_eq!(counter.load(Ordering::Acquire), 0);
}
