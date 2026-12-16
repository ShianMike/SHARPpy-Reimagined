//! Field-grid bridge DTOs and SHRF frame header types.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::dto::checks::check_text;
use crate::dto::map::bounds_ok;
use crate::dto::models::Bounds;

/// `fields.grid` as the bridge sends it: the header and the base64 cells.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldGridResult {
    pub product: String,
    pub run_time: String,
    pub forecast_hour: u32,
    pub valid_time: String,
    pub width: u32,
    pub height: u32,
    pub bounds: Bounds,
    pub units: String,
    pub scale: f64,
    pub offset: f64,
    pub nodata: u16,
    pub value_min: f64,
    pub value_max: f64,
    pub source_url: String,
    pub attribution: String,
    pub data_base64: String,
}

/// The JSON header of a field frame; the body is `width * height` uint16 LE cells,
/// row 0 at the north edge, `value = cell * scale + offset`, `nodata` for none.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldFrameHeader {
    pub kind: &'static str,
    pub product: String,
    pub run_time: String,
    pub forecast_hour: u32,
    pub valid_time: String,
    pub width: u32,
    pub height: u32,
    pub bounds: Bounds,
    pub units: String,
    pub scale: f64,
    pub offset: f64,
    pub nodata: u16,
    pub value_min: f64,
    pub value_max: f64,
    pub source_url: String,
    pub attribution: String,
}

/// Zero-copy borrowed view of `fields.grid` used to assemble SHRF frames without
/// allocating an intermediate multi-megabyte `data_base64` `String`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorrowedFieldGridResult<'a> {
    pub product: String,
    pub run_time: String,
    pub forecast_hour: u32,
    pub valid_time: String,
    pub width: u32,
    pub height: u32,
    pub bounds: Bounds,
    pub units: String,
    pub scale: f64,
    pub offset: f64,
    pub nodata: u16,
    pub value_min: f64,
    pub value_max: f64,
    pub source_url: String,
    pub attribution: String,
    #[serde(borrow)]
    pub data_base64: Cow<'a, str>,
}

fn validate_field_grid_metadata(
    product: &str,
    units: &str,
    (width, height): (u32, u32),
    [scale, offset, value_min, value_max]: [f64; 4],
    bounds: &Bounds,
) -> Result<(), String> {
    check_text("product", product, 1, 40)?;
    check_text("units", units, 0, 40)?;
    let cells = u64::from(width) * u64::from(height);
    let finite = [scale, offset, value_min, value_max]
        .iter()
        .all(|v| v.is_finite());
    if cells == 0 || cells > 8_000_000 || !finite || scale <= 0.0 {
        return Err("grid size, scale, or value range is out of range".into());
    }
    if bounds_ok(bounds) {
        Ok(())
    } else {
        Err("bounds are out of range".into())
    }
}

impl<'a> BorrowedFieldGridResult<'a> {
    pub fn validate(&self) -> Result<(), String> {
        validate_field_grid_metadata(
            &self.product,
            &self.units,
            (self.width, self.height),
            [self.scale, self.offset, self.value_min, self.value_max],
            &self.bounds,
        )
    }

    pub fn into_header_and_data(self) -> (FieldFrameHeader, Cow<'a, str>) {
        (
            FieldFrameHeader {
                kind: "field",
                product: self.product,
                run_time: self.run_time,
                forecast_hour: self.forecast_hour,
                valid_time: self.valid_time,
                width: self.width,
                height: self.height,
                bounds: self.bounds,
                units: self.units,
                scale: self.scale,
                offset: self.offset,
                nodata: self.nodata,
                value_min: self.value_min,
                value_max: self.value_max,
                source_url: self.source_url,
                attribution: self.attribution,
            },
            self.data_base64,
        )
    }
}

impl FieldGridResult {
    /// Checks the header; the body length is checked against it after decoding.
    pub fn validate(&self) -> Result<(), String> {
        validate_field_grid_metadata(
            &self.product,
            &self.units,
            (self.width, self.height),
            [self.scale, self.offset, self.value_min, self.value_max],
            &self.bounds,
        )
    }

    pub fn header(&self) -> FieldFrameHeader {
        FieldFrameHeader {
            kind: "field",
            product: self.product.clone(),
            run_time: self.run_time.clone(),
            forecast_hour: self.forecast_hour,
            valid_time: self.valid_time.clone(),
            width: self.width,
            height: self.height,
            bounds: self.bounds,
            units: self.units.clone(),
            scale: self.scale,
            offset: self.offset,
            nodata: self.nodata,
            value_min: self.value_min,
            value_max: self.value_max,
            source_url: self.source_url.clone(),
            attribution: self.attribution.clone(),
        }
    }
}
