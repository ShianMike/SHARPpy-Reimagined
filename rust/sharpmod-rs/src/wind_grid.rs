//! Sample native winds, rotate grid-relative directions, and pack display cells.

use rayon::prelude::*;

pub struct LambertGrid {
    pub width: usize,
    pub x0: f64,
    pub y0: f64,
    pub spacing: f64,
    pub rho0: f64,
}

pub fn pack(
    u: &[f32],
    v: &[f32],
    indices: &[usize],
    inside: &[bool],
    grid: Option<LambertGrid>,
) -> Result<Vec<u16>, String> {
    if u.len() != v.len()
        || u.len() != indices.len()
        || indices.len() != inside.len()
        || grid.as_ref().is_some_and(|grid| grid.width == 0)
    {
        return Err("wind components or mapping do not match the model grid".into());
    }
    let mut cells = vec![u16::MAX; indices.len()];
    const CHUNK: usize = 4096;
    cells.par_chunks_mut(CHUNK).enumerate().try_for_each(
        |(part, chunk)| -> Result<(), String> {
            for (offset, cell) in chunk.iter_mut().enumerate() {
                let sample = part * CHUNK + offset;
                let (u, v) = (u[sample], v[sample]);
                if !inside[sample] || !u.is_finite() || !v.is_finite() {
                    continue;
                }
                let steps = (u.hypot(v) * 1.943_844_4_f32 / 5.0 + 0.5).floor();
                if !steps.is_finite() || steps > 127.0 {
                    return Err("wind exceeds the display encoding range".into());
                }
                // Keep the existing float32 rounding at the radians and degrees stages.
                let angle =
                    (f64::from(v).atan2(f64::from(u)) as f32) * (180.0_f32 / std::f32::consts::PI);
                let wind_from = 270.0_f32 - angle;
                let degrees = if let Some(grid) = &grid {
                    let index = indices[sample];
                    let x = grid.x0 + (index % grid.width) as f64 * grid.spacing;
                    let y = grid.y0 + (index / grid.width) as f64 * grid.spacing;
                    let convergence = x.atan2(grid.rho0 - y).to_degrees();
                    f64::from(wind_from) + convergence
                } else {
                    f64::from(wind_from)
                };
                // Wind-from lies in [90, 450] and convergence adds at most
                // 180 degrees either way, so at most one wrap is needed.
                let wrapped = if degrees >= 360.0 {
                    degrees - 360.0
                } else if degrees < 0.0 {
                    degrees + 360.0
                } else {
                    degrees
                };
                let rounded = wrapped.round_ties_even() as u16;
                let direction = if rounded == 360 { 0 } else { rounded };
                *cell = ((steps as u16) << 9) | direction;
            }
            Ok(())
        },
    )?;
    Ok(cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_cardinal_calm_missing_and_masked_winds() {
        let u = [10., 0., -10., 0., 0., f32::NAN, 10.];
        let v = [0., 10., 0., -10., 0., 0., 0.];
        let cells = pack(
            &u,
            &v,
            &[0, 1, 2, 3, 4, 5, 6],
            &[true, true, true, true, true, true, false],
            None,
        )
        .unwrap();
        assert_eq!(
            cells
                .iter()
                .map(|cell| cell & 511)
                .take(5)
                .collect::<Vec<_>>(),
            [270, 180, 90, 0, 270]
        );
        assert_eq!(
            cells
                .iter()
                .map(|cell| cell >> 9)
                .take(5)
                .collect::<Vec<_>>(),
            [4, 4, 4, 4, 0]
        );
        assert_eq!(&cells[5..], &[u16::MAX, u16::MAX]);
    }

    #[test]
    fn rotates_each_sample_using_its_native_grid_position() {
        let grid = LambertGrid {
            width: 3,
            x0: -1000.,
            y0: 0.,
            spacing: 1000.,
            rho0: 1000.,
        };
        let cells = pack(&[10.; 3], &[0.; 3], &[0, 1, 2], &[true; 3], Some(grid)).unwrap();
        assert_eq!(
            cells.iter().map(|cell| cell & 511).collect::<Vec<_>>(),
            [225, 270, 315]
        );
    }

    #[test]
    fn wraps_both_ends_of_the_compass_across_output_chunks() {
        let n = 8193;
        let mut u = vec![0.; n];
        let mut v = vec![-1.; n];
        let mut inside = vec![true; n];
        u[4095] = -1.;
        v[4095] = 0.;
        inside[4097] = false;
        let ids = vec![0; n];
        let flat = pack(&u, &v, &ids, &inside, None).unwrap();
        assert_eq!(&flat[4095..4098], &[90, 0, u16::MAX]);
        for x0 in [-1.0, 1.0] {
            let grid = LambertGrid {
                width: 1,
                x0,
                y0: 1.,
                spacing: 1.,
                rho0: 0.,
            };
            let cells = pack(&u, &v, &ids, &inside, Some(grid)).unwrap();
            assert_eq!(cells[4095], if x0 < 0.0 { 315 } else { 225 });
            assert_eq!(cells[4096], if x0 < 0.0 { 225 } else { 135 });
            assert_eq!(cells[4097], u16::MAX);
            assert_eq!(cells[n - 1], cells[4096]);
        }
        u[n - 1] = 330.;
        assert!(pack(&u, &v, &ids, &inside, None).is_err());
    }

    #[test]
    fn preserves_direction_at_a_half_degree_quantization_boundary() {
        let grid = LambertGrid {
            width: 1,
            x0: 5.980_907_159_767_19_f64.to_radians().tan(),
            y0: 0.,
            spacing: 1.,
            rho0: 1.,
        };
        let cells = pack(&[-4.833_859_4], &[-32.270_584], &[0], &[true], Some(grid)).unwrap();
        assert_eq!(cells, [6670]);
    }

    #[test]
    fn rejects_bad_shapes_and_out_of_range_speeds() {
        assert!(pack(&[1.], &[], &[0], &[true], None).is_err());
        assert!(pack(&[1.], &[1.], &[], &[true], None).is_err());
        assert!(pack(&[330.], &[0.], &[0], &[true], None)
            .unwrap_err()
            .contains("encoding range"));
        assert_eq!(
            pack(&[f32::INFINITY], &[0.], &[0], &[true], None).unwrap(),
            [u16::MAX]
        );
    }

    #[test]
    fn packs_selected_samples_without_resampling_and_preserves_global_rounding() {
        let cells = pack(
            &[-1.856_247, 10.],
            &[-1.476_526_5, 0.],
            &[600_000, 1],
            &[true, true],
            None,
        )
        .unwrap();
        assert_eq!(cells, [563, 2318]);
    }
}
