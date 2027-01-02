//! Assemble point values through the same thermodynamics, wind and surface
//! checks as a gridded point sounding. Inputs use hPa, metres MSL, K and m/s.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Moisture {
    Relative(f64),
    Specific(f64),
    Dewpoint(f64),
}

pub(crate) struct Level {
    pub pressure: f64,
    pub height: f64,
    pub omega: Option<f64>,
    pub temperature: f64,
    pub moisture: Moisture,
    pub wind: (f64, f64),
}

pub(crate) struct Surface {
    pub pressure: f64,
    pub height: Option<f64>,
    pub temperature: f64,
    pub moisture: Moisture,
    pub wind: (f64, f64),
}

pub(crate) fn assemble(
    latitude: f64,
    longitude: f64,
    surface: Surface,
    mut levels: Vec<Level>,
) -> Result<DecodedPoint, GribError> {
    use Moisture::*;
    levels.sort_by(|a, b| b.pressure.total_cmp(&a.pressure));
    if levels.windows(2).any(|w| w[0].pressure == w[1].pressure) {
        return Err(GribError::new("Duplicate ensemble pressure level"));
    }
    // Prefer the native terrain field. For products without it, estimate
    // surface height from the nearest pair of finite pressure levels.
    let height = surface
        .height
        .or_else(|| {
            let heights: Vec<_> = levels
                .iter()
                .filter(|l| l.height.is_finite())
                .map(|l| (l.pressure, l.height))
                .collect();
            crate::point_providers::surface_height_at(
                heights.len(),
                |i| heights[i],
                surface.pressure,
            )
        })
        .ok_or_else(|| GribError::new("No height reference for ensemble surface"))?;
    let mut data = RecordAssembler {
        surface_height: Some(height),
        surface_pressure: Some(surface.pressure),
        surface_temperature: Some(surface.temperature),
        surface_u_wind: Some(surface.wind.0),
        surface_v_wind: Some(surface.wind.1),
        ..Default::default()
    };
    match surface.moisture {
        Relative(rh) => data.surface_relative_humidity = Some(rh),
        Specific(q) => data.surface_specific_humidity = Some(q),
        Dewpoint(td) => data.surface_dewpoint = Some(td),
    }
    for (order, level) in levels.into_iter().enumerate() {
        let moisture = match level.moisture {
            Relative(rh) => (FieldKind::RelativeHumidity, rh),
            Specific(q) => (FieldKind::SpecificHumidity, q),
            Dewpoint(td) => (FieldKind::Dewpoint, td),
        };
        if let Some(omega) = level.omega {
            data.insert(level.pressure, FieldKind::Omega, omega, order);
        }
        for (kind, v) in [
            (FieldKind::GeopotentialHeight, level.height),
            (FieldKind::Temperature, level.temperature),
            moisture,
            (FieldKind::UWind, level.wind.0),
            (FieldKind::VWind, level.wind.1),
        ] {
            if !v.is_finite() && level.pressure < surface.pressure {
                return Err(GribError::new(format!(
                    "Missing ensemble {kind:?} at {} hPa",
                    level.pressure
                )));
            }
            data.insert(level.pressure, kind, v, order);
        }
    }
    let point = data.assemble(
        GridPoint {
            index: 0,
            latitude,
            longitude,
        },
        Some(-9999.),
    )?;
    if !point.surface_merged || point.level_count < 3 {
        return Err(GribError::new(
            "Insufficient above-ground data or invalid ensemble surface",
        ));
    }
    Ok(point)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn surface() -> Surface {
        Surface {
            pressure: 936.,
            height: None,
            temperature: 290.,
            moisture: Moisture::Dewpoint(287.),
            wind: (0., -10.),
        }
    }
    fn level(pressure: f64, height: f64) -> Level {
        Level {
            pressure,
            height,
            omega: None,
            temperature: 277.,
            moisture: Moisture::Relative(80.),
            wind: (8., -3.),
        }
    }
    #[test]
    fn verified_surface_removes_buried_levels_and_preserves_wind_units() {
        let p = assemble(
            43.,
            -78.,
            surface(),
            vec![level(500., 5500.), level(1000., 100.), level(850., 1500.)],
        )
        .unwrap();
        assert_eq!(p.below_ground_levels_removed, 1);
        assert_eq!(&p.matrix[..3], &[936., 850., 500.]);
        assert!((100.0..1500.0).contains(&p.matrix[3]));
        assert!((p.matrix[9] - 13.85).abs() < 1e-6);
        assert!((p.matrix[15] - 19.4384449).abs() < 1e-6);
    }
    #[test]
    fn uses_reported_terrain_and_pressure_velocity_when_available() {
        let ground = Surface {
            height: Some(637.),
            ..surface()
        };
        let wind = Level {
            omega: Some(-0.25),
            ..level(850., 1500.)
        };
        let p = assemble(43., -78., ground, vec![wind, level(500., 5500.)]).unwrap();
        assert_eq!(p.matrix[p.level_count], 637.);
        assert_eq!(p.matrix[6 * p.level_count + 1], -0.25);
    }
    #[test]
    fn no_partial_or_unverified_profile() {
        let levels = || vec![level(500., 5500.), level(850., 1520.)];
        assert!(assemble(
            0.,
            0.,
            Surface {
                pressure: f64::NAN,
                ..surface()
            },
            levels()
        )
        .is_err());
        let mut missing = levels();
        missing[0].wind.0 = f64::NAN;
        assert!(assemble(0., 0., surface(), missing).is_err());
    }
}
