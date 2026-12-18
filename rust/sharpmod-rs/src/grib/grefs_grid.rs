//! Read SPC GREFS probabilities by GRIB record address and forecast interval.

use super::*;
use crate::box_soundings::grid::Lambert;
use crate::map_raster::reproject;
use numpy::ndarray::{Array1, Array2};
use time::OffsetDateTime;

use std::sync::OnceLock;

const NX: usize = 185;
const NY: usize = 129;

fn all_grid_indexes() -> &'static [c_int] {
    static ALL_GRID_INDEXES: OnceLock<Box<[c_int]>> = OnceLock::new();
    ALL_GRID_INDEXES.get_or_init(|| {
        (0..(NX * NY) as c_int)
            .collect::<Vec<_>>()
            .into_boxed_slice()
    })
}

pub(crate) struct ProbabilityGrid {
    values: Array2<f32>,
    projection: Lambert,
    origin: (f64, f64),
    dx: f64,
    dy: f64,
}

impl ProbabilityGrid {
    pub(crate) fn reproject(self, bounds: (f64, f64, f64, f64)) -> Result<Array2<f32>, GribError> {
        // This smaller frame still oversamples SPC's roughly 40 km grid.
        let (width, height) = (720, 360);
        let (west, east, south, north) = bounds;
        // Each target column has one cone angle, and each row has one radius.
        let angles: Vec<_> = (0..width)
            .map(|column| {
                let longitude = west + (column as f64 + 0.5) * (east - west) / width as f64;
                self.projection.longitude_sin_cos(longitude)
            })
            .collect();
        let mut x = Vec::with_capacity(width * height);
        let mut y = Vec::with_capacity(width * height);
        for row in 0..height {
            let latitude = north - (row as f64 + 0.5) * (north - south) / height as f64;
            let rho = self.projection.projected_radius(latitude);
            for &(sin, cos) in &angles {
                x.push((rho * sin - self.origin.0) / self.dx);
                y.push((-rho * cos - self.origin.1) / self.dy);
            }
        }
        reproject::regional(
            self.values.view(),
            Array1::from_vec(x).view(),
            Array1::from_vec(y).view(),
            (width, height),
        )
        .map_err(GribError::new)
    }
}

fn complete_grib2_message(slice: &[u8]) -> Option<&[u8]> {
    if slice.len() < 20 || !slice.starts_with(b"GRIB") || slice[7] != 2 {
        return None;
    }
    let msg_len = usize::try_from(u64::from_be_bytes(slice[8..16].try_into().ok()?)).ok()?;
    if msg_len < 20 || msg_len > slice.len() {
        return None;
    }
    let msg = &slice[..msg_len];
    msg.ends_with(b"7777").then_some(msg)
}

fn section4_min_len(sec: &[u8], template: u16) -> Option<usize> {
    let nv_bytes = usize::from(u16::from_be_bytes([sec[5], sec[6]])).saturating_mul(4);
    let base_len = match template {
        0 => 34,
        1 => 37,
        2 => 36,
        5 => 47,
        8 => {
            if sec.len() < 42 || sec[41] == 0 {
                return None;
            }
            46_usize.saturating_add(usize::from(sec[41]).saturating_mul(12))
        }
        9 => {
            if sec.len() < 55 || sec[54] == 0 {
                return None;
            }
            59_usize.saturating_add(usize::from(sec[54]).saturating_mul(12))
        }
        11 => {
            if sec.len() < 45 || sec[44] == 0 {
                return None;
            }
            49_usize.saturating_add(usize::from(sec[44]).saturating_mul(12))
        }
        12 => {
            if sec.len() < 44 || sec[43] == 0 {
                return None;
            }
            48_usize.saturating_add(usize::from(sec[43]).saturating_mul(12))
        }
        _ => return None,
    };
    Some(base_len.saturating_add(nv_bytes))
}

/// Conservative GRIB2 Section 4 `parameterNumber` prefilter: returns `true` only when WMO
/// GRIB2 section sequencing and template-specific minimum section lengths are valid, at least
/// one Section 4 appears with a validated template, Section 6 bitmap indicator is valid
/// (`0 | 254 | 255`), and no Section 4 has `parameterNumber == target_number`.
fn grefs_message_lacks_parameter(message: &[u8], target_number: i32) -> bool {
    if !(0..=254).contains(&target_number)
        || message.len() < 20
        || !message.starts_with(b"GRIB")
        || message[7] != 2
    {
        return false;
    }
    let Ok(msg_len) = usize::try_from(u64::from_be_bytes(
        message[8..16].try_into().unwrap_or([0; 8]),
    )) else {
        return false;
    };
    if msg_len != message.len() || !message.ends_with(b"7777") {
        return false;
    }
    let end = message.len() - 4;
    let mut pos = 16_usize;
    let mut saw_sec4 = false;
    let mut prev_sec = 0_u8;
    while pos < end {
        if pos + 5 > end || &message[pos..pos + 4] == b"7777" {
            return false;
        }
        let sec_len = u32::from_be_bytes([
            message[pos],
            message[pos + 1],
            message[pos + 2],
            message[pos + 3],
        ]) as usize;
        let sec_num = message[pos + 4];
        let Some(next) = pos.checked_add(sec_len) else {
            return false;
        };
        if next > end {
            return false;
        }
        match (prev_sec, sec_num) {
            (0, 1) if sec_len >= 21 => {}
            (1 | 7, 2) if sec_len >= 5 => {}
            (1 | 2 | 7, 3) if sec_len >= 14 => {
                let grid_template = u16::from_be_bytes([message[pos + 12], message[pos + 13]]);
                let min_len = match grid_template {
                    0 | 10 | 40 => 72,
                    20 => 65,
                    30 => 81,
                    _ => return false,
                };
                if sec_len < min_len {
                    return false;
                }
            }
            (3 | 7, 4) if sec_len >= 11 => {
                let template = u16::from_be_bytes([message[pos + 7], message[pos + 8]]);
                let Some(min_len) = section4_min_len(&message[pos..next], template) else {
                    return false;
                };
                if sec_len < min_len || i32::from(message[pos + 10]) == target_number {
                    return false;
                }
                saw_sec4 = true;
            }
            (4, 5) if sec_len >= 11 => {
                let repr_template = u16::from_be_bytes([message[pos + 9], message[pos + 10]]);
                let min_len = match repr_template {
                    0 | 41 => 21,
                    2 => 47,
                    3 => 49,
                    40 => 23,
                    42 => 25,
                    50 => 24,
                    _ => return false,
                };
                if sec_len < min_len {
                    return false;
                }
            }
            (5, 6) if sec_len >= 6 && matches!(message[pos + 5], 0 | 254 | 255) => {}
            (6, 7) if sec_len >= 5 => {}
            _ => return false,
        }
        prev_sec = sec_num;
        pos = next;
    }
    pos == end && prev_sec == 7 && saw_sec4
}

struct GrefsQuery {
    date: c_long,
    data_time: c_long,
    start: c_long,
    hour: c_long,
    number: c_long,
}

fn decode_matching_handle(
    api: &EccodesApi,
    raw: *const c_void,
    query: &GrefsQuery,
    raw_values: &mut Vec<f64>,
) -> Result<Option<ProbabilityGrid>, GribError> {
    if api.get_long_value(raw, b"parameterNumber\0")? != query.number {
        return Ok(None);
    }
    for (key, expected) in [
        (b"centre\0".as_slice(), 7),
        (b"discipline\0", 0),
        (b"parameterCategory\0", 19),
        (b"productDefinitionTemplateNumber\0", 9),
        (b"typeOfFirstFixedSurface\0", 1),
        (b"dataDate\0", query.date),
        (b"dataTime\0", query.data_time),
        (b"stepUnits\0", 1),
        (b"startStep\0", query.start),
        (b"endStep\0", query.hour),
        (b"Nx\0", NX as c_long),
        (b"Ny\0", NY as c_long),
        (NUMBER_OF_POINTS_KEY, (NX * NY) as c_long),
        (b"iScansNegatively\0", 0),
        (b"jScansPositively\0", 1),
        (b"jPointsAreConsecutive\0", 0),
        (b"alternativeRowScanning\0", 0),
    ] {
        if api.get_long_value(raw, key)? != expected {
            return Err(GribError::new(format!(
                "GREFS record does not match the requested grid or period ({})",
                String::from_utf8_lossy(&key[..key.len() - 1])
            )));
        }
    }
    if api.get_string_value(raw, b"gridType\0")? != "lambert" {
        return Err(GribError::new("GREFS grid is not Lambert conformal"));
    }
    let radius = api
        .get_optional_double(raw, b"radius\0")
        .or_else(|| api.get_optional_double(raw, b"radiusInMetres\0"))
        .ok_or_else(|| GribError::new("GREFS grid did not declare an Earth radius"))?;
    let projection = Lambert::new(
        api.get_double_value(raw, b"LoVInDegrees\0")?,
        api.get_double_value(raw, b"Latin1InDegrees\0")?,
        api.get_double_value(raw, b"Latin2InDegrees\0")?,
        radius,
    )
    .map_err(|error| GribError::new(error.to_string()))?;
    let origin = projection.project(
        api.get_double_value(raw, FIRST_LONGITUDE_KEY)?,
        api.get_double_value(raw, FIRST_LATITUDE_KEY)?,
    );
    let dx = api.get_double_value(raw, b"DxInMetres\0")?;
    let dy = api.get_double_value(raw, b"DyInMetres\0")?;
    if ![origin.0, origin.1, dx, dy].into_iter().all(f64::is_finite) || dx <= 0.0 || dy <= 0.0 {
        return Err(GribError::new("GREFS grid origin or spacing is invalid"));
    }
    let missing = (api.get_long_value(raw, b"bitmapPresent\0")? != 0)
        .then(|| api.get_double_value(raw, MISSING_VALUE_KEY))
        .transpose()?;
    api.get_elements_into(raw, all_grid_indexes(), raw_values)?;
    if raw_values.len() != NX * NY {
        return Err(GribError::new(
            "GREFS grid value count does not match its mesh",
        ));
    }
    let values = raw_values
        .iter()
        .copied()
        .map(|value| {
            if (0.0..=100.0).contains(&value) && Some(value) != missing {
                value as f32
            } else {
                f32::NAN
            }
        })
        .collect();
    let values = Array2::from_shape_vec((NY, NX), values)
        .expect("value count matches the validated GREFS grid");
    Ok(Some(ProbabilityGrid {
        values,
        projection,
        origin,
        dx,
        dy,
    }))
}

pub(crate) fn decode(
    library: &Path,
    payload: &[u8],
    run: OffsetDateTime,
    hour: u16,
    duration: u16,
    number: i32,
) -> Result<ProbabilityGrid, GribError> {
    let start = hour
        .checked_sub(duration)
        .ok_or_else(|| GribError::new("incomplete GREFS interval"))?;
    let _lock = ECCODES_CALL_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let api = EccodesApi::cached(library)?;
    let _multi = api.enable_multi_support();
    let date = run.year() * 10_000 + i32::from(u8::from(run.month())) * 100 + i32::from(run.day());
    let query = GrefsQuery {
        date: date as c_long,
        data_time: c_long::from(run.hour()) * 100,
        start: c_long::from(start),
        hour: c_long::from(hour),
        number: number as c_long,
    };
    let mut raw_values = Vec::new();
    let mut offset = 0;
    while offset < payload.len() {
        let slice = if let Some(msg) = complete_grib2_message(&payload[offset..]) {
            offset += msg.len();
            if grefs_message_lacks_parameter(msg, number) {
                continue;
            }
            msg
        } else {
            let rest = &payload[offset..];
            offset = payload.len();
            rest
        };
        let mut cursor = slice.as_ptr().cast_mut().cast::<c_void>();
        let mut remaining = slice.len();
        while let Some(handle) = api.next_multi_handle(slice, &mut cursor, &mut remaining)? {
            if let Some(grid) =
                decode_matching_handle(api, handle.as_ptr(), &query, &mut raw_values)?
            {
                return Ok(grid);
            }
        }
    }
    Err(GribError::new(
        "requested probability record is absent from GREFS file",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_matches_individually_projected_pixel_centres() {
        let projection = Lambert::new(-95., 25., 25., 6_371_229.).unwrap();
        let origin = projection.project(-133.459, 12.19);
        let grid = ProbabilityGrid {
            values: Array2::from_shape_fn((NY, NX), |(y, x)| ((x + 5 * y) % 101) as f32),
            projection,
            origin,
            dx: 40635.,
            dy: 40635.,
        };
        let points = [(0, 0), (61, 103), (180, 360), (315, 613), (359, 719)];
        let (x, y): (Vec<_>, Vec<_>) = points
            .iter()
            .map(|&(row, col)| {
                let lon = -130. + (col as f64 + 0.5) * 65. / 720.;
                let lat = 55. - (row as f64 + 0.5) * 33. / 360.;
                let (gx, gy) = projection.project(lon, lat);
                ((gx - origin.0) / grid.dx, (gy - origin.1) / grid.dy)
            })
            .unzip();
        let expected = reproject::regional(
            grid.values.view(),
            Array1::from_vec(x).view(),
            Array1::from_vec(y).view(),
            (points.len(), 1),
        )
        .unwrap();
        let frame = grid.reproject((-130., -65., 22., 55.)).unwrap();
        assert_eq!(frame.dim(), (360, 720));
        assert!(frame[[180, 360]].is_finite());
        for ((row, col), &value) in points.into_iter().zip(&expected) {
            assert_eq!(frame[[row, col]].to_bits(), value.to_bits());
        }
    }

    fn build_grib2_with_sections(sections: &[(u8, &[u8])]) -> Vec<u8> {
        let mut msg = Vec::new();
        msg.extend_from_slice(b"GRIB");
        msg.extend_from_slice(&[0, 0, 0, 2]);
        msg.extend_from_slice(&0_u64.to_be_bytes());
        for &(sec_num, payload) in sections {
            let len = (5 + payload.len()) as u32;
            msg.extend_from_slice(&len.to_be_bytes());
            msg.push(sec_num);
            msg.extend_from_slice(payload);
        }
        msg.extend_from_slice(b"7777");
        let total = msg.len() as u64;
        msg[8..16].copy_from_slice(&total.to_be_bytes());
        msg
    }

    fn build_grib2_with_sec4s(sec4s: &[Vec<u8>]) -> Vec<u8> {
        let mut sections: Vec<(u8, &[u8])> = vec![(1, &[0; 16]), (3, &[0; 67])];
        for s4 in sec4s {
            sections.push((4, &s4[5..]));
            sections.push((5, &[0; 16]));
            sections.push((6, &[255]));
            sections.push((7, &[0; 4]));
        }
        build_grib2_with_sections(&sections)
    }

    #[test]
    fn grefs_prefilter_enforces_strict_wmo_sections_and_multifield_safety() {
        let sec4 = |template: u16, param: u8, len: usize, time_ranges: u8| {
            let mut s = vec![0_u8; len];
            s[4] = 4;
            let t = template.to_be_bytes();
            s[7] = t[0];
            s[8] = t[1];
            s[9] = 19;
            s[10] = param;
            if template == 9 && len > 54 {
                s[54] = time_ranges;
            }
            s
        };
        let non_match = build_grib2_with_sec4s(&[sec4(9, 2, 71, 1)]);
        assert!(grefs_message_lacks_parameter(&non_match, 3));
        assert!(!grefs_message_lacks_parameter(&non_match, 2));

        let multi_match = build_grib2_with_sec4s(&[sec4(9, 2, 71, 1), sec4(9, 3, 71, 1)]);
        assert!(!grefs_message_lacks_parameter(&multi_match, 3));
        assert!(grefs_message_lacks_parameter(&multi_match, 4));

        // Multi-time-range Section 4 template 9 (n=2 requires 83 bytes).
        let multi_range = build_grib2_with_sec4s(&[sec4(9, 2, 83, 2)]);
        assert!(grefs_message_lacks_parameter(&multi_range, 3));
        let trunc_multi_range = build_grib2_with_sec4s(&[sec4(9, 2, 71, 2)]);
        assert!(!grefs_message_lacks_parameter(&trunc_multi_range, 3));

        // Out-of-range target_number (-1, 255) conservatively bypasses prefilter.
        assert!(!grefs_message_lacks_parameter(&non_match, -1));
        assert!(!grefs_message_lacks_parameter(&non_match, 255));

        let unknown_tpl = build_grib2_with_sec4s(&[sec4(99, 2, 71, 1)]);
        assert!(!grefs_message_lacks_parameter(&unknown_tpl, 3));

        // Malformed transitions: 1 -> 4 -> 7 (missing Sections 3, 5, 6).
        let s4 = sec4(9, 2, 71, 1);
        let skip_sec = build_grib2_with_sections(&[(1, &[0; 16]), (4, &s4[5..]), (7, &[0; 4])]);
        assert!(!grefs_message_lacks_parameter(&skip_sec, 3));

        // Truncated Section 1 (< 21 bytes).
        let trunc_s1 = build_grib2_with_sections(&[
            (1, &[0; 15]),
            (3, &[0; 67]),
            (4, &s4[5..]),
            (5, &[0; 16]),
            (6, &[255]),
            (7, &[0; 4]),
        ]);
        assert!(!grefs_message_lacks_parameter(&trunc_s1, 3));

        // Truncated Section 3 template 0 (71 bytes < 72 required).
        let trunc_s3 = build_grib2_with_sections(&[
            (1, &[0; 16]),
            (3, &[0; 66]),
            (4, &s4[5..]),
            (5, &[0; 16]),
            (6, &[255]),
            (7, &[0; 4]),
        ]);
        assert!(!grefs_message_lacks_parameter(&trunc_s3, 3));

        // Truncated Section 4 template 9 (e.g. 11, 34, 70 bytes, or n=0).
        for (len, time_ranges) in [(11, 0), (34, 0), (70, 1), (71, 0)] {
            let trunc_s4 = build_grib2_with_sec4s(&[sec4(9, 2, len, time_ranges)]);
            assert!(!grefs_message_lacks_parameter(&trunc_s4, 3));
        }

        // Truncated Section 5 (< 11 bytes, 20 bytes < 21 for template 0, or template 2 with 21 bytes).
        for s5_payload in [&[0_u8; 5][..], &[0_u8; 15][..]] {
            let trunc_s5 = build_grib2_with_sections(&[
                (1, &[0; 16]),
                (3, &[0; 67]),
                (4, &s4[5..]),
                (5, s5_payload),
                (6, &[255]),
                (7, &[0; 4]),
            ]);
            assert!(!grefs_message_lacks_parameter(&trunc_s5, 3));
        }
        let mut s5_tpl2_short = [0_u8; 16];
        s5_tpl2_short[5] = 2; // template 2 requires 47 bytes
        let trunc_s5_tpl2 = build_grib2_with_sections(&[
            (1, &[0; 16]),
            (3, &[0; 67]),
            (4, &s4[5..]),
            (5, &s5_tpl2_short),
            (6, &[255]),
            (7, &[0; 4]),
        ]);
        assert!(!grefs_message_lacks_parameter(&trunc_s5_tpl2, 3));

        // Reserved Section 6 bitmap indicator (12).
        let bad_s6 = build_grib2_with_sections(&[
            (1, &[0; 16]),
            (3, &[0; 67]),
            (4, &s4[5..]),
            (5, &[0; 16]),
            (6, &[12]),
            (7, &[0; 4]),
        ]);
        assert!(!grefs_message_lacks_parameter(&bad_s6, 3));

        let mut corrupt = non_match.clone();
        let last = corrupt.len() - 1;
        corrupt[last] = b'0';
        assert!(!grefs_message_lacks_parameter(&corrupt, 3));
        assert!(!grefs_message_lacks_parameter(&non_match[..24], 3));
        assert_eq!(all_grid_indexes().len(), NX * NY);
    }
}
