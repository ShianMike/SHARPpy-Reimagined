//! Geographic boxes, clipping and physical area on the model's spherical Earth.

use super::Error;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

pub type Coordinate = (f64, f64); // longitude, latitude in degrees

impl Bounds {
    pub fn new(west: f64, south: f64, east: f64, north: f64) -> Result<Self, Error> {
        if ![west, south, east, north]
            .iter()
            .all(|value| value.is_finite())
            || !(-180.0..=180.0).contains(&west)
            || !(-180.0..=180.0).contains(&east)
            || south < -90.0
            || north > 90.0
            || south >= north
            || west == east
        {
            return Err(Error::Invalid(
                "Choose a nonempty geographic box within valid latitude and longitude bounds"
                    .into(),
            ));
        }
        let bounds = Self {
            west,
            south,
            east,
            north,
        };
        if bounds.width() <= 0.0 || bounds.width() > 180.0 {
            return Err(Error::Invalid(
                "Draw a smaller box spanning at most 180 degrees of longitude".into(),
            ));
        }
        Ok(bounds)
    }

    #[inline]
    pub fn width(self) -> f64 {
        if self.east > self.west {
            self.east - self.west
        } else {
            360.0 + self.east - self.west
        }
    }

    pub fn center(self) -> Coordinate {
        (
            normalize_longitude(self.west + self.width() / 2.0),
            (self.south + self.north) / 2.0,
        )
    }

    /// Unwrap around the box centre, keeping dateline-crossing cells contiguous.
    #[inline]
    pub fn unwrap(self, longitude: f64) -> f64 {
        let center = self.west + self.width() * 0.5;
        center + (longitude - center + 180.0).rem_euclid(360.0) - 180.0
    }

    pub fn area(self, radius: f64) -> f64 {
        radius
            * radius
            * self.width().to_radians()
            * (self.north.to_radians().sin() - self.south.to_radians().sin())
    }

    /// Clip the native cell boundary to geographic meridians and parallels.
    pub fn overlap(self, polygon: &[Coordinate], radius: f64) -> f64 {
        if polygon.len() < 3 {
            return 0.0;
        }
        let width = self.width();
        let east_unwrapped = self.west + width;
        let center = self.west + width * 0.5;

        // Fast stack path for standard 4-corner regular cells and 32-vertex Lambert cells.
        // Each of the 4 axis-aligned half-plane clips adds at most one vertex on convex
        // cells and remains well within 64 vertices for any 32-vertex boundary.
        if polygon.len() <= 32 {
            let mut buf_a = [(0.0_f64, 0.0_f64); 64];
            let mut buf_b = [(0.0_f64, 0.0_f64); 64];
            let mut min_lon = f64::INFINITY;
            let mut max_lon = f64::NEG_INFINITY;
            let mut min_lat = f64::INFINITY;
            let mut max_lat = f64::NEG_INFINITY;
            for (dst, &(lon, lat)) in buf_a[..polygon.len()].iter_mut().zip(polygon) {
                let u_lon = center + (lon - center + 180.0).rem_euclid(360.0) - 180.0;
                min_lon = min_lon.min(u_lon);
                max_lon = max_lon.max(u_lon);
                min_lat = min_lat.min(lat);
                max_lat = max_lat.max(lat);
                *dst = (u_lon, lat);
            }
            if max_lon <= self.west
                || min_lon >= east_unwrapped
                || max_lat <= self.south
                || min_lat >= self.north
            {
                return 0.0;
            }
            if min_lon >= self.west
                && max_lon <= east_unwrapped
                && min_lat >= self.south
                && max_lat <= self.north
            {
                return spherical_area(&buf_a[..polygon.len()], radius);
            }

            let mut len = polygon.len();
            let edges = [
                (0, self.west, true),
                (0, east_unwrapped, false),
                (1, self.south, true),
                (1, self.north, false),
            ];
            let mut overflowed = false;
            'stack_clip: for (pass, (axis, edge, above)) in edges.into_iter().enumerate() {
                if len == 0 {
                    return 0.0;
                }
                let (src, dst) = if pass % 2 == 0 {
                    (&buf_a[..len], &mut buf_b[..])
                } else {
                    (&buf_b[..len], &mut buf_a[..])
                };
                let mut out_len = 0usize;
                let mut previous = src[len - 1];
                for &current in src {
                    let a = if axis == 0 { previous.0 } else { previous.1 };
                    let b = if axis == 0 { current.0 } else { current.1 };
                    let previous_inside = if above { a >= edge } else { a <= edge };
                    let current_inside = if above { b >= edge } else { b <= edge };
                    if previous_inside != current_inside {
                        if out_len == dst.len() {
                            overflowed = true;
                            break 'stack_clip;
                        }
                        let ratio = (edge - a) / (b - a);
                        dst[out_len] = (
                            previous.0 + ratio * (current.0 - previous.0),
                            previous.1 + ratio * (current.1 - previous.1),
                        );
                        out_len += 1;
                    }
                    if current_inside {
                        if out_len == dst.len() {
                            overflowed = true;
                            break 'stack_clip;
                        }
                        dst[out_len] = current;
                        out_len += 1;
                    }
                    previous = current;
                }
                len = out_len;
            }
            if !overflowed {
                return spherical_area(&buf_a[..len], radius);
            }
        }

        let mut clipped: Vec<_> = polygon
            .iter()
            .map(|&(lon, lat)| {
                (
                    center + (lon - center + 180.0).rem_euclid(360.0) - 180.0,
                    lat,
                )
            })
            .collect();
        let mut scratch = Vec::with_capacity(clipped.len() + 8);
        for (axis, edge, above) in [
            (0, self.west, true),
            (0, east_unwrapped, false),
            (1, self.south, true),
            (1, self.north, false),
        ] {
            if clipped.is_empty() {
                return 0.0;
            }
            scratch.clear();
            let mut previous = *clipped.last().expect("nonempty polygon");
            for &current in &clipped {
                let a = if axis == 0 { previous.0 } else { previous.1 };
                let b = if axis == 0 { current.0 } else { current.1 };
                let previous_inside = if above { a >= edge } else { a <= edge };
                let current_inside = if above { b >= edge } else { b <= edge };
                if previous_inside != current_inside {
                    let ratio = (edge - a) / (b - a);
                    scratch.push((
                        previous.0 + ratio * (current.0 - previous.0),
                        previous.1 + ratio * (current.1 - previous.1),
                    ));
                }
                if current_inside {
                    scratch.push(current);
                }
                previous = current;
            }
            std::mem::swap(&mut clipped, &mut scratch);
        }
        spherical_area(&clipped, radius)
    }
}

#[inline]
pub fn normalize_longitude(longitude: f64) -> f64 {
    (longitude + 180.0).rem_euclid(360.0) - 180.0
}

/// Integral of sin(latitude) d(longitude) for linear geographic boundary segments.
/// Parallel edges are exact; curved projected edges are subdivided by their adapter.
pub fn spherical_area(polygon: &[Coordinate], radius: f64) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let mut integral = 0.0;
    let last = polygon[polygon.len() - 1];
    let mut lon_a = last.0.to_radians();
    let mut lat_a = last.1.to_radians();
    for &current in polygon {
        let lon_b = current.0.to_radians();
        let lat_b = current.1.to_radians();
        let dlat = lat_b - lat_a;
        let mid_sin = (0.5 * (lat_a + lat_b)).sin();
        let mean_sine = if dlat.abs() <= 2.0e-3 {
            // For |u| = |dlat|/2 <= 1e-3, sin(u)/u = 1 - u^2/6 + u^4/120 has
            // truncation error u^6/5040 < 2e-22 (< 0.5 ULP in f64), avoiding
            // a second `sin()` call on every subdivided projected edge.
            let u = 0.5 * dlat;
            let u2 = u * u;
            mid_sin * (1.0 - u2 * ((1.0 / 6.0) - u2 * (1.0 / 120.0)))
        } else {
            // A midpoint identity avoids cancellation near the equator.
            2.0 * mid_sin * (0.5 * dlat).sin() / dlat
        };
        integral += (lon_b - lon_a) * mean_sine;
        lon_a = lon_b;
        lat_a = lat_b;
    }
    (integral * radius * radius).abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    const RADIUS: f64 = 6_371_229.0;

    #[test]
    fn overlap_matches_analytic_partial_latitude_longitude_cells() {
        let cell = [(-1.0, 39.0), (1.0, 39.0), (1.0, 41.0), (-1.0, 41.0)];
        let bounds = Bounds::new(0.0, 40.0, 2.0, 42.0).unwrap();
        let expected = Bounds::new(0.0, 40.0, 1.0, 41.0).unwrap().area(RADIUS);
        assert!((bounds.overlap(&cell, RADIUS) / expected - 1.0).abs() < 1.0e-10);
        let equatorial = Bounds::new(-1.0, 0.0, 1.0, 2.0).unwrap().area(RADIUS);
        let polar = Bounds::new(-1.0, 70.0, 1.0, 72.0).unwrap().area(RADIUS);
        assert!(equatorial > polar * 2.0);
    }

    #[test]
    fn dateline_cells_are_clipped_without_selecting_the_opposite_hemisphere() {
        let bounds = Bounds::new(179.5, 0.0, -179.5, 1.0).unwrap();
        assert_eq!(bounds.width(), 1.0);
        let cell = [(179.0, 0.0), (-179.0, 0.0), (-179.0, 1.0), (179.0, 1.0)];
        assert!((bounds.overlap(&cell, RADIUS) / bounds.area(RADIUS) - 1.0).abs() < 1.0e-10);
        assert_eq!(
            bounds.overlap(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)], RADIUS),
            0.0
        );
    }

    #[test]
    fn invalid_and_empty_geographic_selections_are_rejected() {
        for values in [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0, 0.0],
            [0.0, 90.0, 1.0, 91.0],
            [f64::NAN, 0.0, 1.0, 1.0],
        ] {
            assert!(Bounds::new(values[0], values[1], values[2], values[3]).is_err());
        }
    }

    #[test]
    fn overlap_handles_nonconvex_30_vertex_polygon_exceeding_64_clipped_vertices() {
        let bounds = Bounds::new(0.0, 0.0, 10.0, 10.0).unwrap();
        let mut polygon = Vec::with_capacity(30);
        for _ in 0..10 {
            polygon.extend_from_slice(&[(-1.0, 11.0), (5.0, -1.0), (11.0, 9.0)]);
        }
        let area = bounds.overlap(&polygon, RADIUS);
        assert!(area.is_finite() && area > 0.0);
        let mut vec_polygon = polygon.clone();
        vec_polygon.extend_from_slice(&[(-1.0, 11.0), (5.0, -1.0), (11.0, 9.0)]);
        let vec_area = bounds.overlap(&vec_polygon, RADIUS);
        assert!(vec_area.is_finite() && vec_area > 0.0);
    }
}
