//! Address native cells directly. Map rasters are interpolated, clipped and
//! colorised, so they cannot serve as sounding inputs.
use super::*;
use crate::grib::ensemble_grid::Grid;

#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub grid: Grid,
    pub index: usize,
    pub latitude: f64,
    pub longitude: f64,
}

fn outside() -> Error {
    Error::Invalid("This point is outside the native ensemble grid".into())
}

impl Cell {
    pub(super) fn regular(grid: Grid, lat: f64, lon: f64) -> Self {
        let Grid::Global {
            width,
            height,
            dx,
            dy,
            lat: y0,
            lon: x0,
        } = grid
        else {
            unreachable!()
        };
        let x =
            (((lon - x0).rem_euclid(360.) / dx).round() as usize) % ((360. / dx).round() as usize);
        let y = ((lat - y0) / dy).round().clamp(0., (height - 1) as f64) as usize;
        Self {
            grid,
            index: y * width + x,
            latitude: y0 + y as f64 * dy,
            longitude: (x0 + x as f64 * dx + 180.).rem_euclid(360.) - 180.,
        }
    }

    pub(super) fn regional(grid: Grid, lat: f64, lon: f64) -> Result<Self, Error> {
        type Projection = fn(f64, f64) -> (f64, f64);
        let (width, height, project): (usize, usize, Projection) = match grid {
            Grid::Uk => (1042, 970, projection::uk),
            Grid::Rotated => (908, 960, projection::rotated),
            _ => unreachable!(),
        };
        let (x, y) = project(lat, lon);
        let (x, y) = (x.round(), y.round());
        if !(0.0..width as f64).contains(&x) || !(0.0..height as f64).contains(&y) {
            return Err(outside());
        }
        // The native centre is at most half a cell from the request. Invert
        // the existing projection locally to report the actual sampled position.
        let (mut a, mut b) = (lat, lon);
        const STEP: f64 = 1e-5;
        for _ in 0..4 {
            let (u, v) = project(a, b);
            let (ax, ay) = project(a + STEP, b);
            let (bx, by) = project(a, b + STEP);
            let (ax, ay, bx, by) = (ax - u, ay - v, bx - u, by - v);
            let det = ax * by - ay * bx;
            a += STEP * ((x - u) * by - (y - v) * bx) / det;
            b += STEP * ((y - v) * ax - (x - u) * ay) / det;
        }
        let (u, v) = project(a, b);
        if !u.is_finite() || !v.is_finite() || (u - x).abs() > 1e-5 || (v - y).abs() > 1e-5 {
            return Err(outside());
        }
        Ok(Self {
            grid,
            index: y as usize * width + x as usize,
            latitude: a,
            longitude: b,
        })
    }
}

impl Model {
    pub(in crate::model_map_fields::ensembles) fn mesh_radius_km(self) -> f64 {
        match self {
            Icon => 28.,
            IconEu => 14.,
            IconD2 => 3.,
            _ => unreachable!(),
        }
    }
}

impl Download<'_> {
    pub(super) async fn mesh_cell(&self, lat: f64, lon: f64) -> Result<Cell, Error> {
        let [latitude, longitude] = self.axes().await?;
        Cell::nearest(
            &latitude,
            &longitude,
            lat,
            lon,
            self.selection.model.mesh_radius_km(),
        )
    }
}

impl Cell {
    pub(super) fn nearest(
        latitude: &[f32],
        longitude: &[f32],
        lat: f64,
        lon: f64,
        mut distance: f64,
    ) -> Result<Self, Error> {
        let mut best = None;
        let cos = lat.to_radians().cos();
        for (i, (&a, &b)) in latitude.iter().zip(longitude).enumerate() {
            if (f64::from(a) - lat).abs() > distance / 110. {
                continue;
            }
            let km = crate::era5_math::haversine_distance_km(lat, lon, cos, a.into(), b.into());
            if km < distance {
                best = Some(Cell {
                    grid: Grid::Mesh,
                    index: i,
                    latitude: a.into(),
                    longitude: b.into(),
                });
                distance = km;
            }
        }
        best.ok_or_else(outside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_regional_selection_and_domain_edges() {
        for (grid, lat, lon) in [(Grid::Uk, 51.51, -0.13), (Grid::Rotated, 45.42, -75.7)] {
            let cell = Cell::regional(grid, lat, lon).unwrap();
            assert!((cell.latitude - lat).abs() < 0.1 && (cell.longitude - lon).abs() < 0.1);
            assert_eq!(
                cell.index,
                Cell::regional(grid, cell.latitude, cell.longitude)
                    .unwrap()
                    .index
            );
            assert!(Cell::regional(grid, -30., 120.).is_err());
        }
    }
    #[test]
    fn global_longitudes_wrap_at_cell_boundaries() {
        let grid = met::GLOBAL;
        assert_eq!(
            Cell::regular(grid, 23., 180.).index,
            Cell::regular(grid, 23., -180.).index
        );
    }
}
