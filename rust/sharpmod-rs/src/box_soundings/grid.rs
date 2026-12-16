//! Native regular latitude/longitude and Lambert cell geometry; no horizontal regrid.

use super::{
    geometry::{normalize_longitude, Bounds, Coordinate},
    Error, Limits,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Scanning {
    pub i_negative: bool,
    pub j_positive: bool,
    pub j_consecutive: bool,
    pub alternating: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Lambert {
    pub central_longitude: f64,
    pub radius: f64,
    n: f64,
    factor: f64,
}

impl Lambert {
    pub(crate) fn constants(self) -> (f64, f64) {
        (self.n, self.factor)
    }

    pub fn new(
        central_longitude: f64,
        first_parallel: f64,
        second_parallel: f64,
        radius: f64,
    ) -> Result<Self, Error> {
        let a = first_parallel.to_radians();
        let b = second_parallel.to_radians();
        let n = if (a - b).abs() < 1.0e-10 {
            a.sin()
        } else {
            (a.cos() / b.cos()).ln()
                / (((std::f64::consts::FRAC_PI_4 + b / 2.0).tan())
                    / (std::f64::consts::FRAC_PI_4 + a / 2.0).tan())
                .ln()
        };
        let factor = a.cos() * (std::f64::consts::FRAC_PI_4 + a / 2.0).tan().powf(n) / n;
        if ![central_longitude, radius, n, factor]
            .iter()
            .all(|value| value.is_finite())
            || n.abs() < 1.0e-8
            || radius <= 0.0
        {
            return Err(Error::Data(
                "Unsupported Lambert projection parameters".into(),
            ));
        }
        Ok(Self {
            central_longitude,
            radius,
            n,
            factor,
        })
    }

    pub(crate) fn projected_radius(self, latitude: f64) -> f64 {
        self.radius * self.factor
            / (std::f64::consts::FRAC_PI_4 + latitude.to_radians() / 2.0)
                .tan()
                .powf(self.n)
    }

    pub(crate) fn longitude_sin_cos(self, longitude: f64) -> (f64, f64) {
        let angle = self.n * normalize_longitude(longitude - self.central_longitude).to_radians();
        angle.sin_cos()
    }

    pub fn project(self, longitude: f64, latitude: f64) -> Coordinate {
        let rho = self.projected_radius(latitude);
        let (sin, cos) = self.longitude_sin_cos(longitude);
        (rho * sin, -rho * cos)
    }

    #[inline]
    pub fn unproject(self, x: f64, y: f64) -> Coordinate {
        let sign = self.n.signum();
        let rho = sign * x.hypot(y);
        let angle = (sign * x).atan2(-sign * y);
        let inv_n = 1.0 / self.n;
        let ratio = self.radius * self.factor / rho;
        let power = if ratio > 0.0 {
            (inv_n * ratio.ln()).exp()
        } else {
            ratio.powf(inv_n)
        };
        let latitude = 2.0 * power.atan() - std::f64::consts::FRAC_PI_2;
        (
            normalize_longitude(self.central_longitude + (angle * inv_n).to_degrees()),
            latitude.to_degrees(),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Projection {
    RegularLatLon {
        longitude_increment: f64,
        latitude_increment: f64,
    },
    Lambert {
        projection: Lambert,
        dx: f64,
        dy: f64,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    pub first_longitude: f64,
    pub first_latitude: f64,
    pub radius: f64,
    pub scanning: Scanning,
    pub projection: Projection,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub index: usize,
    pub longitude: f64,
    pub latitude: f64,
    pub overlap_area: f64,
}

impl Grid {
    pub fn validate(self) -> Result<Self, Error> {
        let (dx, dy) = match self.projection {
            Projection::RegularLatLon {
                longitude_increment,
                latitude_increment,
            } => (longitude_increment, latitude_increment),
            Projection::Lambert { dx, dy, .. } => (dx, dy),
        };
        if self.nx == 0
            || self.ny == 0
            || self
                .nx
                .checked_mul(self.ny)
                .is_none_or(|count| count > i32::MAX as usize)
            || ![
                self.first_longitude,
                self.first_latitude,
                self.radius,
                dx,
                dy,
            ]
            .iter()
            .all(|value| value.is_finite())
            || dx <= 0.0
            || dy <= 0.0
            || self.radius <= 0.0
            || self.first_latitude.abs() > 90.0
        {
            return Err(Error::Data(
                "The model has invalid native grid geometry".into(),
            ));
        }
        Ok(self)
    }

    #[inline]
    pub fn native_index(self, x: usize, y: usize) -> usize {
        if self.scanning.j_consecutive {
            x * self.ny
                + if self.scanning.alternating && x % 2 == 1 {
                    self.ny - 1 - y
                } else {
                    y
                }
        } else {
            y * self.nx
                + if self.scanning.alternating && y % 2 == 1 {
                    self.nx - 1 - x
                } else {
                    x
                }
        }
    }

    pub fn select(
        self,
        bounds: Bounds,
        limits: Limits,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Cell>, Error> {
        let grid = self.validate()?;
        let limits = limits.validate()?;
        let requested_area = bounds.area(grid.radius);
        if requested_area > limits.max_area_km2 * 1_000_000.0 {
            return Err(Error::Invalid(format!(
                "The box exceeds the {:.0} square-kilometre limit",
                limits.max_area_km2
            )));
        }
        let (origin, dx, dy, cyclic) = match grid.projection {
            Projection::RegularLatLon {
                longitude_increment,
                latitude_increment,
            } => (
                (bounds.unwrap(grid.first_longitude), grid.first_latitude),
                longitude_increment,
                latitude_increment,
                (longitude_increment * grid.nx as f64 - 360.0).abs() < longitude_increment * 0.01,
            ),
            Projection::Lambert { projection, dx, dy } => (
                projection.project(grid.first_longitude, grid.first_latitude),
                dx,
                dy,
                false,
            ),
        };
        let dx = if grid.scanning.i_negative { -dx } else { dx };
        let dy = if grid.scanning.j_positive { dy } else { -dy };
        let mut extent = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        // Sample the geographic boundary, including projection curvature, then
        // pad by two native cells. Cell overlap itself uses the native boundary.
        let width = bounds.width();
        let east_unwrapped = bounds.west + width;
        for step in 0..=80 {
            let f = step as f64 / 80.0;
            let longitude = bounds.west + width * f;
            let latitude = bounds.south + (bounds.north - bounds.south) * f;
            for (lon, lat) in [
                (longitude, bounds.south),
                (longitude, bounds.north),
                (bounds.west, latitude),
                (east_unwrapped, latitude),
            ] {
                let (x, y) = match grid.projection {
                    Projection::RegularLatLon { .. } => (lon, lat),
                    Projection::Lambert { projection, .. } => projection.project(lon, lat),
                };
                let (x, y) = ((x - origin.0) / dx, (y - origin.1) / dy);
                if !x.is_finite() || !y.is_finite() {
                    return Err(Error::Invalid(
                        "The box lies outside this model projection".into(),
                    ));
                }
                extent[0] = extent[0].min(x);
                extent[1] = extent[1].max(x);
                extent[2] = extent[2].min(y);
                extent[3] = extent[3].max(y);
            }
        }
        let x_start = (extent[0].floor() - 2.0).max(if cyclic { f64::NEG_INFINITY } else { 0.0 });
        let x_end = (extent[1].ceil() + 2.0).min(if cyclic {
            f64::INFINITY
        } else {
            grid.nx as f64 - 1.0
        });
        let y_start = (extent[2].floor() - 2.0).max(0.0);
        let y_end = (extent[3].ceil() + 2.0).min(grid.ny as f64 - 1.0);
        if x_start > x_end || y_start > y_end {
            return Err(Error::Data(
                "The box is outside the native model grid".into(),
            ));
        }
        let (x_start, x_end, y_start, y_end) =
            (x_start as i64, x_end as i64, y_start as i64, y_end as i64);
        let nx_win = (x_end - x_start + 1).max(0) as u64;
        let ny_win = (y_end - y_start + 1).max(0) as u64;
        let candidates = nx_win * ny_win;
        if candidates > limits.max_columns as u64 * 64 {
            return Err(Error::Invalid(
                "This selection requires too much native-grid work; draw a smaller box".into(),
            ));
        }

        let min_area = requested_area * 1.0e-12;
        let adx = dx.abs();
        let ady = dy.abs();
        let half_dx = 0.5 * adx;
        let half_dy = 0.5 * ady;
        let mut cells = Vec::new();

        match grid.projection {
            Projection::RegularLatLon { .. } => {
                let box_center = bounds.west + width * 0.5;
                let safe_unwrap_span = 180.0 - half_dx;
                let r2 = grid.radius * grid.radius;
                for y in y_start..=y_end {
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let cy = origin.1 + y as f64 * dy;
                    let cell_s = (cy - half_dy).clamp(-90.0, 90.0);
                    let cell_n = (cy + half_dy).clamp(-90.0, 90.0);
                    let lo_lat = cell_s.max(bounds.south);
                    let hi_lat = cell_n.min(bounds.north);
                    if lo_lat >= hi_lat {
                        continue;
                    }
                    let row_lat_factor =
                        r2 * (hi_lat.to_radians().sin() - lo_lat.to_radians().sin());
                    for x in x_start..=x_end {
                        let cx = origin.0 + x as f64 * dx;
                        let ucx = box_center + (cx - box_center + 180.0).rem_euclid(360.0) - 180.0;
                        let area = if adx < 180.0 && (ucx - box_center).abs() < safe_unwrap_span {
                            let lo_lon = (ucx - half_dx).max(bounds.west);
                            let hi_lon = (ucx + half_dx).min(east_unwrapped);
                            if hi_lon <= lo_lon {
                                continue;
                            }
                            row_lat_factor * (hi_lon - lo_lon).to_radians()
                        } else {
                            let corners = [
                                (cx - half_dx, cell_s),
                                (cx + half_dx, cell_s),
                                (cx + half_dx, cell_n),
                                (cx - half_dx, cell_n),
                            ];
                            bounds.overlap(&corners, grid.radius)
                        };
                        if area <= min_area {
                            continue;
                        }
                        let ix = if cyclic {
                            x.rem_euclid(grid.nx as i64) as usize
                        } else {
                            x as usize
                        };
                        cells.push(Cell {
                            index: grid.native_index(ix, y as usize),
                            longitude: normalize_longitude(cx),
                            latitude: cy,
                            overlap_area: area,
                        });
                        if cells.len() > limits.max_columns {
                            return Err(Error::Invalid(format!(
                                "The box contains more than {} native columns; draw a smaller box",
                                limits.max_columns
                            )));
                        }
                    }
                }
            }
            Projection::Lambert { projection, .. } => {
                // Share unprojected 9-point horizontal and vertical cell edges across
                // neighboring cells in the window, cutting boundary `unproject` calls
                // from 32 per cell to ~15 while deferring center `unproject` to hits.
                if cancelled() {
                    return Err(Error::Cancelled);
                }
                let cols = nx_win as usize;
                let build_horiz_row =
                    |y_edge: f64, dst: &mut Vec<[Coordinate; 9]>| -> Result<(), Error> {
                        dst.clear();
                        if cols == 0 {
                            return Ok(());
                        }
                        let mut prev_corner = if dx >= 0.0 {
                            projection.unproject(origin.0 + x_start as f64 * dx - half_dx, y_edge)
                        } else {
                            projection.unproject(origin.0 + x_start as f64 * dx + half_dx, y_edge)
                        };
                        for col in 0..cols {
                            if col > 0 && col % 64 == 0 && cancelled() {
                                return Err(Error::Cancelled);
                            }
                            let x = x_start + col as i64;
                            let cx = origin.0 + x as f64 * dx;
                            let x0 = cx - half_dx;
                            let x1 = cx + half_dx;
                            let mut seg = [(0.0_f64, 0.0_f64); 9];
                            if dx >= 0.0 {
                                seg[0] = prev_corner;
                                for (part, slot) in seg.iter_mut().enumerate().take(8).skip(1) {
                                    *slot = projection
                                        .unproject(x0 + (part as f64 * 0.125) * adx, y_edge);
                                }
                                let end_corner = projection.unproject(x1, y_edge);
                                seg[8] = end_corner;
                                prev_corner = end_corner;
                            } else {
                                let start_corner = projection.unproject(x0, y_edge);
                                seg[0] = start_corner;
                                for (part, slot) in seg.iter_mut().enumerate().take(8).skip(1) {
                                    *slot = projection
                                        .unproject(x0 + (part as f64 * 0.125) * adx, y_edge);
                                }
                                seg[8] = prev_corner;
                                prev_corner = start_corner;
                            }
                            dst.push(seg);
                        }
                        Ok(())
                    };

                let mut shared_horiz = Vec::with_capacity(cols);
                let mut next_horiz = Vec::with_capacity(cols);
                let first_cy = origin.1 + y_start as f64 * dy;
                if dy >= 0.0 {
                    build_horiz_row(first_cy - half_dy, &mut shared_horiz)?;
                } else {
                    build_horiz_row(first_cy + half_dy, &mut shared_horiz)?;
                }

                let build_vert_edge =
                    |x_edge: f64, y0: f64, c_bot: Coordinate, c_top: Coordinate| {
                        let mut seg = [(0.0_f64, 0.0_f64); 9];
                        seg[0] = c_bot;
                        for (part, slot) in seg.iter_mut().enumerate().take(8).skip(1) {
                            *slot = projection.unproject(x_edge, y0 + (part as f64 * 0.125) * ady);
                        }
                        seg[8] = c_top;
                        seg
                    };

                let mut polygon = [(0.0_f64, 0.0_f64); 32];
                for y in y_start..=y_end {
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let cy = origin.1 + y as f64 * dy;
                    let y0 = cy - half_dy;
                    let y1 = cy + half_dy;
                    if dy >= 0.0 {
                        build_horiz_row(y1, &mut next_horiz)?;
                    } else {
                        build_horiz_row(y0, &mut next_horiz)?;
                    }
                    let (bot_row, top_row) = if dy >= 0.0 {
                        (&shared_horiz, &next_horiz)
                    } else {
                        (&next_horiz, &shared_horiz)
                    };

                    let mut saved_vert = [(0.0_f64, 0.0_f64); 9];
                    for (col, x) in (x_start..=x_end).enumerate() {
                        if col > 0 && col % 64 == 0 && cancelled() {
                            return Err(Error::Cancelled);
                        }
                        let cx = origin.0 + x as f64 * dx;
                        let bot = &bot_row[col];
                        let top = &top_row[col];
                        let (left_edge, right_edge) = if dx >= 0.0 {
                            let left = if col == 0 {
                                build_vert_edge(cx - half_dx, y0, bot[0], top[0])
                            } else {
                                saved_vert
                            };
                            let right = build_vert_edge(cx + half_dx, y0, bot[8], top[8]);
                            saved_vert = right;
                            (left, right)
                        } else {
                            let right = if col == 0 {
                                build_vert_edge(cx + half_dx, y0, bot[8], top[8])
                            } else {
                                saved_vert
                            };
                            let left = build_vert_edge(cx - half_dx, y0, bot[0], top[0]);
                            saved_vert = left;
                            (left, right)
                        };

                        // Assemble 32-vertex boundary in exact counter-clockwise corner order.
                        polygon[0..8].copy_from_slice(&bot[0..8]);
                        polygon[8..16].copy_from_slice(&right_edge[0..8]);
                        for k in 0..8 {
                            polygon[16 + k] = top[8 - k];
                            polygon[24 + k] = left_edge[8 - k];
                        }

                        let area = bounds.overlap(&polygon, grid.radius);
                        if area <= min_area {
                            continue;
                        }
                        let (longitude, latitude) = projection.unproject(cx, cy);
                        cells.push(Cell {
                            index: grid.native_index(x as usize, y as usize),
                            longitude,
                            latitude,
                            overlap_area: area,
                        });
                        if cells.len() > limits.max_columns {
                            return Err(Error::Invalid(format!(
                                "The box contains more than {} native columns; draw a smaller box",
                                limits.max_columns
                            )));
                        }
                    }
                    std::mem::swap(&mut shared_horiz, &mut next_horiz);
                }
            }
        }
        if cells.is_empty() {
            return Err(Error::Data(
                "The box does not overlap any native model cells".into(),
            ));
        }
        Ok(cells)
    }
}

#[cfg(test)]
mod tests;
