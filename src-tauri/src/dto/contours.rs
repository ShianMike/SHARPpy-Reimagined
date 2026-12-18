//! Contour-line DTOs: the isolines of one product's contour field.
//! Read from the bridge in snake_case, written to the webview in camelCase.

use serde::{Deserialize, Serialize};

use crate::dto::checks::{check_lat_lon, check_text};
use crate::dto::models::Bounds;

pub const MAX_SEGMENTS: usize = 100_000;
const MAX_PATH_POINTS: usize = 200_000;
const MAX_CONTOUR_LABELS: usize = 256;
const MAX_PRESSURE_LABELS: usize = 2_048;
/// A frame never carries more named systems than a readable analysis draws.
pub const MAX_CENTERS: usize = 64;

/// Display winds: low 9 bits are from degrees, high 7 bits are speed / 5 kt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct WindBarbGrid {
    pub width: u32,
    pub height: u32,
    pub bounds: Bounds,
    pub data_base64: String,
}

impl WindBarbGrid {
    pub fn validate(&self) -> Result<(), String> {
        let count = u64::from(self.width) * u64::from(self.height);
        if self.width == 0
            || self.height == 0
            || self.width > 4096
            || self.height > 4096
            || count > 8_000_000
        {
            return Err("wind grid dimensions are out of range".into());
        }
        check_lat_lon(Some(self.bounds.south), Some(self.bounds.west))?;
        check_lat_lon(Some(self.bounds.north), Some(self.bounds.east))?;
        if self.bounds.west >= self.bounds.east || self.bounds.south >= self.bounds.north {
            return Err("wind bounds are empty".into());
        }
        if self.data_base64.len() as u64 != (count * 2).div_ceil(3) * 4 {
            return Err("wind grid has the wrong encoded length".into());
        }
        let bytes = base64_simd::STANDARD
            .decode_to_vec(&self.data_base64)
            .map_err(|_| "wind grid is not base64")?;
        if bytes.len() as u64 != count * 2
            || bytes.as_chunks::<2>().0.iter().any(|pair| {
                let cell = u16::from_le_bytes(*pair);
                cell != u16::MAX && (cell & 511) > 359
            })
        {
            return Err("wind grid contains invalid cells".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContourLabel {
    pub position: [f64; 2],
    pub value: f64,
}

/// One named synoptic system of the pressure field: `"H"` or `"L"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct PressureCenter {
    pub lon: f64,
    pub lat: f64,
    pub kind: String,
    pub value: i32,
}

/// One smoothed 1000-500 mb thickness polyline paired with its dam level.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct ThicknessPath {
    pub value: f64,
    pub points: Vec<[f64; 2]>,
}

/// The 1000-500 mb thickness overlay of one frame, in decametres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct ThicknessContours {
    pub unit: String,
    pub interval: f64,
    #[serde(default)]
    pub paths: Vec<ThicknessPath>,
    #[serde(default)]
    pub labels: Vec<ContourLabel>,
}

/// `fields.contours` as the bridge sends it and the webview reads it.
/// Each segment is two `[lon, lat]` endpoints in the field frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct ContourLines {
    pub product: String,
    pub run_time: String,
    pub forecast_hour: u32,
    pub unit: String,
    pub interval: f64,
    pub segments: Vec<[[f64; 2]; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Vec<[f64; 2]>>,
    pub wind: Option<WindBarbGrid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<ContourLabel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub centers: Vec<PressureCenter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<ThicknessContours>,
}

impl ContourLines {
    pub fn validate(&self) -> Result<(), String> {
        check_text("product", &self.product, 1, 40)?;
        check_text("runTime", &self.run_time, 10, 40)?;
        check_text("unit", &self.unit, 0, 40)?;
        if let Some(wind) = &self.wind {
            wind.validate()?;
        }
        if !self.interval.is_finite() || self.interval <= 0.0 {
            return Err("contour interval is out of range".into());
        }
        if self.segments.len() > MAX_SEGMENTS {
            return Err("too many contour segments".into());
        }
        let mut remaining = MAX_PATH_POINTS;
        for path in &self.paths {
            if path.len() < 2 || path.len() > remaining {
                return Err("contour paths exceed the point budget or are incomplete".into());
            }
            remaining -= path.len();
        }
        for [lon, lat] in self
            .segments
            .iter()
            .flatten()
            .chain(self.paths.iter().flatten())
        {
            if !(-180.0..=180.0).contains(lon) || !(-90.0..=90.0).contains(lat) {
                return Err("contour point is off the globe".into());
            }
        }
        let label_limit = if self.unit == "hPa" {
            MAX_PRESSURE_LABELS
        } else {
            MAX_CONTOUR_LABELS
        };
        if self.labels.len() > label_limit {
            return Err("too many contour labels".into());
        }
        for label in &self.labels {
            let [lon, lat] = label.position;
            let multiple = label.value / self.interval;
            if !(-180.0..=180.0).contains(&lon)
                || !(-90.0..=90.0).contains(&lat)
                || !multiple.is_finite()
                || (multiple - multiple.round()).abs() > 1e-8
            {
                return Err("contour label is not a valid point and level".into());
            }
        }
        if self.centers.len() > MAX_CENTERS {
            return Err("too many pressure centers".into());
        }
        for center in &self.centers {
            if center.kind != "H" && center.kind != "L" {
                return Err("pressure center kind must be \"H\" or \"L\"".into());
            }
            if !(300..=1200).contains(&center.value) {
                return Err("pressure center value is out of range".into());
            }
            if !(-180.0..=180.0).contains(&center.lon) || !(-90.0..=90.0).contains(&center.lat) {
                return Err("pressure center is off the globe".into());
            }
        }
        if let Some(thickness) = &self.thickness {
            if !thickness.interval.is_finite() || thickness.interval <= 0.0 {
                return Err("thickness interval is out of range".into());
            }
            // The overlay shares the frame's geometry budgets: paths stay
            // complete and within the point budget, labels stay on level.
            let mut remaining = MAX_PATH_POINTS;
            for path in &thickness.paths {
                let multiple = path.value / thickness.interval;
                if !multiple.is_finite() || (multiple - multiple.round()).abs() > 1e-8 {
                    return Err("thickness path value is not a valid level".into());
                }
                if path.points.len() < 2 || path.points.len() > remaining {
                    return Err("thickness paths exceed the point budget or are incomplete".into());
                }
                for [lon, lat] in &path.points {
                    if !(-180.0..=180.0).contains(lon) || !(-90.0..=90.0).contains(lat) {
                        return Err("thickness point is off the globe".into());
                    }
                }
                remaining -= path.points.len();
            }
            if thickness.labels.len() > MAX_CONTOUR_LABELS {
                return Err("too many thickness labels".into());
            }
            for label in &thickness.labels {
                let [lon, lat] = label.position;
                let multiple = label.value / thickness.interval;
                if !(-180.0..=180.0).contains(&lon)
                    || !(-90.0..=90.0).contains(&lat)
                    || !multiple.is_finite()
                    || (multiple - multiple.round()).abs() > 1e-8
                {
                    return Err("thickness label is not a valid point and level".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "contours_tests.rs"]
mod tests;
