//! Sample native cells at the centres of the bridge's geographic map pixels.
use super::Bounds;
use crate::{grib::ensemble_grid::Grid, map_raster::reproject::bilinear_scalar_fallback};
use numpy::ndarray::Array2;
use rayon::prelude::*;
use sharpmod_weather::model_http::Error;

pub(super) fn rotated(lat: f64, lon: f64) -> (f64, f64) {
    let (sa, ca) = (90.0_f64 - 25.64728).to_radians().sin_cos();
    let (slat, clat) = lat.to_radians().sin_cos();
    let (slon, clon) = (lon - 269.555534).to_radians().sin_cos();
    let x = (clat * slon)
        .atan2(ca * clat * clon + sa * slat)
        .to_degrees();
    let y = (ca * slat - sa * clat * clon)
        .clamp(-1., 1.)
        .asin()
        .to_degrees();
    ((x + 47.710522) / 0.09, (y + 50.760002) / 0.09)
}

// EPSG method 9820, using the ellipsoid in the UK NetCDF grid mapping.
pub(super) fn uk(lat: f64, lon: f64) -> (f64, f64) {
    let a = 6378137.0_f64;
    let e = (1. - (6356752.314140356 / a).powi(2)).sqrt();
    let q = |s: f64| (1. - e * e) * (s / (1. - e * e * s * s) + (e * s).atanh() / e);
    let qp = q(1.);
    let rq = a * (qp / 2.).sqrt();
    let phi0 = 54.9_f64.to_radians();
    let sb0 = q(phi0.sin()) / qp;
    let cb0 = (1. - sb0 * sb0).sqrt();
    let d = a * phi0.cos() / (1. - (e * phi0.sin()).powi(2)).sqrt() / (rq * cb0);
    let sb = q(lat.to_radians().sin()) / qp;
    let cb = (1. - sb * sb).sqrt();
    let (s, c) = (lon + 2.5).to_radians().sin_cos();
    let b = rq * (2. / (1. + sb0 * sb + cb0 * cb * c)).sqrt();
    let x = b * d * cb * s;
    let y = b / d * (cb0 * sb - sb0 * cb * c);
    ((x + 1158000.) / 2000., (y + 1036000.) / 2000.)
}

fn interpolate(
    v: &[f32],
    width: usize,
    height: usize,
    x: f64,
    y: f64,
    period: Option<usize>,
) -> f32 {
    if !(0.0..=height as f64 - 1.).contains(&y)
        || (period.is_none() && !(0.0..=width as f64 - 1.).contains(&x))
    {
        return f32::NAN;
    }
    let (i, j) = if let Some(p) = period {
        (x as usize % p, (x as usize + 1) % p)
    } else {
        (x as usize, (x as usize + 1).min(width - 1))
    };
    let a = y as usize * width;
    let b = (y as usize + 1).min(height - 1) * width;
    bilinear_scalar_fallback(
        [v[a + i], v[a + j], v[b + i], v[b + j]],
        x.fract(),
        y.fract(),
    )
}

pub(super) enum Sampling<'a> {
    Linear,
    Nearest,
    Mesh(&'a [u32]),
}

pub(super) fn reproject(
    grid: Grid,
    values: &[f32],
    sampling: Sampling<'_>,
    (width, height): (usize, usize),
    (west, east, south, north): Bounds,
) -> Result<Array2<f32>, Error> {
    let mut output = vec![f32::NAN; width * height];
    if let Sampling::Mesh(indices) = sampling {
        if grid != Grid::Mesh || indices.len() != output.len() {
            return Err(Error::Invalid("Invalid ICON mesh lookup".into()));
        }
        output.par_iter_mut().zip(indices).for_each(|(v, &idx)| {
            if let Some(&x) = values.get(idx as usize) {
                *v = x;
            }
        });
    } else {
        let (nx, ny) = match grid {
            Grid::Global { width, height, .. } => (width, height),
            Grid::Rotated => (908, 960),
            Grid::Uk => (1042, 970),
            Grid::Mesh => return Err(Error::Invalid("Missing ICON mesh lookup".into())),
        };
        if nx * ny != values.len() {
            return Err(Error::Invalid("Incorrect ensemble grid shape".into()));
        }
        let lons: Vec<_> = (0..width)
            .map(|i| west + (i as f64 + 0.5) * (east - west) / width as f64)
            .collect();
        output
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(j, row)| {
                let lat = north - (j as f64 + 0.5) * (north - south) / height as f64;
                for (v, &lon) in row.iter_mut().zip(&lons) {
                    let (x, y, period) = match grid {
                        Grid::Global {
                            lon: x0,
                            lat: y0,
                            dx,
                            dy,
                            ..
                        } => (
                            (lon - x0).rem_euclid(360.) / dx,
                            (lat - y0) / dy,
                            Some((360. / dx).round() as usize),
                        ),
                        Grid::Rotated => {
                            let (x, y) = rotated(lat, lon);
                            (x, y, None)
                        }
                        Grid::Uk => {
                            let (x, y) = uk(lat, lon);
                            (x, y, None)
                        }
                        Grid::Mesh => unreachable!(),
                    };
                    *v = if matches!(sampling, Sampling::Nearest) {
                        let i = period.map_or(x.round(), |n| x.round().rem_euclid(n as f64));
                        let j = y.round();
                        if (0.0..nx as f64).contains(&i) && (0.0..ny as f64).contains(&j) {
                            values[j as usize * nx + i as usize]
                        } else {
                            f32::NAN
                        }
                    } else {
                        interpolate(values, nx, ny, x, y, period)
                    };
                }
            });
    }
    if !output.iter().any(|v| v.is_finite()) {
        return Err(Error::Invalid("No ensemble cells in map domain".into()));
    }
    Array2::from_shape_vec((height, width), output).map_err(|e| Error::Invalid(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_origins_and_coverage() {
        let (x, y) = uk(54.9, -2.5);
        assert!((x - 579.).abs() < 1e-6 && (y - 518.).abs() < 1e-6);
        let (x, y) = rotated(64.35272, -90.444466);
        assert!((x - 47.710522 / 0.09).abs() < 1e-6 && (y - 50.760002 / 0.09).abs() < 1e-6);
        assert!(interpolate(&[1., 2., 3., 4.], 2, 2, -0.1, 0., None).is_nan());
    }
    #[test]
    fn global_wrap_handles_both_latitude_orders_and_half_cell_offsets() {
        let grid = Grid::Global {
            width: 4,
            height: 2,
            lon: 0.,
            lat: 45.,
            dx: 90.,
            dy: -90.,
        };
        let data = [1., 2., 3., 4., 5., 6., 7., 8.];
        let nearest = reproject(
            grid,
            &data,
            Sampling::Nearest,
            (4, 2),
            (-180., 180., -90., 90.),
        )
        .unwrap();
        assert_eq!(
            nearest.as_slice().unwrap(),
            [4., 1., 2., 3., 8., 5., 6., 7.]
        );
        let image = reproject(
            grid,
            &data,
            Sampling::Linear,
            (4, 2),
            (-180., 180., -90., 90.),
        )
        .unwrap();
        assert_eq!(
            image.as_slice().unwrap(),
            [3.5, 2.5, 1.5, 2.5, 7.5, 6.5, 5.5, 6.5]
        );
        let grid = Grid::Global {
            width: 4,
            height: 2,
            lon: -135.,
            lat: -45.,
            dx: 90.,
            dy: 90.,
        };
        let image = reproject(
            grid,
            &data,
            Sampling::Linear,
            (4, 2),
            (-180., 180., -90., 90.),
        )
        .unwrap();
        assert_eq!(image.as_slice().unwrap(), [5., 6., 7., 8., 1., 2., 3., 4.]);
    }
}
