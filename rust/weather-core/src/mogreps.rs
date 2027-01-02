//! Fields from the Met Office's per-cycle MOGREPS NetCDF products.

mod pressure;
use hdf5_reader::{Dataset, Hdf5File, OpenOptions};
pub use pressure::Column;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    Global,
    Uk,
}

impl Grid {
    pub fn dimensions(self) -> (usize, usize, usize) {
        match self {
            Self::Global => (1280, 960, 18),
            Self::Uk => (1042, 970, 3),
        }
    }
}

/// Coordinates for planes in the public Met Office NetCDF files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    Pressure,
    WetBulbPressure,
    Height,
    Soil,
    Threshold,
    Percentile,
}
impl Axis {
    fn metadata(self) -> (&'static str, &'static str, u64) {
        match self {
            Self::Pressure => ("pressure", "Pa", 33),
            Self::WetBulbPressure => ("pressure", "Pa", 3),
            Self::Height => ("height", "m", 33),
            Self::Soil => ("depth", "m", 4),
            Self::Threshold => ("threshold", "m", 13),
            // The Met Office percentile coordinate carries the source unit.
            Self::Percentile => ("percentile", "m", 5),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Quantity {
    pub file: &'static str,
    pub variable: &'static str,
    pub unit: &'static str,
    pub long_name: bool,
    pub axis: Option<Axis>,
}

/// One Met Office file contains one physical quantity for all realizations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Additional(Quantity),
    LevelHumidity,
    Temperature,
    Dewpoint,
    Humidity,
    Pressure,
    Mslp,
    Gust,
    Speed,
    Direction,
    Precipitation,
    ThreeHourRain,
    PrecipRate,
    SnowRate,
    MixedCape,
    MixedCin,
    UnstableCape,
    SurfaceCape,
    SurfaceCin,
    Reflectivity,
    Height,
    AirTemp,
    SpecificHumidity,
    LevelSpeed,
    LevelDirection,
}
use Parameter::*;

impl Parameter {
    fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Additional(q) => (q.file, q.variable, q.unit),
            LevelHumidity => (
                "relative_humidity_on_pressure_levels",
                "relative_humidity",
                "1",
            ),
            Temperature => ("temperature_at_screen_level", "air_temperature", "K"),
            Dewpoint => (
                "temperature_of_dew_point_at_screen_level",
                "dew_point_temperature",
                "K",
            ),
            Humidity => (
                "relative_humidity_at_screen_level",
                "relative_humidity",
                "1",
            ),
            Pressure => ("pressure_at_surface", "surface_air_pressure", "Pa"),
            Mslp => (
                "pressure_at_mean_sea_level",
                "air_pressure_at_sea_level",
                "Pa",
            ),
            Gust => ("wind_gust_at_10m", "wind_speed_of_gust", "m s-1"),
            Speed => ("wind_speed_at_10m", "wind_speed", "m s-1"),
            Direction => ("wind_direction_at_10m", "wind_from_direction", "degrees"),
            Precipitation => (
                "precipitation_accumulation-PT01H",
                "lwe_thickness_of_precipitation_amount",
                "m",
            ),
            ThreeHourRain => (
                "precipitation_accumulation-PT03H",
                "lwe_thickness_of_precipitation_amount",
                "m",
            ),
            PrecipRate => ("precipitation_rate", "lwe_precipitation_rate", "m s-1"),
            SnowRate => ("snowfall_rate", "lwe_snowfall_rate", "m s-1"),
            MixedCape => (
                "CAPE_mixed_layer_lowest_500m",
                "atmosphere_convective_available_potential_energy",
                "J kg-1",
            ),
            MixedCin => (
                "CIN_mixed_layer_lowest_500m",
                "atmosphere_convective_inhibition",
                "J kg-1",
            ),
            UnstableCape => (
                "CAPE_most_unstable_below_500hPa",
                "atmosphere_convective_available_potential_energy",
                "J kg-1",
            ),
            SurfaceCape => (
                "CAPE_surface",
                "atmosphere_convective_available_potential_energy_wrt_surface",
                "J kg-1",
            ),
            SurfaceCin => (
                "CIN_surface",
                "atmosphere_convective_inhibition_wrt_surface",
                "J kg-1",
            ),
            Reflectivity => (
                "total_radar_reflectivity_max_in_column",
                "total_radar_reflectivity_max_in_column",
                "dBZ",
            ),
            Height => (
                "geopotential_height_on_pressure_levels",
                "geopotential_height",
                "m",
            ),
            SpecificHumidity => (
                "specific_humidity_on_pressure_levels",
                "specific_humidity",
                "kg kg-1",
            ),
            AirTemp => ("temperature_on_pressure_levels", "air_temperature", "K"),
            LevelSpeed => ("wind_speed_on_pressure_levels", "wind_speed", "m s-1"),
            LevelDirection => (
                "wind_direction_on_pressure_levels",
                "wind_from_direction",
                "degrees",
            ),
        }
    }

    pub fn file_name(self) -> &'static str {
        self.names().0
    }

    fn axis(self) -> Option<Axis> {
        match self {
            Additional(q) => q.axis,
            Height | AirTemp | SpecificHumidity | LevelSpeed | LevelDirection | LevelHumidity => {
                Some(Axis::Pressure)
            }
            _ => None,
        }
    }

    fn interval(self) -> Option<i32> {
        match self {
            Precipitation => Some(3600),
            ThreeHourRain => Some(10800),
            Additional(q) if q.file.ends_with("-PT01H") => Some(3600),
            Additional(q) if q.file.ends_with("-PT03H") => Some(10800),
            Additional(q) if q.file.ends_with("-PT15M") => Some(900),
            _ => None,
        }
    }

    fn height(self) -> Option<f32> {
        match self {
            Additional(q) if q.file.contains("_at_screen_level") => Some(1.5),
            Additional(q) if q.file.contains("_at_10m") => Some(10.),
            Temperature | Dewpoint | Humidity => Some(1.5),
            Speed | Direction | Gust => Some(10.),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Forecast {
    pub grid: Grid,
    pub parameter: Parameter,
    pub reference_time: i64,
    pub forecast_hour: u32,
}

pub struct Data {
    pub ids: Vec<i32>,
    pub values: Vec<f32>,
}

fn options() -> OpenOptions {
    OpenOptions::default()
        .with_max_read_bytes(96 << 20)
        .with_max_chunk_bytes(16 << 20)
        .with_chunk_cache_bytes(0)
}

fn validate_axes(
    file: &Hdf5File,
    grid: Grid,
    variable: &Dataset,
    parameter: Parameter,
) -> Result<(), String> {
    let (width, height, _) = grid.dimensions();
    let (mapping, axes) = match grid {
        Grid::Global => (
            "latitude_longitude",
            [
                ("latitude", height, -89.90625, 0.1875),
                ("longitude", width, -180.0 + 0.28125 / 2.0, 0.28125),
            ],
        ),
        Grid::Uk => (
            "lambert_azimuthal_equal_area",
            [
                ("projection_y_coordinate", height, -1036000.0, 2000.0),
                ("projection_x_coordinate", width, -1158000.0, 2000.0),
            ],
        ),
    };
    let (_, key, units) = parameter.names();
    let mut expected_attrs = vec![("units", units), ("grid_mapping", mapping)];
    if parameter == Reflectivity || matches!(parameter,Additional(q) if q.long_name) {
        expected_attrs.push(("long_name", key))
    } else {
        expected_attrs.push(("standard_name", key))
    }
    if let Additional(q) = parameter {
        if parameter.interval().is_some() {
            let method = if q.file.contains("_max-") {
                "time: maximum"
            } else if q.file.contains("_min-") {
                "time: minimum"
            } else {
                "time: sum"
            };
            expected_attrs.push(("cell_methods", method));
        }
        if q.file == "CIN_most_unstable_below_500hPa" {
            expected_attrs.push((
                "long_name",
                "atmosphere_convective_inhibition_assuming_most_unstable_parcel_from_below_500hpa",
            ));
        }
    }
    match parameter {
        MixedCape=>expected_attrs.push(("long_name","atmosphere_convective_available_potential_energy_assuming_mixed_layer_parcel_for_lowest_500m")),
        UnstableCape=>expected_attrs.push(("long_name","atmosphere_convective_available_potential_energy_assuming_most_unstable_parcel_from_below_500hpa")),
        MixedCin=>expected_attrs.push(("long_name","atmosphere_convective_inhibition_assuming_mixed_layer_parcel_for_lowest_500m")),
        Precipitation | ThreeHourRain => expected_attrs.push(("cell_methods","time: sum")),
        _=>{}
    }
    for (name, expected) in expected_attrs {
        if variable
            .attribute(name)
            .and_then(|a| a.read_string())
            .ok()
            .as_deref()
            != Some(expected)
        {
            return Err(format!("Unexpected MOGREPS {name}"));
        }
    }
    for (name, size, start, step) in axes {
        let axis = file.dataset(name).map_err(|e| e.to_string())?;
        if axis.shape() != [size as u64]
            || !axis
                .read_array::<f32>()
                .map_err(|e| e.to_string())?
                .iter()
                .enumerate()
                .all(|(i, &v)| v == start + step * i as f32)
        {
            return Err(format!("Unexpected MOGREPS {name} axis"));
        }
    }
    if grid == Grid::Uk {
        let crs = file.dataset(mapping).map_err(|e| e.to_string())?;
        for (key, expected) in [
            ("longitude_of_projection_origin", -2.5),
            ("latitude_of_projection_origin", 54.9),
            ("semi_major_axis", 6378137.0),
            ("semi_minor_axis", 6356752.314140356),
            ("false_easting", 0.0),
            ("false_northing", 0.0),
        ] {
            let value = crs
                .attribute(key)
                .and_then(|a| a.read_scalar::<f64>())
                .map_err(|e| e.to_string())?;
            if !value.is_finite() || (value - expected).abs() > 1e-6 {
                return Err(format!("Unexpected MOGREPS projection {key}"));
            }
        }
    }
    Ok(())
}

impl Forecast {
    /// Keep each UK cycle separate. The three realization identifiers rotate between runs.
    fn open(self, file: &Hdf5File) -> Result<(Dataset, Vec<i32>), String> {
        let Self {
            grid,
            parameter,
            reference_time,
            forecast_hour,
        } = self;
        let (width, height, members) = grid.dimensions();
        let variable = file
            .dataset(parameter.names().1)
            .map_err(|e| e.to_string())?;
        let ids = file.dataset("realization").map_err(|e| e.to_string())?;
        let mut expected = vec![members as u64, height as u64, width as u64];
        if let Some(axis) = parameter.axis() {
            expected.insert(1, axis.metadata().2);
        }
        if variable.shape() != expected || ids.shape() != [members as u64] {
            return Err("Unexpected MOGREPS dimensions".into());
        }
        let ids = ids
            .read_array::<i32>()
            .map_err(|e| e.to_string())?
            .into_raw_vec_and_offset()
            .0;
        if ids.iter().collect::<HashSet<_>>().len() != members {
            return Err("Duplicate MOGREPS realization".into());
        }
        validate_axes(file, grid, &variable, parameter)?;

        let scalar = |name: &str| {
            let dataset = file.dataset(name).map_err(|e| e.to_string())?;
            if !dataset.shape().is_empty() {
                return Err(format!("Expected scalar {name}"));
            }
            Ok(dataset)
        };
        let lead = i64::from(forecast_hour) * 3600;
        let valid_time = reference_time
            .checked_add(lead)
            .ok_or("Invalid MOGREPS run")?;
        for (name, expected) in [
            ("forecast_reference_time", reference_time),
            ("time", valid_time),
        ] {
            if scalar(name)?
                .read_array::<i64>()
                .map_err(|e| e.to_string())?[[]]
                != expected
            {
                return Err(format!("MOGREPS {name} does not match requested cycle"));
            }
        }
        if i64::from(
            scalar("forecast_period")?
                .read_array::<i32>()
                .map_err(|e| e.to_string())?[[]],
        ) != lead
        {
            return Err("Unexpected MOGREPS forecast period".into());
        }
        if let Some(expected) = parameter.height() {
            if scalar("height")?
                .read_array::<f32>()
                .map_err(|e| e.to_string())?[[]]
                != expected
            {
                return Err("Unexpected MOGREPS sensor height".into());
            }
        }
        if let Some(duration) = parameter.interval() {
            let bounds = file
                .dataset("forecast_period_bnds")
                .map_err(|e| e.to_string())?;
            if bounds.shape() != [2]
                || bounds
                    .read_array::<i32>()
                    .map_err(|e| e.to_string())?
                    .as_slice()
                    != Some(&[lead as i32 - duration, lead as i32])
            {
                return Err("Unexpected MOGREPS precipitation interval".into());
            }
        }
        Ok((variable, ids))
    }

    pub fn surface(self, bytes: Vec<u8>) -> Result<Data, String> {
        let file = Hdf5File::from_vec_with_options(bytes, options()).map_err(|e| e.to_string())?;
        let (variable, ids) = self.open(&file)?;
        // UK land/sea masks use NC_INT, including F000. Do not interpret
        // integer bits as tiny floating-point fractions.
        let mut values = if matches!(self.parameter, Additional(q) if q.file=="landsea_mask") {
            variable
                .read_array_uncached::<i32>()
                .map_err(|e| e.to_string())?
                .iter()
                .map(|&v| {
                    if matches!(v, 0 | 1) {
                        v as f32
                    } else {
                        f32::NAN
                    }
                })
                .collect::<Vec<_>>()
        } else {
            variable
                .read_array_uncached::<f32>()
                .map_err(|e| e.to_string())?
                .into_raw_vec_and_offset()
                .0
        };
        self.scale(&mut values);
        Ok(Data { ids, values })
    }

    fn scale(&self, values: &mut [f32]) {
        let factor = match self.parameter {
            Humidity | LevelHumidity => 100.,
            Precipitation | ThreeHourRain | PrecipRate | SnowRate => 1000.,
            _ => 1.,
        };
        if factor != 1. {
            for v in values {
                *v *= factor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_non_netcdf_response() {
        let f = Forecast {
            grid: Grid::Uk,
            parameter: Temperature,
            reference_time: 0,
            forecast_hour: 6,
        };
        assert!(f.surface(b"Access Denied".to_vec()).is_err());
    }
}
