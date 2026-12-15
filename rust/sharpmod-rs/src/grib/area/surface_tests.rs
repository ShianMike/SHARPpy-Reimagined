use super::super::*;

#[test]
fn hrrr_surface_overlap_preserves_the_ground_and_checks_the_remaining_column() {
    // HRRR 2026-12-15 12Z F012 near Homestead, FL. ecCodes exposes the
    // 1013.2 hPa message as level 1013. Temperatures and winds are synthetic.
    let ground = 4.357139587402344;
    let overlap = 3.7122955322265625;
    for (pressure, z, top, removed, valid) in [
        (1013.0, overlap, 336.47, 1, true),
        (1013.2, ground, 336.47, 1, true),
        (1013.0, ground + 0.01, 336.47, 0, true),
        (1013.0, -9999.0, 336.47, 0, true),
        (1013.0, ground - 21.0, 336.47, 0, false),
        (1010.0, overlap, 336.47, 0, false),
        (1013.0, overlap, 110.0, 1, false),
    ] {
        let mut assembler = RecordAssembler::default();
        for (i, (p, height)) in [(pressure, z), (1000.0, 114.48), (975.0, top)]
            .into_iter()
            .enumerate()
        {
            assembler.insert(p, FieldKind::GeopotentialHeight, height, i);
            assembler.insert(p, FieldKind::Temperature, 293.15, i);
            assembler.insert(p, FieldKind::RelativeHumidity, 50.0, i);
            assembler.insert(p, FieldKind::UWind, i as f64, i);
            assembler.insert(p, FieldKind::VWind, 4.0, i);
            assembler.insert(p, FieldKind::RelativeVorticity, p * 1e-7, i);
        }
        for (field, value) in [
            (SurfaceFieldKind::Pressure, 101370.0),
            (SurfaceFieldKind::Height, ground),
            (SurfaceFieldKind::Temperature, 298.15),
            (SurfaceFieldKind::Dewpoint, 290.0),
            (SurfaceFieldKind::UWind, 3.0),
            (SurfaceFieldKind::VWind, 4.0),
        ] {
            assembler.insert_surface(field, value);
        }
        let point = assembler
            .assemble(
                GridPoint {
                    index: 0,
                    latitude: 25.41,
                    longitude: -80.42,
                },
                Some(-9999.0),
            )
            .unwrap();
        assert_eq!(point.below_ground_levels_removed, removed);
        let mut samples = vec![(1025.0, 1.0), (1013.7, 2.0), (pressure, 3.0), (1000.0, 4.0)];
        super::columns::retain_profile_vorticity(&mut samples, &point);
        assert_eq!(samples.first(), Some(&(1013.7, 2.0)));
        assert_eq!(samples.last(), Some(&(1000.0, 4.0)));
        assert_eq!(samples.contains(&(pressure, 3.0)), removed == 0);
        let cols: Vec<_> = point.matrix.chunks_exact(point.level_count).collect();
        if removed == 1 {
            assert_eq!(cols[0], [1013.7, 1000.0, 975.0]);
            assert_eq!(cols[1], [ground, 114.48, top]);
            assert_eq!(cols[7], [3.0, 1.0, 2.0]);
            assert_eq!(point.surface_relative_vorticity, Some(1000.0 * 1e-7));
        }
        let qc =
            crate::quality_control::profile_qc(cols[..6].try_into().unwrap(), Some(-9999.0), true)
                .unwrap();
        assert_eq!(qc.valid, valid, "{qc:?}");
        if !valid {
            assert_eq!(qc.issues, ["height_not_strictly_increasing"]);
        }
    }
}

#[test]
fn converted_surface_values_are_not_checked_again_against_raw_sentinel() {
    for missing in [0.0, 1000.0] {
        let mut assembler = RecordAssembler::default();
        assembler.insert(900.0, FieldKind::Temperature, 280.0, 0);
        assembler.insert(900.0, FieldKind::GeopotentialHeight, 1000.0, 0);
        assembler.insert(900.0, FieldKind::RelativeHumidity, 50.0, 0);
        assembler.insert(900.0, FieldKind::UWind, 3.0, 0);
        assembler.insert(900.0, FieldKind::VWind, 4.0, 0);
        for (field, value) in [
            (SurfaceFieldKind::Pressure, 100000.0),
            (SurfaceFieldKind::Height, 10.0),
            (SurfaceFieldKind::Temperature, 273.15),
            (SurfaceFieldKind::Dewpoint, 273.15),
            (SurfaceFieldKind::UWind, 3.0),
            (SurfaceFieldKind::VWind, 4.0),
        ] {
            assembler.insert_surface(field, value);
        }
        let point = assembler
            .assemble(
                GridPoint {
                    index: 0,
                    latitude: 35.0,
                    longitude: -97.0,
                },
                Some(missing),
            )
            .unwrap();
        assert!(point.surface_merged);
        assert_eq!(point.matrix[0], 1000.0);
        assert_eq!(point.matrix[2 * point.level_count], 0.0);
        assert_eq!(point.matrix[3 * point.level_count], 0.0);
    }
}

#[test]
fn saturated_ground_uses_the_existing_surface_contract_tolerance() {
    for (excess, accepted) in [(0.0, true), (0.04, true), (0.5, true), (0.51, false)] {
        let mut assembler = RecordAssembler::default();
        for (i, p) in [900.0, 800.0].into_iter().enumerate() {
            assembler.insert(p, FieldKind::Temperature, 280.0, i);
            assembler.insert(
                p,
                FieldKind::GeopotentialHeight,
                1000.0 + i as f64 * 1000.0,
                i,
            );
            assembler.insert(p, FieldKind::RelativeHumidity, 50.0, i);
            assembler.insert(p, FieldKind::UWind, 3.0, i);
            assembler.insert(p, FieldKind::VWind, 4.0, i);
        }
        for (field, value) in [
            (SurfaceFieldKind::Pressure, 100000.0),
            (SurfaceFieldKind::Height, 10.0),
            (SurfaceFieldKind::Temperature, 290.0),
            (SurfaceFieldKind::Dewpoint, 290.0 + excess),
            (SurfaceFieldKind::UWind, 3.0),
            (SurfaceFieldKind::VWind, 4.0),
        ] {
            assembler.insert_surface(field, value);
        }
        let point = assembler
            .assemble(
                GridPoint {
                    index: 0,
                    latitude: 35.0,
                    longitude: -97.0,
                },
                Some(-9999.0),
            )
            .unwrap();
        assert_eq!(point.surface_merged, accepted, "surface excess {excess}");
        if accepted {
            assert_eq!(
                point.matrix[2 * point.level_count],
                point.matrix[3 * point.level_count]
            );
        }
    }
}
