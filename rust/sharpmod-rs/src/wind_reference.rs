//! Common NOAA grid-relative wind conventions for GRIB decoders and providers.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reference {
    pub cone: f64,
    pub origin: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum GridWindRotation {
    #[default]
    EarthRelative,
    Conic(Reference),
    RotatedLatLon {
        north_pole_lat_rad: f64,
        north_pole_lon_deg: f64,
    },
}

impl GridWindRotation {
    pub fn is_grid_relative(self) -> bool {
        !matches!(self, Self::EarthRelative)
    }

    pub fn lambert(first: f64, second: f64, origin: f64) -> Result<Self, &'static str> {
        Reference::lambert(first, second, origin).map(Self::Conic)
    }

    pub fn polar(southern: bool, origin: f64) -> Result<Self, &'static str> {
        Reference::polar(southern, origin).map(Self::Conic)
    }

    /// WMO GRIB2 Template 3.1 (`rotated_ll`) wind rotation from its rotated southern pole.
    pub fn rotated_lat_lon(
        south_pole_lat: f64,
        south_pole_lon: f64,
        angle_of_rotation: f64,
    ) -> Result<Self, &'static str> {
        if !south_pole_lat.is_finite()
            || !south_pole_lon.is_finite()
            || !angle_of_rotation.is_finite()
            || !(-90.0..=90.0).contains(&south_pole_lat)
        {
            return Err("invalid GRIB rotated_ll wind projection metadata");
        }
        if angle_of_rotation.abs() > 1e-9 {
            return Err("unsupported rotated_ll angle of rotation");
        }
        if south_pole_lat <= -90.0 + 1e-12 {
            return Ok(Self::EarthRelative);
        }
        Ok(Self::RotatedLatLon {
            north_pole_lat_rad: (-south_pole_lat).to_radians(),
            north_pole_lon_deg: south_pole_lon - 180.0,
        })
    }

    pub fn rotate(self, u: f64, v: f64, latitude: f64, longitude: f64) -> (f64, f64) {
        match self {
            Self::EarthRelative => (u, v),
            Self::Conic(reference) => reference.rotate(u, v, longitude),
            Self::RotatedLatLon {
                north_pole_lat_rad,
                north_pole_lon_deg,
            } => {
                let (pole_sin, pole_cos) = north_pole_lat_rad.sin_cos();
                let (lat_sin, lat_cos) = latitude.to_radians().sin_cos();
                let (dlon_sin, dlon_cos) =
                    crate::lambert::normalize_longitude(longitude - north_pole_lon_deg)
                        .to_radians()
                        .sin_cos();
                let a = pole_sin * lat_cos - pole_cos * lat_sin * dlon_cos;
                let b = -pole_cos * dlon_sin;
                let norm = a.hypot(b);
                if !norm.is_finite() || norm < 1e-12 {
                    return (u, v);
                }
                let cos_t = a / norm;
                let sin_t = b / norm;
                (cos_t * u + sin_t * v, -sin_t * u + cos_t * v)
            }
        }
    }
}

pub(crate) struct Precision {
    pub source_f32: (bool, bool),
    pub longitude_f32: bool,
    pub components_f32: bool,
}

impl Reference {
    fn new(cone: f64, origin: f64) -> Result<Self, &'static str> {
        if !cone.is_finite() || !origin.is_finite() || cone.abs() < 1e-12 {
            return Err("invalid GRIB wind projection metadata");
        }
        Ok(Self { cone, origin })
    }

    pub fn lambert(first: f64, second: f64, origin: f64) -> Result<Self, &'static str> {
        let (first, second) = (first.to_radians(), second.to_radians());
        if first.abs() >= std::f64::consts::FRAC_PI_2 || second.abs() >= std::f64::consts::FRAC_PI_2
        {
            return Err("invalid Lambert standard parallels");
        }
        let cone = if (first - second).abs() < 1e-12 {
            first.sin()
        } else {
            (first.cos() / second.cos()).ln()
                / ((std::f64::consts::FRAC_PI_4 + second / 2.0).tan()
                    / (std::f64::consts::FRAC_PI_4 + first / 2.0).tan())
                .ln()
        };
        Self::new(cone, origin)
    }

    pub fn polar(southern: bool, origin: f64) -> Result<Self, &'static str> {
        Self::new(if southern { -1.0 } else { 1.0 }, origin)
    }

    pub fn rotate(self, u: f64, v: f64, longitude: f64) -> (f64, f64) {
        let angle =
            (self.cone * crate::lambert::normalize_longitude(longitude - self.origin)).to_radians();
        let (sine, cosine) = angle.sin_cos();
        (cosine * u + sine * v, -sine * u + cosine * v)
    }

    pub fn masked_rotate(
        self,
        u: f64,
        v: f64,
        longitude: f64,
        missing: f64,
        precision: &Precision,
    ) -> (f64, f64) {
        let source_missing = |single| {
            if single {
                f64::from(missing as f32)
            } else {
                missing
            }
        };
        if !u.is_finite()
            || !v.is_finite()
            || u == source_missing(precision.source_f32.0)
            || v == source_missing(precision.source_f32.1)
        {
            return (missing, missing);
        }
        let (sine, cosine) = if precision.longitude_f32 {
            let delta = ((longitude as f32 - self.origin as f32 + 180.0).rem_euclid(360.0)) - 180.0;
            let (s, c) = ((self.cone as f32 * delta).to_radians()).sin_cos();
            (f64::from(s), f64::from(c))
        } else {
            let angle = (self.cone * crate::lambert::normalize_longitude(longitude - self.origin))
                .to_radians();
            angle.sin_cos()
        };
        if precision.components_f32 {
            let (u, v, s, c) = (u as f32, v as f32, sine as f32, cosine as f32);
            (f64::from(c * u + s * v), f64::from(-s * u + c * v))
        } else {
            (cosine * u + sine * v, -sine * u + cosine * v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn true_east_north_rotation_preserves_speed_meridian_and_wrap() {
        let reference = Reference::lambert(38.5, 38.5, -97.5).unwrap();
        assert_eq!(reference.rotate(3.0, 4.0, -97.5), (3.0, 4.0));
        let (u, v) = reference.rotate(3.0, 4.0, -120.0);
        assert!((u.hypot(v) - 5.0).abs() < 1e-12);
        assert_eq!(reference.rotate(3.0, 4.0, 240.0), (u, v));
        assert!(u < 3.0 && v > 4.0);
        assert!(Reference::lambert(0.0, 0.0, -97.5).is_err());
        assert!(Reference::lambert(90.0, 90.0, -97.5).is_err());
        assert!(Reference::polar(false, f64::NAN).is_err());
    }
    #[test]
    fn polar_hemispheres_rotate_in_opposite_directions() {
        let north = Reference::polar(false, 0.0)
            .unwrap()
            .rotate(10.0, 0.0, 90.0);
        let south = Reference::polar(true, 0.0).unwrap().rotate(10.0, 0.0, 90.0);
        assert!(north.0.abs() < 1e-12 && (north.1 + 10.0).abs() < 1e-12);
        assert!(south.0.abs() < 1e-12 && (south.1 - 10.0).abs() < 1e-12);
    }
    #[test]
    fn invalid_components_never_export_half_a_rotated_vector() {
        let reference = Reference::lambert(38.5, 38.5, -97.5).unwrap();
        for missing in [-9999.0, -1234.0] {
            for invalid in [missing, f64::NAN, f64::INFINITY] {
                let precision = Precision {
                    source_f32: (false, false),
                    longitude_f32: false,
                    components_f32: false,
                };
                assert_eq!(
                    reference.masked_rotate(3.0, invalid, -120.0, missing, &precision),
                    (missing, missing)
                );
                assert_eq!(
                    reference.masked_rotate(invalid, 4.0, -120.0, missing, &precision),
                    (missing, missing)
                );
            }
        }
    }

    #[test]
    fn configured_missing_values_use_the_precision_of_each_source_component() {
        let reference = Reference::lambert(38.5, 38.5, -97.5).unwrap();
        let missing = -9999.1234;
        let encoded = f64::from(missing as f32);
        let precision = Precision {
            source_f32: (false, true),
            longitude_f32: false,
            components_f32: false,
        };
        assert_eq!(
            reference.masked_rotate(3.0, encoded, -120.0, missing, &precision),
            (missing, missing)
        );
    }

    #[test]
    fn rotated_lat_lon_matches_rrfs_na_tangent_vectors_and_preserves_speed() {
        // Operational RRFS A 13-km North America rotated_ll pole: sp_lat=-35, sp_lon=247, angle=0.
        let rotation = GridWindRotation::rotated_lat_lon(-35.0, 247.0, 0.0).unwrap();
        assert!(rotation.is_grid_relative());
        // On the central meridian (-113 deg) at 55N (rotated 0, 0), grid axes align with true E/N.
        let (u_c, v_c) = rotation.rotate(6.0, -8.0, 55.0, -113.0);
        assert!((u_c - 6.0).abs() < 1e-12 && (v_c + 8.0).abs() < 1e-12);
        // At Norman OK (35.2221N, -97.5001W), verified against ecCodes RRFS NA grid neighbors.
        let (east_u, north_u) = rotation.rotate(1.0, 0.0, 35.2221, -97.5001);
        let (east_v, north_v) = rotation.rotate(0.0, 1.0, 35.2221, -97.5001);
        assert!((east_u - 0.973055).abs() < 1e-5 && (north_u + 0.230572).abs() < 1e-5);
        assert!((east_v - 0.230572).abs() < 1e-5 && (north_v - 0.973055).abs() < 1e-5);
        // Longitude wrapping and speed preservation across quadrants.
        let (u1, v1) = rotation.rotate(12.0, -5.0, 35.2221, -97.5001);
        let (u2, v2) = rotation.rotate(12.0, -5.0, 35.2221, 262.4999);
        assert!((u1 - u2).abs() < 1e-12 && (v1 - v2).abs() < 1e-12);
        assert!((u1.hypot(v1) - 13.0).abs() < 1e-12);
        // Unrotated south pole (-90 deg) simplifies to EarthRelative.
        assert_eq!(
            GridWindRotation::rotated_lat_lon(-90.0, 0.0, 0.0).unwrap(),
            GridWindRotation::EarthRelative
        );
        // Reject invalid pole metadata and unsupported non-zero angle of rotation.
        assert!(GridWindRotation::rotated_lat_lon(-95.0, 247.0, 0.0).is_err());
        assert!(GridWindRotation::rotated_lat_lon(-35.0, f64::NAN, 0.0).is_err());
        assert!(GridWindRotation::rotated_lat_lon(-35.0, 247.0, 15.0).is_err());
    }
}
