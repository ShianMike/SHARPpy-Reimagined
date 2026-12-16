//! Bounded ODIM 2.0–2.4 single-site reflectivity sweeps.

use crate::format_rfc3339_utc;
use crate::polar_radar::{Radial, Sweep};
use crate::radar_sites::RadarSite;
use hdf5_reader::{group::Group, ByteOrder, Datatype, Hdf5File, OpenOptions};
use time::{format_description::well_known::Rfc3339, Date, Month, OffsetDateTime, Time};

type AngleBounds = (Vec<f64>, Vec<f64>);

fn text(group: &Group, name: &str) -> Result<String, String> {
    group
        .attribute(name)
        .and_then(|a| a.read_string())
        .map_err(|e| e.to_string())
}

fn number(group: &Group, name: &str) -> Result<f64, String> {
    let value = group
        .attribute(name)
        .and_then(|a| a.read_as_f64())
        .map_err(|e| e.to_string())?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("ODIM {name} is not finite"))
    }
}

#[inline]
fn parse_2_digits(bytes: &[u8]) -> Option<u8> {
    let [d0, d1] = bytes else {
        return None;
    };
    if !d0.is_ascii_digit() || !d1.is_ascii_digit() {
        return None;
    }
    Some((d0 - b'0') * 10 + (d1 - b'0'))
}

#[inline]
fn parse_4_digits(bytes: &[u8]) -> Option<u16> {
    let [d0, d1, d2, d3] = bytes else {
        return None;
    };
    if !d0.is_ascii_digit() || !d1.is_ascii_digit() || !d2.is_ascii_digit() || !d3.is_ascii_digit()
    {
        return None;
    }
    Some(
        u16::from(d0 - b'0') * 1000
            + u16::from(d1 - b'0') * 100
            + u16::from(d2 - b'0') * 10
            + u16::from(d3 - b'0'),
    )
}

fn parse_odim_datetime(date: &str, clock: &str) -> Result<OffsetDateTime, String> {
    let db = date.as_bytes();
    let cb = clock.as_bytes();
    if db.len() != 8 || cb.len() != 6 {
        return Err("Invalid ODIM scan time".into());
    }
    let year = parse_4_digits(&db[0..4]).ok_or_else(|| "Invalid ODIM scan time".to_owned())? as i32;
    let month_num = parse_2_digits(&db[4..6]).ok_or_else(|| "Invalid ODIM scan time".to_owned())?;
    let day = parse_2_digits(&db[6..8]).ok_or_else(|| "Invalid ODIM scan time".to_owned())?;
    let hour = parse_2_digits(&cb[0..2]).ok_or_else(|| "Invalid ODIM scan time".to_owned())?;
    let minute = parse_2_digits(&cb[2..4]).ok_or_else(|| "Invalid ODIM scan time".to_owned())?;
    let second = parse_2_digits(&cb[4..6]).ok_or_else(|| "Invalid ODIM scan time".to_owned())?;
    if second == 60 {
        let stamp = format!(
            "{}-{}-{}T{}:{}:{}Z",
            &date[0..4],
            &date[4..6],
            &date[6..8],
            &clock[0..2],
            &clock[2..4],
            &clock[4..6]
        );
        return OffsetDateTime::parse(&stamp, &Rfc3339).map_err(|e| e.to_string());
    }
    let month = Month::try_from(month_num).map_err(|e| e.to_string())?;
    let date = Date::from_calendar_date(year, month, day).map_err(|e| e.to_string())?;
    let clock = Time::from_hms(hour, minute, second).map_err(|e| e.to_string())?;
    Ok(OffsetDateTime::new_utc(date, clock))
}

fn time(group: &Group, date_attr: &str, time_attr: &str) -> Result<OffsetDateTime, String> {
    let date = text(group, date_attr)?;
    let clock = text(group, time_attr)?;
    parse_odim_datetime(&date, &clock)
}

fn index(name: &str, prefix: &str) -> Option<usize> {
    let suffix = name.strip_prefix(prefix)?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    suffix
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=64).contains(n))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NumericKind {
    U8,
    I8,
    U16Le,
    U16Be,
    I16Le,
    I16Be,
    F32Le,
    F32Be,
    F64Le,
    F64Be,
}

impl NumericKind {
    #[inline]
    fn elem_size(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16Le | Self::U16Be | Self::I16Le | Self::I16Be => 2,
            Self::F32Le | Self::F32Be => 4,
            Self::F64Le | Self::F64Be => 8,
        }
    }
}

enum Samples<'a> {
    Bytes {
        codes: &'a [u8],
        levels: Box<[f32; 256]>,
    },
    Stream {
        raw: &'a [u8],
        kind: NumericKind,
    },
}

impl<'a> Samples<'a> {
    fn decode_ray(
        &self,
        row: usize,
        nbins: usize,
        calibrate: impl Fn(f64) -> Option<f32>,
    ) -> Result<Vec<f32>, &'static str> {
        match self {
            Self::Bytes { codes, levels } => {
                let start = row * nbins;
                Ok(codes[start..start + nbins]
                    .iter()
                    .map(|&byte| levels[usize::from(byte)])
                    .collect())
            }
            Self::Stream { raw, kind } => {
                let step = kind.elem_size();
                let start = row * nbins * step;
                let slice = &raw[start..start + nbins * step];
                let mut out = Vec::with_capacity(nbins);
                match *kind {
                    NumericKind::U8 => {
                        for &b in slice {
                            out.push(
                                calibrate(f64::from(b))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::I8 => {
                        for &b in slice {
                            out.push(
                                calibrate(f64::from(b as i8))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::U16Le => {
                        for &bytes in slice.as_chunks::<2>().0 {
                            out.push(
                                calibrate(f64::from(u16::from_le_bytes(bytes)))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::U16Be => {
                        for &bytes in slice.as_chunks::<2>().0 {
                            out.push(
                                calibrate(f64::from(u16::from_be_bytes(bytes)))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::I16Le => {
                        for &bytes in slice.as_chunks::<2>().0 {
                            out.push(
                                calibrate(f64::from(i16::from_le_bytes(bytes)))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::I16Be => {
                        for &bytes in slice.as_chunks::<2>().0 {
                            out.push(
                                calibrate(f64::from(i16::from_be_bytes(bytes)))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::F32Le => {
                        for &bytes in slice.as_chunks::<4>().0 {
                            out.push(
                                calibrate(f64::from(f32::from_le_bytes(bytes)))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::F32Be => {
                        for &bytes in slice.as_chunks::<4>().0 {
                            out.push(
                                calibrate(f64::from(f32::from_be_bytes(bytes)))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::F64Le => {
                        for &bytes in slice.as_chunks::<8>().0 {
                            out.push(
                                calibrate(f64::from_le_bytes(bytes))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                    NumericKind::F64Be => {
                        for &bytes in slice.as_chunks::<8>().0 {
                            out.push(
                                calibrate(f64::from_be_bytes(bytes))
                                    .ok_or("Unsupported ODIM reflectivity calibration")?,
                            );
                        }
                    }
                }
                Ok(out)
            }
        }
    }
}

fn read_samples<'a>(
    dtype: &Datatype,
    raw: &'a [u8],
    expected: usize,
    calibrate: impl Fn(f64) -> Option<f32>,
) -> Result<Samples<'a>, String> {
    let kind = match *dtype {
        Datatype::FixedPoint {
            size: 1, signed, ..
        } if raw.len() == expected => {
            let mut levels = [0.0_f32; 256];
            let mut all_valid = true;
            for byte in 0..=u8::MAX {
                let code = if signed {
                    f64::from(byte as i8)
                } else {
                    f64::from(byte)
                };
                if let Some(val) = calibrate(code) {
                    levels[usize::from(byte)] = val;
                } else {
                    all_valid = false;
                    break;
                }
            }
            if all_valid {
                return Ok(Samples::Bytes {
                    codes: raw,
                    levels: Box::new(levels),
                });
            }
            // Only codes present in the scan can cause a calibration error.
            // Keep per-ray validation order for partially valid tables.
            if signed {
                NumericKind::I8
            } else {
                NumericKind::U8
            }
        }
        Datatype::FixedPoint {
            size: 2,
            signed: false,
            byte_order,
        } if expected.checked_mul(2) == Some(raw.len()) => match byte_order {
            ByteOrder::LittleEndian => NumericKind::U16Le,
            ByteOrder::BigEndian => NumericKind::U16Be,
        },
        Datatype::FixedPoint {
            size: 2,
            signed: true,
            byte_order,
        } if expected.checked_mul(2) == Some(raw.len()) => match byte_order {
            ByteOrder::LittleEndian => NumericKind::I16Le,
            ByteOrder::BigEndian => NumericKind::I16Be,
        },
        Datatype::FloatingPoint {
            size: 4,
            byte_order,
        } if expected.checked_mul(4) == Some(raw.len()) => match byte_order {
            ByteOrder::LittleEndian => NumericKind::F32Le,
            ByteOrder::BigEndian => NumericKind::F32Be,
        },
        Datatype::FloatingPoint {
            size: 8,
            byte_order,
        } if expected.checked_mul(8) == Some(raw.len()) => match byte_order {
            ByteOrder::LittleEndian => NumericKind::F64Le,
            ByteOrder::BigEndian => NumericKind::F64Be,
        },
        _ => return Err("Unsupported ODIM reflectivity array".into()),
    };
    Ok(Samples::Stream { raw, kind })
}

pub(super) fn decode(
    bytes: &[u8],
    site: &RadarSite,
    target: OffsetDateTime,
    max_age: time::Duration,
) -> Result<Sweep, String> {
    if bytes.len() > super::MAX_ODIM_BYTES {
        return Err("ODIM file exceeds the byte limit".into());
    }
    let file = Hdf5File::from_bytes_with_options(
        bytes,
        OpenOptions {
            chunk_cache_bytes: 0,
            max_chunk_bytes: 8 * 1024 * 1024,
            max_read_bytes: 8 * 1024 * 1024,
            max_object_header_bytes: 2 * 1024 * 1024,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    let what = file.group("/what").map_err(|e| e.to_string())?;
    let object = text(&what, "object")?;
    let version = text(&what, "version")?;
    let rstart_scale = match version.as_str() {
        // ODIM 2.0 through 2.3 store rstart in kilometres; ODIM 2.4+ uses metres.
        "H5rad 2.0" | "H5rad 2.1" | "H5Rad 2.1" | "H5rad 2.2" | "H5rad 2.3" => 1000.0,
        "H5rad 2.4" | "H5rad 2.41" | "H5rad 2.42" => 1.0,
        _ => return Err("Unsupported ODIM object or version".into()),
    };
    if !matches!(object.as_str(), "PVOL" | "SCAN") {
        return Err("Unsupported ODIM object or version".into());
    }
    let nod = site
        .id
        .rsplit('-')
        .next()
        .ok_or("Invalid OPERA station id")?;
    let source = text(&what, "source")?;
    let mut has_nod = false;
    let mut nod_matches = false;
    let mut has_id = false;
    for part in source.split(',') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("NOD:") {
            has_nod = true;
            nod_matches |= value.eq_ignore_ascii_case(nod);
        } else if part.starts_with("WMO:") || part.starts_with("RAD:") || part.starts_with("WIGOS:")
        {
            has_id = true;
        }
    }
    if if has_nod { !nod_matches } else { !has_id } {
        return Err("ODIM source identifies another radar".into());
    }
    let where_ = file.group("/where").map_err(|e| e.to_string())?;
    if (number(&where_, "lat")? - site.lat).abs() > 0.02
        || (number(&where_, "lon")? - site.lon).abs() > 0.02
    {
        return Err("ODIM site coordinates differ from the catalogue".into());
    }
    let root = file.root_group().map_err(|e| e.to_string())?;
    let (groups, _) = root.member_names().map_err(|e| e.to_string())?;
    let mut candidates = Vec::new();
    for name in groups {
        if index(&name, "dataset").is_none() {
            continue;
        }
        let group = root.group(&name).map_err(|e| e.to_string())?;
        let geometry = group.group("where").map_err(|e| e.to_string())?;
        let angle = number(&geometry, "elangle")?;
        let what = group.group("what").map_err(|e| e.to_string())?;
        let start = time(&what, "startdate", "starttime")?;
        let end = time(&what, "enddate", "endtime")?;
        if !(0.0..=30.0).contains(&angle) || end < start || end > target || end < target - max_age {
            continue;
        }
        let (fields, _) = group.member_names().map_err(|e| e.to_string())?;
        for field in fields {
            if index(&field, "data").is_none() {
                continue;
            }
            let data_group = group.group(&field).map_err(|e| e.to_string())?;
            let calibration = data_group.group("what").map_err(|e| e.to_string())?;
            if text(&calibration, "quantity")? == "DBZH" {
                candidates.push((
                    angle,
                    end,
                    group.clone(),
                    geometry.clone(),
                    data_group,
                    calibration,
                ));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    let &(angle, end, ref group, ref geometry, ref data_group, ref calibration) =
        candidates.first().ok_or("No recent ODIM DBZH sweep")?;
    let nrays = number(geometry, "nrays")?;
    let nbins = number(geometry, "nbins")?;
    if nrays.fract() != 0.0
        || nbins.fract() != 0.0
        || !(1.0..=1440.0).contains(&nrays)
        || !(1.0..=4096.0).contains(&nbins)
    {
        return Err("Unsupported ODIM scan dimensions".into());
    }
    let (nrays, nbins) = (nrays as usize, nbins as usize);
    let spacing = number(geometry, "rscale")?;
    let first = number(geometry, "rstart")? * rstart_scale + spacing / 2.0;
    if spacing <= 0.0 || first < 0.0 || first + spacing * nbins as f64 > 500_000.0 {
        return Err("Unsupported ODIM range geometry".into());
    }
    let (gain, offset, nodata, undetect) = (
        number(calibration, "gain")?,
        number(calibration, "offset")?,
        number(calibration, "nodata")?,
        number(calibration, "undetect")?,
    );
    if gain <= 0.0 || !offset.is_finite() || !nodata.is_finite() || !undetect.is_finite() {
        return Err("Unsupported ODIM reflectivity calibration".into());
    }
    let data = data_group.dataset("data").map_err(|e| e.to_string())?;
    if data.shape() != [nrays as u64, nbins as u64] {
        return Err("Unsupported ODIM reflectivity array".into());
    }
    let pixels = data.read_raw_bytes().map_err(|e| e.to_string())?;
    let calibrate = |code: f64| {
        if !code.is_finite() || code == nodata || code == undetect {
            return Some(f32::NAN);
        }
        let value = (code * gain + offset) as f32;
        (-100.0..=120.0).contains(&value).then_some(value)
    };
    let samples = read_samples(data.dtype(), &pixels, nrays * nbins, calibrate)?;
    let how = group.group("how").ok();
    let root_how = (object == "SCAN")
        .then(|| file.group("/how").ok())
        .flatten();
    let attribute = |name: &str| {
        how.as_ref()
            .and_then(|g| g.attribute(name).ok())
            .or_else(|| root_how.as_ref().and_then(|g| g.attribute(name).ok()))
    };
    let read_pair = |start: &str, stop: &str| -> Result<Option<AngleBounds>, String> {
        match (attribute(start), attribute(stop)) {
            (Some(starts), Some(stops)) => {
                let starts = starts.read_1d::<f64>().map_err(|e| e.to_string())?;
                let stops = stops.read_1d::<f64>().map_err(|e| e.to_string())?;
                if starts.len() == 1 && stops.len() == 1 && nrays > 1 {
                    return Ok(None);
                }
                if starts.len() != nrays || stops.len() != nrays {
                    return Err("Invalid ODIM ray angle arrays".into());
                }
                Ok(Some((starts, stops)))
            }
            (None, None) => Ok(None),
            _ => Err("Incomplete ODIM ray angle arrays".into()),
        }
    };
    let mut angles = read_pair("startazA", "stopazA")?;
    if angles.is_none() {
        if let Some(attr) = attribute("azangles").or_else(|| attribute("azangels")) {
            let text = attr.read_string().map_err(|e| e.to_string())?;
            let pairs = text
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(|part| {
                    let (a, b) = part
                        .split_once(':')
                        .ok_or_else(|| "Invalid ODIM azimuth pair".to_owned())?;
                    Ok((
                        a.parse::<f64>().map_err(|e| e.to_string())?,
                        b.parse::<f64>().map_err(|e| e.to_string())?,
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            if pairs.len() != nrays {
                return Err("Invalid ODIM ray angle arrays".into());
            }
            angles = Some(pairs.into_iter().unzip());
        }
    }
    let elevation_bounds = read_pair("startelA", "stopelA")?;
    let elevations = attribute("elangles")
        .map(|a| a.read_1d::<f64>())
        .transpose()
        .map_err(|e| e.to_string())?;
    if elevations
        .as_ref()
        .is_some_and(|values| values.len() != nrays)
    {
        return Err("Invalid ODIM elevation array".into());
    }
    let offset_angle = attribute("astart")
        .map(|a| a.read_as_f64())
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or(0.0);
    let uniform_width = 360.0 / nrays as f64;
    if angles.is_none() && (!offset_angle.is_finite() || offset_angle.abs() > uniform_width / 2.0) {
        return Err("Invalid ODIM azimuth offset".into());
    }
    let mut radials = Vec::with_capacity(nrays);
    for row in 0..nrays {
        let (start, width) = match &angles {
            Some((starts, stops)) => (starts[row], (stops[row] - starts[row]).rem_euclid(360.0)),
            None => (offset_angle + row as f64 * uniform_width, uniform_width),
        };
        if elevation_bounds.as_ref().is_some_and(|(starts, stops)| {
            !starts[row].is_finite()
                || !stops[row].is_finite()
                || !(0.0..=30.0).contains(&starts[row])
                || !(0.0..=30.0).contains(&stops[row])
        }) {
            return Err("Invalid ODIM ray elevations".into());
        }
        let elevation = elevation_bounds.as_ref().map_or_else(
            || elevations.as_ref().map_or(angle, |values| values[row]),
            |(starts, stops)| (starts[row] + stops[row]) / 2.0,
        );
        if !start.is_finite()
            || !width.is_finite()
            || !(0.0..=5.0).contains(&width)
            || width == 0.0
            || !elevation.is_finite()
            || !(0.0..=30.0).contains(&elevation)
        {
            return Err("Invalid ODIM ray geometry".into());
        }
        let values = samples.decode_ray(row, nbins, calibrate)?;
        radials.push(Radial {
            azimuth: (start + width / 2.0).rem_euclid(360.0),
            width,
            elevation_angle: Some(elevation),
            first_gate_m: first,
            gate_spacing_m: spacing,
            values,
        });
    }
    if !radials.is_sorted_by(|a, b| a.azimuth.total_cmp(&b.azimuth).is_le()) {
        radials.sort_by(|a, b| a.azimuth.total_cmp(&b.azimuth));
    }
    let valid_time = if end.nanosecond() == 0 {
        format_rfc3339_utc(end)
    } else {
        end.format(&Rfc3339).map_err(|e| e.to_string())?
    };
    Ok(Sweep {
        site_id: site.id.clone(),
        valid_time,
        elevation_angle: angle,
        radials,
    })
}

#[cfg(test)]
mod sample_tests {
    use super::*;

    #[test]
    fn maps_all_byte_codes_with_the_declared_signedness() {
        let raw: Vec<_> = (0..=u8::MAX).collect();
        for signed in [false, true] {
            let dtype = Datatype::FixedPoint {
                size: 1,
                signed,
                byte_order: ByteOrder::BigEndian,
            };
            let calibrate = |code: f64| {
                Some(if code == 0. {
                    f32::NAN
                } else {
                    (code * 0.5 - 32.) as f32
                })
            };
            let Samples::Bytes { codes, levels } =
                read_samples(&dtype, &raw, 256, calibrate).unwrap()
            else {
                panic!("expected byte lookup")
            };
            assert!(std::ptr::eq(codes, raw.as_slice()));
            for &byte in codes {
                let code = if signed {
                    f64::from(byte as i8)
                } else {
                    f64::from(byte)
                };
                assert_eq!(
                    levels[usize::from(byte)].to_bits(),
                    calibrate(code).unwrap().to_bits()
                );
            }
            assert!(read_samples(&dtype, &raw, 255, calibrate).is_err());
        }
    }

    #[test]
    fn out_of_range_unused_codes_keep_per_ray_calibration() {
        let dtype = Datatype::FixedPoint {
            size: 1,
            signed: false,
            byte_order: ByteOrder::LittleEndian,
        };
        let calibrate = |code: f64| (code <= 120.).then_some(code as f32);
        let samples = read_samples(&dtype, &[3, 120], 2, calibrate).unwrap();
        assert!(matches!(
            samples,
            Samples::Stream {
                kind: NumericKind::U8,
                ..
            }
        ));
        assert_eq!(samples.decode_ray(0, 2, calibrate).unwrap(), [3., 120.]);
        let bad = read_samples(&dtype, &[3, 121], 2, calibrate).unwrap();
        assert_eq!(
            bad.decode_ray(0, 2, calibrate).unwrap_err(),
            "Unsupported ODIM reflectivity calibration"
        );
    }

    #[test]
    fn streams_multi_byte_integer_and_float_rays_and_validates_timestamps() {
        let calibrate = |code: f64| {
            if !code.is_finite() || code == 65535.0 || code == 0.0 {
                return Some(f32::NAN);
            }
            let val = (code * 0.1 - 32.0) as f32;
            (-100.0..=120.0).contains(&val).then_some(val)
        };
        // u16 LE & BE
        let u16_vals = [0_u16, 65535, 500, 1520];
        for order in [ByteOrder::LittleEndian, ByteOrder::BigEndian] {
            let mut raw = Vec::new();
            for v in u16_vals {
                raw.extend_from_slice(&match order {
                    ByteOrder::LittleEndian => v.to_le_bytes(),
                    ByteOrder::BigEndian => v.to_be_bytes(),
                });
            }
            let dtype = Datatype::FixedPoint {
                size: 2,
                signed: false,
                byte_order: order,
            };
            let samples = read_samples(&dtype, &raw, 4, calibrate).unwrap();
            let ray0 = samples.decode_ray(0, 2, calibrate).unwrap();
            let ray1 = samples.decode_ray(1, 2, calibrate).unwrap();
            assert!(ray0[0].is_nan() && ray0[1].is_nan());
            assert_eq!(ray1, [18.0, 120.0]);
            assert!(read_samples(&dtype, &raw[..6], 4, calibrate).is_err());
        }

        // i16, f32, f64
        let i16_raw: Vec<u8> = [-100_i16, 420]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect();
        let i16_samples = read_samples(
            &Datatype::FixedPoint {
                size: 2,
                signed: true,
                byte_order: ByteOrder::LittleEndian,
            },
            &i16_raw,
            2,
            calibrate,
        )
        .unwrap();
        assert_eq!(
            i16_samples.decode_ray(0, 2, calibrate).unwrap(),
            [-42.0, 10.0]
        );

        let f32_raw: Vec<u8> = [f32::NAN, 500.0_f32]
            .into_iter()
            .flat_map(f32::to_be_bytes)
            .collect();
        let f32_samples = read_samples(
            &Datatype::FloatingPoint {
                size: 4,
                byte_order: ByteOrder::BigEndian,
            },
            &f32_raw,
            2,
            calibrate,
        )
        .unwrap();
        let f32_out = f32_samples.decode_ray(0, 2, calibrate).unwrap();
        assert!(f32_out[0].is_nan() && f32_out[1] == 18.0);

        let f64_raw: Vec<u8> = [500.0_f64, 2000.0_f64]
            .into_iter()
            .flat_map(f64::to_le_bytes)
            .collect();
        let f64_samples = read_samples(
            &Datatype::FloatingPoint {
                size: 8,
                byte_order: ByteOrder::LittleEndian,
            },
            &f64_raw,
            2,
            calibrate,
        )
        .unwrap();
        assert!(f64_samples.decode_ray(0, 2, calibrate).is_err());

        assert!(parse_odim_datetime("20240229", "235959").is_ok());
        for (d, t) in [
            ("20260229", "120000"),
            ("20261301", "120000"),
            ("20261120", "235960"),
            ("20261120", "240000"),
            ("2026112a", "120000"),
        ] {
            assert!(parse_odim_datetime(d, t).is_err(), "{d} {t}");
        }
    }

    #[test]
    fn decodes_month_end_leap_second_odim_sweep_with_rfc3339_parity() {
        let base_start = OffsetDateTime::parse("2016-12-31T23:59:59Z", &Rfc3339).unwrap();
        let base_end = OffsetDateTime::parse("2016-12-31T23:59:60Z", &Rfc3339).unwrap();
        assert_eq!(
            parse_odim_datetime("20161231", "235959").unwrap(),
            base_start
        );
        assert_eq!(parse_odim_datetime("20161231", "235960").unwrap(), base_end);
        assert!(base_end > base_start);
        assert!(parse_odim_datetime("20261120", "235960").is_err());

        let mut bytes = include_bytes!("../../resources/opera_fianj_20261109_0345.h5").to_vec();
        let mut date_hits = 0usize;
        let mut pos = 0usize;
        while let Some(rel) = bytes[pos..].windows(8).position(|w| w == b"20261109") {
            let idx = pos + rel;
            bytes[idx..idx + 8].copy_from_slice(b"20161231");
            date_hits += 1;
            pos = idx + 8;
        }
        assert_eq!(date_hits, 3);
        let start_idx = bytes
            .windows(6)
            .position(|w| w == b"034504")
            .expect("starttime attribute");
        bytes[start_idx..start_idx + 6].copy_from_slice(b"235959");
        let end_idx = bytes
            .windows(6)
            .position(|w| w == b"034527")
            .expect("endtime attribute");
        bytes[end_idx..end_idx + 6].copy_from_slice(b"235960");

        let station = RadarSite {
            id: "0-246-0-fianj".into(),
            lat: 60.903870,
            lon: 27.108060,
            half_span_deg: 0.0,
            products: vec!["reflectivity".into()],
            name: None,
            country: None,
            wmo: None,
            provider: Some("OPERA".into()),
        };
        let target = OffsetDateTime::parse("2017-01-01T00:00:30Z", &Rfc3339).unwrap();
        let sweep = decode(&bytes, &station, target, time::Duration::minutes(10)).unwrap();
        let expected_valid_time = base_end.format(&Rfc3339).unwrap();
        assert_eq!(sweep.valid_time, expected_valid_time);
        assert_eq!(sweep.valid_time, "2016-12-31T23:59:59.999999999Z");

        let mut pos = 0usize;
        while let Some(rel) = bytes[pos..].windows(8).position(|w| w == b"20161231") {
            let idx = pos + rel;
            bytes[idx..idx + 8].copy_from_slice(b"20261120");
            pos = idx + 8;
        }
        let non_month_end_target = OffsetDateTime::parse("2026-11-21T00:00:30Z", &Rfc3339).unwrap();
        assert!(decode(
            &bytes,
            &station,
            non_month_end_target,
            time::Duration::minutes(10)
        )
        .is_err());
    }
}
