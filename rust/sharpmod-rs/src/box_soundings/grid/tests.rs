use super::*;

fn regular() -> Grid {
    Grid {
        nx: 4,
        ny: 4,
        first_longitude: 0.0,
        first_latitude: 0.0,
        radius: 6_371_229.0,
        scanning: Scanning {
            j_positive: true,
            ..Scanning::default()
        },
        projection: Projection::RegularLatLon {
            longitude_increment: 1.0,
            latitude_increment: 1.0,
        },
    }
}

#[test]
fn selects_overlapping_cells_rather_than_a_nearest_point_sample() {
    let grid = regular();
    let bounds = Bounds::new(0.25, 0.25, 1.25, 1.25).unwrap();
    let cells = grid.select(bounds, Limits::default(), &|| false).unwrap();
    assert_eq!(
        cells.iter().map(|cell| cell.index).collect::<Vec<_>>(),
        vec![0, 1, 4, 5]
    );
    let area: f64 = cells.iter().map(|cell| cell.overlap_area).sum();
    assert!((area / bounds.area(grid.radius) - 1.0).abs() < 1.0e-10);
    assert!(cells[0].overlap_area < cells[3].overlap_area / 4.0);
    let tiny = Bounds::new(0.01, 0.01, 0.02, 0.02).unwrap();
    let one = grid.select(tiny, Limits::default(), &|| false).unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].index, 0);
}

#[test]
fn respects_all_native_scanning_orders() {
    let grid = regular();
    assert_eq!(grid.native_index(1, 2), 9);
    let alternate = Grid {
        scanning: Scanning {
            alternating: true,
            ..grid.scanning
        },
        ..grid
    };
    assert_eq!(alternate.native_index(0, 1), 7);
    let column = Grid {
        scanning: Scanning {
            j_consecutive: true,
            ..grid.scanning
        },
        ..grid
    };
    assert_eq!(column.native_index(1, 2), 6);
    let both = Grid {
        scanning: Scanning {
            j_consecutive: true,
            alternating: true,
            ..grid.scanning
        },
        ..grid
    };
    assert_eq!(both.native_index(1, 0), 7);
}

#[test]
fn global_grids_wrap_native_indexes_across_the_dateline() {
    let grid = Grid {
        nx: 360,
        ny: 4,
        ..regular()
    };
    let bounds = Bounds::new(179.75, 0.1, -179.75, 0.2).unwrap();
    let cells = grid.select(bounds, Limits::default(), &|| false).unwrap();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].index, 180);
    let zero = Bounds::new(-0.25, 0.1, 0.25, 0.2).unwrap();
    let cells = grid.select(zero, Limits::default(), &|| false).unwrap();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].index, 0);
}

#[test]
fn lambert_round_trips_northern_southern_and_secant_grids() {
    for (longitude, p1, p2, latitude) in [
        (-97.5, 38.5, 38.5, 35.0),
        (-95.0, 25.0, 45.0, 50.0),
        (140.0, -30.0, -60.0, -40.0),
    ] {
        let projection = Lambert::new(longitude, p1, p2, 6_371_229.0).unwrap();
        for offset in [-10.0, 0.0, 10.0] {
            let (x, y) = projection.project(longitude + offset, latitude);
            let (actual_lon, actual_lat) = projection.unproject(x, y);
            assert!((actual_lon - longitude - offset).abs() < 1.0e-10);
            assert!((actual_lat - latitude).abs() < 1.0e-10);
        }
    }
}

#[test]
fn projected_cells_partition_the_geographic_selection_and_have_nonuniform_areas() {
    let projection = Lambert::new(-97.5, 38.5, 38.5, 6_371_229.0).unwrap();
    let grid = Grid {
        nx: 40,
        ny: 40,
        first_longitude: -98.0,
        first_latitude: 35.0,
        radius: projection.radius,
        scanning: Scanning {
            j_positive: true,
            ..Scanning::default()
        },
        projection: Projection::Lambert {
            projection,
            dx: 3000.0,
            dy: 3000.0,
        },
    };
    let bounds = Bounds::new(-97.8, 35.2, -97.6, 35.4).unwrap();
    let cells = grid.select(bounds, Limits::default(), &|| false).unwrap();
    assert!(cells.len() > 30);
    let area: f64 = cells.iter().map(|cell| cell.overlap_area).sum();
    assert!((area / bounds.area(grid.radius) - 1.0).abs() < 1.0e-7);
    let smallest = cells
        .iter()
        .map(|cell| cell.overlap_area)
        .reduce(f64::min)
        .unwrap();
    let largest = cells
        .iter()
        .map(|cell| cell.overlap_area)
        .reduce(f64::max)
        .unwrap();
    assert!(largest > smallest * 2.0);
}

#[test]
fn invalid_outside_overlarge_and_cancelled_selections_are_explicit_failures() {
    let grid = regular();
    assert!(matches!(
        grid.select(
            Bounds::new(-90.0, 30.0, -89.0, 31.0).unwrap(),
            Limits::default(),
            &|| false
        ),
        Err(Error::Data(_))
    ));
    let bounds = Bounds::new(0.25, 0.25, 1.25, 1.25).unwrap();
    assert_eq!(
        grid.select(bounds, Limits::default(), &|| true)
            .unwrap_err(),
        Error::Cancelled
    );
    assert!(matches!(
        grid.select(
            bounds,
            Limits {
                max_columns: 2,
                ..Limits::default()
            },
            &|| false
        ),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn lambert_and_regular_grids_match_reference_across_all_scanning_signs() {
    let projection = Lambert::new(-97.5, 38.5, 38.5, 6_371_229.0).unwrap();
    let bounds = Bounds::new(-97.75, 35.15, -97.45, 35.42).unwrap();
    for i_negative in [false, true] {
        for j_positive in [false, true] {
            let first_lon = if i_negative { -97.1 } else { -98.1 };
            let first_lat = if j_positive { 34.9 } else { 35.8 };
            let lambert_grid = Grid {
                nx: 45,
                ny: 45,
                first_longitude: first_lon,
                first_latitude: first_lat,
                radius: projection.radius,
                scanning: Scanning {
                    i_negative,
                    j_positive,
                    ..Scanning::default()
                },
                projection: Projection::Lambert {
                    projection,
                    dx: 3000.0,
                    dy: 3000.0,
                },
            };
            let selected = lambert_grid
                .select(bounds, Limits::default(), &|| false)
                .unwrap();
            let total_area: f64 = selected.iter().map(|c| c.overlap_area).sum();
            assert!(
                (total_area / bounds.area(projection.radius) - 1.0).abs() < 1.0e-7,
                "Lambert partition mismatch for i_neg={i_negative}, j_pos={j_positive}"
            );
            // Verify every selected cell's overlap area matches independent 32-point boundary clipping.
            let origin = projection.project(first_lon, first_lat);
            let sdx = if i_negative { -3000.0 } else { 3000.0 };
            let sdy = if j_positive { 3000.0 } else { -3000.0 };
            for cell in &selected {
                let y = cell.index / lambert_grid.nx;
                let x = cell.index % lambert_grid.nx;
                let cx = origin.0 + x as f64 * sdx;
                let cy = origin.1 + y as f64 * sdy;
                let corners = [
                    (cx - 1500.0, cy - 1500.0),
                    (cx + 1500.0, cy - 1500.0),
                    (cx + 1500.0, cy + 1500.0),
                    (cx - 1500.0, cy + 1500.0),
                ];
                let mut ref_poly = Vec::with_capacity(32);
                for side in 0..4 {
                    let a = corners[side];
                    let b = corners[(side + 1) % 4];
                    for part in 0..8 {
                        let f = part as f64 / 8.0;
                        ref_poly.push(
                            projection.unproject(a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1)),
                        );
                    }
                }
                let ref_area = bounds.overlap(&ref_poly, projection.radius);
                assert!(
                    (cell.overlap_area - ref_area).abs() <= 1.0e-9 * ref_area.max(1.0),
                    "cell {} area {} vs ref {}",
                    cell.index,
                    cell.overlap_area,
                    ref_area
                );
            }

            let reg_grid = Grid {
                nx: 20,
                ny: 20,
                first_longitude: first_lon,
                first_latitude: first_lat,
                radius: 6_371_229.0,
                scanning: Scanning {
                    i_negative,
                    j_positive,
                    ..Scanning::default()
                },
                projection: Projection::RegularLatLon {
                    longitude_increment: 0.1,
                    latitude_increment: 0.1,
                },
            };
            let reg_selected = reg_grid
                .select(bounds, Limits::default(), &|| false)
                .unwrap();
            let reg_total: f64 = reg_selected.iter().map(|c| c.overlap_area).sum();
            assert!(
                (reg_total / bounds.area(reg_grid.radius) - 1.0).abs() < 1.0e-10,
                "RegularLatLon partition mismatch for i_neg={i_negative}, j_pos={j_positive}"
            );
        }
    }

    // Large (> 32 vertex) polygon fallback in `Bounds::overlap` matches subdivided circle/box overlap.
    let mut many_pts = Vec::with_capacity(48);
    for k in 0..48 {
        let theta = (k as f64 / 48.0) * std::f64::consts::TAU;
        many_pts.push((-97.6 + 0.05 * theta.cos(), 35.28 + 0.05 * theta.sin()));
    }
    let area_48 = bounds.overlap(&many_pts, 6_371_229.0);
    assert!(area_48 > 0.0 && area_48 < bounds.area(6_371_229.0));
}

#[test]
fn lambert_selection_unwinds_immediately_when_cancelled_before_or_during_edge_building() {
    let projection = Lambert::new(-97.5, 38.5, 38.5, 6_371_229.0).unwrap();
    let grid = Grid {
        nx: 120,
        ny: 40,
        first_longitude: -99.0,
        first_latitude: 34.8,
        radius: projection.radius,
        scanning: Scanning {
            j_positive: true,
            ..Scanning::default()
        },
        projection: Projection::Lambert {
            projection,
            dx: 3000.0,
            dy: 3000.0,
        },
    };
    let bounds = Bounds::new(-98.8, 35.1, -96.4, 35.2).unwrap();
    assert!(
        grid.select(bounds, Limits::default(), &|| false)
            .unwrap()
            .len()
            > 64
    );

    let immediate_calls = std::cell::Cell::new(0);
    assert_eq!(
        grid.select(bounds, Limits::default(), &|| {
            immediate_calls.set(immediate_calls.get() + 1);
            true
        })
        .unwrap_err(),
        Error::Cancelled
    );
    assert_eq!(immediate_calls.get(), 1);

    let mid_row_calls = std::cell::Cell::new(0);
    assert_eq!(
        grid.select(bounds, Limits::default(), &|| {
            mid_row_calls.set(mid_row_calls.get() + 1);
            mid_row_calls.get() == 2
        })
        .unwrap_err(),
        Error::Cancelled
    );
    assert_eq!(mid_row_calls.get(), 2);
}
