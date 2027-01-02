//! Decode only the requested fields from an hourly NSSL MPAS GRIB2 member.

use super::*;
use numpy::ndarray::Array2;

const WIDTH: usize = 1799;
const HEIGHT: usize = 1059;
const POINTS: usize = WIDTH * HEIGHT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Surface(u8, i32);

const SFC: Surface = Surface(1, 0);
const SEA_LEVEL: Surface = Surface(101, 0);
const ATMOSPHERE: Surface = Surface(10, 0);
const AGL_2M: Surface = Surface(103, 2);
const AGL_10M: Surface = Surface(103, 10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Period {
    Instant,
    RunTotal,
    HourMaximum,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Record {
    category: u8,
    number: u8,
    first: Surface,
    second: Option<Surface>,
    period: Period,
    pub(crate) minimum_hour: u32,
}

fn instant(category: u8, number: u8, first: Surface, minimum_hour: u32) -> Record {
    Record {
        category,
        number,
        first,
        second: None,
        period: Period::Instant,
        minimum_hour,
    }
}

fn layer(mut record: Record, second: Surface) -> Record {
    record.second = Some(second);
    record
}

pub(crate) fn record(name: &str) -> Option<Record> {
    let surface = match name {
        "mslp" => instant(3, 1, SEA_LEVEL, 0),
        "pres" => instant(3, 0, SFC, 1),
        "tmp2m" => instant(0, 0, AGL_2M, 1),
        "dpt2m" => instant(0, 6, AGL_2M, 1),
        "u10" => instant(2, 2, AGL_10M, 1),
        "v10" => instant(2, 3, AGL_10M, 1),
        "gust" => instant(2, 22, SFC, 1),
        "pwat" => instant(1, 3, ATMOSPHERE, 1),
        "snod" => instant(1, 11, SFC, 1),
        "crain" => instant(1, 33, SFC, 1),
        "cfrzr" => instant(1, 34, SFC, 1),
        "cicep" => instant(1, 35, SFC, 1),
        "csnow" => instant(1, 36, SFC, 1),
        "prate" => instant(1, 7, SFC, 1),
        "apcp" => Record {
            period: Period::RunTotal,
            ..instant(1, 8, SFC, 1)
        },
        "refc" => instant(16, 196, ATMOSPHERE, 1),
        "refd1km" => instant(16, 195, Surface(103, 1000), 1),
        "sbcape" => instant(7, 6, SFC, 1),
        "sbcin" => instant(7, 7, SFC, 1),
        "mlcape" => layer(instant(7, 6, Surface(108, 18_000), 1), Surface(108, 0)),
        "mlcin" => layer(instant(7, 7, Surface(108, 18_000), 1), Surface(108, 0)),
        "mucape" => layer(instant(7, 6, Surface(108, 25_500), 1), Surface(108, 0)),
        "lcl" => instant(3, 5, Surface(5, 0), 1),
        "srh01" => layer(instant(7, 8, Surface(103, 1000), 1), Surface(103, 0)),
        "srh03" => layer(instant(7, 8, Surface(103, 3000), 1), Surface(103, 0)),
        "ushr01" => layer(instant(2, 15, Surface(103, 0), 1), Surface(103, 1000)),
        "vshr01" => layer(instant(2, 16, Surface(103, 0), 1), Surface(103, 1000)),
        "ushr06" => layer(instant(2, 15, Surface(103, 0), 1), Surface(103, 6000)),
        "vshr06" => layer(instant(2, 16, Surface(103, 0), 1), Surface(103, 6000)),
        "uh03" | "uh25" => {
            let (top, bottom) = if name == "uh03" {
                (3000, 0)
            } else {
                (5000, 2000)
            };
            Record {
                period: Period::HourMaximum,
                ..layer(instant(7, 199, Surface(103, top), 1), Surface(103, bottom))
            }
        }
        _ => {
            let (quantity, pressure) = name.split_at_checked(3)?;
            let (category, number) = match quantity {
                "hgt" => (3, 5),
                "tmp" => (0, 0),
                _ => return pressure_wind_record(name),
            };
            let pressure: i32 = pressure.parse().ok()?;
            if !matches!(pressure, 500 | 700 | 850 | 1000) {
                return None;
            }
            instant(category, number, Surface(100, pressure * 100), 0)
        }
    };
    Some(surface)
}

fn pressure_wind_record(name: &str) -> Option<Record> {
    let (component, pressure) = name.split_at_checked(4)?;
    let pressure: i32 = pressure.parse().ok()?;
    if !matches!(pressure, 500 | 700 | 850) {
        return None;
    }
    let number = match component {
        "ugrd" => 2,
        "vgrd" => 3,
        _ => return None,
    };
    Some(instant(2, number, Surface(100, pressure * 100), 0))
}

type GetDoubleArray =
    unsafe extern "C" fn(*const c_void, *const c_char, *mut f64, *mut usize) -> c_int;

fn cached_get_double_array(api: &'static EccodesApi) -> Result<GetDoubleArray, GribError> {
    static SYMBOL: std::sync::OnceLock<GetDoubleArray> = std::sync::OnceLock::new();
    if let Some(&func) = SYMBOL.get() {
        return Ok(func);
    }
    // SAFETY: the retained static library exports this documented ecCodes function.
    let func: GetDoubleArray = unsafe { load_symbol(&api._library, b"codes_get_double_array\0")? };
    let _ = SYMBOL.set(func);
    Ok(func)
}

/// Fast WMO GRIB2 section-header pre-filter. Returns `false` only when every section `1..=7`
/// is structurally well-formed and no Section 4 in `message` can match any unfulfilled request.
/// Any structural anomaly returns `true` so ecCodes produces its exact error message.
pub(crate) fn message_may_match_requests(
    message: &[u8],
    records: &[(String, Record)],
    done: &[bool],
) -> bool {
    if message.len() < 20 {
        return true;
    }
    let mut sections = &message[16..message.len() - 4];
    let mut prev_section = 0_u8;
    let mut seen_section_3 = false;
    let mut could_match = false;
    while !sections.is_empty() {
        if sections.len() < 5 {
            return true;
        }
        let length =
            u32::from_be_bytes([sections[0], sections[1], sections[2], sections[3]]) as usize;
        let number = sections[4];
        let min_len = match number {
            1 => 21,
            2 => 5,
            3 => 14,
            4 => 9,
            5 => 11,
            6 => 6,
            7 => 5,
            _ => return true,
        };
        if length < min_len || length > sections.len() {
            return true;
        }
        let valid_order = match prev_section {
            0 => number == 1,
            1 => matches!(number, 2 | 3),
            2 => number == 3 || (number == 4 && seen_section_3),
            3 => number == 4,
            4 => number == 5,
            5 => number == 6,
            6 => number == 7,
            7 => matches!(number, 2..=4),
            _ => false,
        };
        if !valid_order {
            return true;
        }
        if number == 3 {
            seen_section_3 = true;
        }
        let (section, rest) = sections.split_at(length);
        if number == 4 {
            let template = u16::from_be_bytes([section[7], section[8]]);
            if matches!(template, 0 | 8) {
                let min_pds = if template == 8 { 58 } else { 34 };
                if section.len() < min_pds {
                    return true;
                }
                if !could_match {
                    let category = section[9];
                    let param = match (category, section[10]) {
                        (16, 4) => 195,
                        (16, 5) => 196,
                        (_, n) => n,
                    };
                    let first_kind = if section[22] == 200 { 10 } else { section[22] };
                    let second_kind = match section[28] {
                        255 => None,
                        200 => Some(10),
                        kind => Some(kind),
                    };
                    could_match = records.iter().enumerate().any(|(idx, (_, req))| {
                        if done[idx] || req.category != category || req.number != param {
                            return false;
                        }
                        let period_ok = if template == 0 {
                            req.period == Period::Instant
                        } else {
                            matches!(req.period, Period::RunTotal | Period::HourMaximum)
                        };
                        let surface_ok = (req.first.0 == first_kind
                            && req.second.map(|s| s.0) == second_kind)
                            || (second_kind == Some(req.first.0)
                                && req.second.map(|s| s.0) == Some(first_kind));
                        period_ok && surface_ok
                    });
                }
            } else {
                return true;
            }
        }
        prev_section = number;
        sections = rest;
    }
    if prev_section != 7 {
        return true;
    }
    could_match
}

pub(crate) fn decode(
    library: &Path,
    payload: &[u8],
    records: &[(String, Record)],
    hour: u32,
    stopped: &impl Fn() -> Result<bool, String>,
) -> Result<HashMap<String, Array2<f32>>, sharpmod_weather::model_http::Error> {
    use sharpmod_weather::model_http::Error;
    let malformed = |error: GribError| Error::Invalid(format!("NSSL MPAS GRIB2: {error}"));
    let boundaries = scan_message_boundaries(payload).map_err(malformed)?;
    let api = EccodesApi::cached(library).map_err(malformed)?;
    let get_array = cached_get_double_array(api).map_err(malformed)?;
    let mut fields = HashMap::with_capacity(records.len());
    let mut done = vec![false; records.len()];
    let mut values = Vec::new();
    for boundary in boundaries {
        if stopped().map_err(Error::Invalid)? {
            return Err(Error::Cancelled);
        }
        let message = &payload[boundary.offset..boundary.offset + boundary.length];
        if boundary.edition != 2 || message[6] != 0 {
            continue;
        }
        if !records.is_empty() && !message_may_match_requests(message, records, &done) {
            continue;
        }
        let _lock = ECCODES_CALL_LOCK
            .lock()
            .map_err(|_| Error::Invalid("ecCodes call lock was poisoned".into()))?;
        let _multi = api.enable_multi_support();
        let mut cursor = message.as_ptr().cast_mut().cast::<c_void>();
        let mut remaining = message.len();
        while let Some(handle) = api
            .next_multi_handle(message, &mut cursor, &mut remaining)
            .map_err(malformed)?
        {
            let raw = handle.as_ptr();
            let Some(address) = address_for_requests(api, raw, hour, records, &done) else {
                continue;
            };
            let mut unpacked: Option<Array2<f32>> = None;
            for (idx, (target_name, request)) in records.iter().enumerate() {
                if done[idx] || !address.matches(*request) {
                    continue;
                }
                let needed_again = || {
                    records[idx + 1..].iter().zip(&done[idx + 1..]).any(
                        |((later_name, later_req), &later_done)| {
                            !later_done && later_name != target_name && address.matches(*later_req)
                        },
                    )
                };
                let array = if let Some(existing) = unpacked.take() {
                    if needed_again() {
                        unpacked = Some(existing.clone());
                    }
                    existing
                } else {
                    validate_grid(api, raw).map_err(malformed)?;
                    // Complex packing can encode missing grid points without a bitmap.
                    let missing = api.get_optional_double(raw, MISSING_VALUE_KEY);
                    if values.is_empty() {
                        values.resize(POINTS, 0.0);
                    }
                    let mut length = values.len();
                    // SAFETY: the output buffer is writable for exactly `length` f64 values.
                    let code = unsafe {
                        get_array(
                            raw,
                            VALUES_KEY.as_ptr().cast(),
                            values.as_mut_ptr(),
                            &mut length,
                        )
                    };
                    api.check(code, "read NSSL MPAS values")
                        .map_err(malformed)?;
                    if length != POINTS {
                        return Err(Error::Invalid("NSSL MPAS grid length changed".into()));
                    }
                    let converted: Vec<f32> = values
                        .iter()
                        .map(|value| {
                            if !value.is_finite() || Some(*value) == missing {
                                f32::NAN
                            } else {
                                *value as f32
                            }
                        })
                        .collect();
                    let decoded = Array2::from_shape_vec((HEIGHT, WIDTH), converted)
                        .expect("the decoded NSSL grid has the validated shape");
                    if needed_again() {
                        unpacked = Some(decoded.clone());
                    }
                    decoded
                };
                for (other_idx, (other_name, _)) in records.iter().enumerate() {
                    if other_name == target_name {
                        done[other_idx] = true;
                    }
                }
                fields.insert(target_name.clone(), array);
            }
        }
        if fields.len() == records.len() {
            return Ok(fields);
        }
    }
    Ok(fields)
}

impl Record {
    fn matches(self, other: Self) -> bool {
        self.category == other.category
            && self.number == other.number
            && self.period == other.period
            && ((self.first == other.first && self.second == other.second)
                || (self.second == Some(other.first) && other.second == Some(self.first)))
    }
}

fn address_for_requests(
    api: &EccodesApi,
    raw: *const c_void,
    hour: u32,
    records: &[(String, Record)],
    done: &[bool],
) -> Option<Record> {
    let integer = |key: &'static [u8]| api.get_long_value(raw, key).ok();
    let category = u8::try_from(integer(b"parameterCategory\0")?).ok()?;
    let number = match (category, u8::try_from(integer(b"parameterNumber\0")?).ok()?) {
        (16, 4) => 195,
        (16, 5) => 196,
        (_, number) => number,
    };
    if !records
        .iter()
        .enumerate()
        .any(|(idx, (_, req))| !done[idx] && req.category == category && req.number == number)
    {
        return None;
    }
    let surface = |kind_raw: c_long, factor: &'static [u8], value: &'static [u8]| {
        let kind = u8::try_from(kind_raw).ok()?;
        let scaled = match kind {
            1 | 5 | 10 | 101 | 200 => 0,
            100 | 103 | 108 => {
                #[allow(clippy::useless_conversion, clippy::unnecessary_fallible_conversions)]
                let scale = i32::try_from(integer(factor)?).ok()?;
                let value = integer(value)? as f64 * 10_f64.powi(scale.checked_neg()?);
                if !value.is_finite() || value < i32::MIN as f64 || value > i32::MAX as f64 {
                    return None;
                }
                value.round() as i32
            }
            _ => return None,
        };
        Some(Surface(if kind == 200 { 10 } else { kind }, scaled))
    };
    let first = surface(
        integer(b"typeOfFirstFixedSurface\0")?,
        b"scaleFactorOfFirstFixedSurface\0",
        b"scaledValueOfFirstFixedSurface\0",
    )?;
    let second = match integer(b"typeOfSecondFixedSurface\0")? {
        255 => None,
        second_kind => Some(surface(
            second_kind,
            b"scaleFactorOfSecondFixedSurface\0",
            b"scaledValueOfSecondFixedSurface\0",
        )?),
    };
    let period = match integer(b"productDefinitionTemplateNumber\0")? {
        0 => Period::Instant,
        8 if integer(b"stepUnits\0")? == 1 && integer(b"endStep\0")? == hour as c_long => {
            match (
                integer(b"typeOfStatisticalProcessing\0")?,
                integer(b"startStep\0")?,
            ) {
                (1, 0) => Period::RunTotal,
                (2, start) if start.checked_add(1) == Some(hour as c_long) => Period::HourMaximum,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(Record {
        category,
        number,
        first,
        second,
        period,
        minimum_hour: 0,
    })
}

fn validate_grid(api: &EccodesApi, raw: *const c_void) -> Result<(), GribError> {
    for (key, expected) in [
        (b"Nx\0".as_slice(), WIDTH as c_long),
        (b"Ny\0", HEIGHT as c_long),
        (NUMBER_OF_POINTS_KEY, POINTS as c_long),
        (b"iScansNegatively\0", 0),
        (b"jScansPositively\0", 1),
        (b"jPointsAreConsecutive\0", 0),
        (b"alternativeRowScanning\0", 0),
        (b"uvRelativeToGrid\0", 1),
    ] {
        if api.get_long_value(raw, key)? != expected {
            return Err(GribError::new(format!(
                "unexpected MPAS grid ({})",
                String::from_utf8_lossy(&key[..key.len() - 1])
            )));
        }
    }
    for (key, expected) in [
        (FIRST_LATITUDE_KEY, 21.138123),
        (FIRST_LONGITUDE_KEY, 237.280472),
        (b"LoVInDegrees\0", 262.5),
        (b"LaDInDegrees\0", 38.5),
        (b"Latin1InDegrees\0", 38.5),
        (b"Latin2InDegrees\0", 38.5),
        (b"DxInMetres\0", 3000.0),
        (b"DyInMetres\0", 3000.0),
        (b"radius\0", 6371229.0),
    ] {
        if (api.get_double_value(raw, key)? - expected).abs() > 1e-5 {
            return Err(GribError::new(format!(
                "unexpected MPAS projection ({})",
                String::from_utf8_lossy(&key[..key.len() - 1])
            )));
        }
    }
    if api.get_string_value(raw, b"gridType\0")? != "lambert" {
        return Err(GribError::new("MPAS grid is not Lambert conformal"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpmod_weather::bridge_cache::decompress_gzip_bounded;
    use std::time::Duration;
    use time::{format_description::well_known::Rfc3339, OffsetDateTime};

    #[test]
    #[ignore = "set SHARPMOD_MPAS_ECCODES and either SHARPMOD_MPAS_SAMPLE_DIR or SHARPMOD_MPAS_LIVE_RUN"]
    fn nssl_mpas_f001_archive_fields() {
        let library = PathBuf::from(
            std::env::var_os("SHARPMOD_MPAS_ECCODES")
                .expect("set SHARPMOD_MPAS_ECCODES to the ecCodes library"),
        );
        let directory = std::env::var_os("SHARPMOD_MPAS_SAMPLE_DIR").map(PathBuf::from);
        let live_run = std::env::var("SHARPMOD_MPAS_LIVE_RUN").ok().map(|stamp| {
            let run =
                OffsetDateTime::parse(&stamp, &Rfc3339).expect("expected an RFC 3339 MPAS run");
            assert!(
                crate::nssl_mpas_archive::archive_url("nssl-mpas-rn", run).is_some(),
                "HTPO and RN share only the 00 and 12 UTC runs"
            );
            run
        });
        let names = [
            "mslp", "pres", "tmp2m", "dpt2m", "u10", "v10", "gust", "pwat", "snod", "crain",
            "cfrzr", "cicep", "csnow", "prate", "apcp", "refc", "refd1km", "sbcape", "sbcin",
            "mlcape", "mlcin", "mucape", "lcl", "srh01", "srh03", "ushr01", "vshr01", "ushr06",
            "vshr06", "uh03", "uh25", "tmp700", "tmp500", "hgt1000", "hgt850", "hgt700", "hgt500",
            "ugrd850", "vgrd850", "ugrd700", "vgrd700", "ugrd500", "vgrd500",
        ];
        let records = names
            .into_iter()
            .map(|name| (name.to_owned(), record(name).unwrap()))
            .collect::<Vec<_>>();
        for (name, model) in [("HTPO", "nssl-mpas-htpo"), ("RN", "nssl-mpas-rn")] {
            let grib = match (&directory, live_run) {
                (Some(directory), None) => {
                    let path = directory.join(format!("{name}-F001.grib2.gz"));
                    let gzip = File::open(&path).unwrap_or_else(|error| {
                        panic!("cannot read NOAA sample {}: {error}", path.display())
                    });
                    Arc::new(decompress_gzip_bounded(gzip, 192 * 1024 * 1024).unwrap())
                }
                (None, Some(run)) => crate::nssl_mpas_archive::hour_grib(
                    model,
                    run,
                    1,
                    Duration::from_secs(90),
                    &|| Ok(false),
                )
                .unwrap_or_else(|error| panic!("{name} F001 at {run}: {error:?}")),
                _ => {
                    panic!("set exactly one of SHARPMOD_MPAS_SAMPLE_DIR and SHARPMOD_MPAS_LIVE_RUN")
                }
            };
            let fields = decode(&library, &grib, &records, 1, &|| Ok(false)).unwrap();
            let missing = names
                .into_iter()
                .filter(|key| !fields.contains_key(*key))
                .collect::<Vec<_>>();
            assert!(missing.is_empty(), "{name} missing GRIB fields {missing:?}");
            assert_eq!(fields["mslp"].dim(), (HEIGHT, WIDTH));
            let pressure = fields["mslp"]
                .iter()
                .copied()
                .filter(|value| value.is_finite());
            let (valid, min, max) = pressure.fold(
                (0, f32::INFINITY, f32::NEG_INFINITY),
                |(count, min, max), value| (count + 1, value.min(min), value.max(max)),
            );
            assert!(
                valid >= POINTS / 2
                    && (85_000.0..110_000.0).contains(&min)
                    && (85_000.0..110_000.0).contains(&max),
                "{name} MSLP has {valid} valid points and a range of {min}–{max} Pa"
            );
            assert!(fields["u10"].iter().any(|&value| value.abs() > 5.0));
            assert!(fields["hgt500"]
                .iter()
                .zip(fields["hgt1000"].iter())
                .any(|(&top, &bottom)| (4500.0..6500.0).contains(&(top - bottom))));
            assert!(fields["crain"].iter().any(|&value| value == 1.0));
            eprintln!(
                "{name} F001: {} fields, {valid} valid MSLP points, {min}–{max} Pa",
                fields.len()
            );
        }
    }

    #[test]
    fn parity_mpas_grib2_section4_prefilter() {
        let wrap_msg = |body: &[u8]| -> Vec<u8> {
            let total = (16 + body.len() + 4) as u64;
            let mut msg = vec![0_u8; 16];
            msg[..4].copy_from_slice(b"GRIB");
            msg[7] = 2;
            msg[8..16].copy_from_slice(&total.to_be_bytes());
            msg.extend_from_slice(body);
            msg.extend_from_slice(b"7777");
            msg
        };
        let build_msg = |pds_specs: &[(u16, u8, u8, u8, u8)]| -> Vec<u8> {
            let mut s1 = [0_u8; 21];
            s1[..4].copy_from_slice(&21_u32.to_be_bytes());
            s1[4] = 1;
            let mut body = Vec::from(s1);
            for &(tmpl, cat, num, sfc1, sfc2) in pds_specs {
                let mut s3 = [0_u8; 14];
                s3[..4].copy_from_slice(&14_u32.to_be_bytes());
                s3[4] = 3;
                let pds_len = if tmpl == 8 { 58_usize } else { 34_usize };
                let mut s4 = vec![0_u8; pds_len];
                s4[..4].copy_from_slice(&(pds_len as u32).to_be_bytes());
                s4[4] = 4;
                s4[7..9].copy_from_slice(&tmpl.to_be_bytes());
                s4[9] = cat;
                s4[10] = num;
                s4[22] = sfc1;
                s4[28] = sfc2;
                let mut s5 = [0_u8; 11];
                s5[..4].copy_from_slice(&11_u32.to_be_bytes());
                s5[4] = 5;
                let mut s6 = [0_u8; 6];
                s6[..4].copy_from_slice(&6_u32.to_be_bytes());
                s6[4] = 6;
                let mut s7 = [0_u8; 8];
                s7[..4].copy_from_slice(&8_u32.to_be_bytes());
                s7[4] = 7;
                body.extend_from_slice(&s3);
                body.extend_from_slice(&s4);
                body.extend_from_slice(&s5);
                body.extend_from_slice(&s6);
                body.extend_from_slice(&s7);
            }
            wrap_msg(&body)
        };

        let reqs = vec![
            ("refc".to_owned(), record("refc").unwrap()),
            ("ushr06".to_owned(), record("ushr06").unwrap()),
            ("uh03".to_owned(), record("uh03").unwrap()),
        ];
        let done_none = [false, false, false];
        let done_all = [true, true, true];

        let unrequested = build_msg(&[(0, 3, 5, 100, 255)]);
        assert!(!message_may_match_requests(&unrequested, &reqs, &done_none));

        let refc_local = build_msg(&[(0, 16, 5, 200, 255)]);
        assert!(message_may_match_requests(&refc_local, &reqs, &done_none));
        assert!(!message_may_match_requests(
            &refc_local,
            &reqs,
            &[true, false, false]
        ));

        let multi = build_msg(&[(0, 3, 5, 100, 255), (8, 7, 199, 103, 103)]);
        assert!(message_may_match_requests(&multi, &reqs, &done_none));
        assert!(!message_may_match_requests(&multi, &reqs, &done_all));

        // Multi-field message where field #1 matches and field #2 has a truncated (<34B) Section 4
        // must return true even when done_all is true, so ecCodes reports the structural error.
        let mut s1 = [0_u8; 21];
        s1[..4].copy_from_slice(&21_u32.to_be_bytes());
        s1[4] = 1;
        let mut trunc_body = Vec::from(s1);
        for &pds_len in &[34_usize, 12_usize] {
            let mut s3 = [0_u8; 14];
            s3[..4].copy_from_slice(&14_u32.to_be_bytes());
            s3[4] = 3;
            let mut s4 = vec![0_u8; pds_len];
            s4[..4].copy_from_slice(&(pds_len as u32).to_be_bytes());
            s4[4] = 4;
            s4[9] = 16;
            s4[10] = 5;
            if pds_len >= 34 {
                s4[22] = 200;
                s4[28] = 255;
            }
            let mut s5 = [0_u8; 11];
            s5[..4].copy_from_slice(&11_u32.to_be_bytes());
            s5[4] = 5;
            let mut s6 = [0_u8; 6];
            s6[..4].copy_from_slice(&6_u32.to_be_bytes());
            s6[4] = 6;
            let mut s7 = [0_u8; 8];
            s7[..4].copy_from_slice(&8_u32.to_be_bytes());
            s7[4] = 7;
            trunc_body.extend_from_slice(&s3);
            trunc_body.extend_from_slice(&s4);
            trunc_body.extend_from_slice(&s5);
            trunc_body.extend_from_slice(&s6);
            trunc_body.extend_from_slice(&s7);
        }
        let trunc_total = (16 + trunc_body.len() + 4) as u64;
        let mut trunc_multi = vec![0_u8; 16];
        trunc_multi[..4].copy_from_slice(b"GRIB");
        trunc_multi[7] = 2;
        trunc_multi[8..16].copy_from_slice(&trunc_total.to_be_bytes());
        trunc_multi.extend_from_slice(&trunc_body);
        trunc_multi.extend_from_slice(b"7777");
        assert!(message_may_match_requests(&trunc_multi, &reqs, &done_all));

        let mut corrupt = unrequested.clone();
        corrupt[19] = 250;
        assert!(message_may_match_requests(&corrupt, &reqs, &done_none));

        let sec = |len: usize, num: u8| -> Vec<u8> {
            let mut s = vec![0_u8; len];
            s[..4].copy_from_slice(&(len as u32).to_be_bytes());
            s[4] = num;
            s
        };
        let unreq_s4 = |tmpl: u16, len: usize| -> Vec<u8> {
            let mut s4 = sec(len, 4);
            s4[7..9].copy_from_slice(&tmpl.to_be_bytes());
            s4[9] = 0;
            s4[10] = 3;
            if len >= 34 {
                s4[22] = 100;
                s4[28] = 255;
            }
            s4
        };

        // 1 -> 2 -> 4 -> 5 -> 6 -> 7 (omitted mandatory Section 3 on field 1) must surface to ecCodes.
        let mut missing_s3_body = Vec::new();
        missing_s3_body.extend_from_slice(&sec(21, 1));
        missing_s3_body.extend_from_slice(&sec(5, 2));
        missing_s3_body.extend_from_slice(&unreq_s4(0, 34));
        missing_s3_body.extend_from_slice(&sec(11, 5));
        missing_s3_body.extend_from_slice(&sec(6, 6));
        missing_s3_body.extend_from_slice(&sec(8, 7));
        assert!(message_may_match_requests(
            &wrap_msg(&missing_s3_body),
            &reqs,
            &done_none
        ));

        // 1 -> 3 -> 4 -> 5 -> 6 -> 7 -> 2 -> 4 -> 5 -> 6 -> 7 (valid multi-field reuse of Section 3).
        let mut reuse_s3_body = Vec::new();
        reuse_s3_body.extend_from_slice(&sec(21, 1));
        reuse_s3_body.extend_from_slice(&sec(14, 3));
        reuse_s3_body.extend_from_slice(&unreq_s4(0, 34));
        reuse_s3_body.extend_from_slice(&sec(11, 5));
        reuse_s3_body.extend_from_slice(&sec(6, 6));
        reuse_s3_body.extend_from_slice(&sec(8, 7));
        reuse_s3_body.extend_from_slice(&sec(5, 2));
        reuse_s3_body.extend_from_slice(&unreq_s4(0, 34));
        reuse_s3_body.extend_from_slice(&sec(11, 5));
        reuse_s3_body.extend_from_slice(&sec(6, 6));
        reuse_s3_body.extend_from_slice(&sec(8, 7));
        assert!(!message_may_match_requests(
            &wrap_msg(&reuse_s3_body),
            &reqs,
            &done_none
        ));

        // 1 -> 3 -> 4 -> 5 -> 6 -> 7 -> 5 -> 6 -> 7 (invalid repetition from Section 5) -> true.
        let mut bad_repeat_body = Vec::new();
        bad_repeat_body.extend_from_slice(&sec(21, 1));
        bad_repeat_body.extend_from_slice(&sec(14, 3));
        bad_repeat_body.extend_from_slice(&unreq_s4(0, 34));
        bad_repeat_body.extend_from_slice(&sec(11, 5));
        bad_repeat_body.extend_from_slice(&sec(6, 6));
        bad_repeat_body.extend_from_slice(&sec(8, 7));
        bad_repeat_body.extend_from_slice(&sec(11, 5));
        bad_repeat_body.extend_from_slice(&sec(6, 6));
        bad_repeat_body.extend_from_slice(&sec(8, 7));
        assert!(message_may_match_requests(
            &wrap_msg(&bad_repeat_body),
            &reqs,
            &done_none
        ));

        // Non-0|8 truncated Section 4 template (template 1, 12 bytes) -> true so ecCodes checks it.
        let mut non_08_body = Vec::new();
        non_08_body.extend_from_slice(&sec(21, 1));
        non_08_body.extend_from_slice(&sec(14, 3));
        non_08_body.extend_from_slice(&unreq_s4(1, 12));
        non_08_body.extend_from_slice(&sec(11, 5));
        non_08_body.extend_from_slice(&sec(6, 6));
        non_08_body.extend_from_slice(&sec(8, 7));
        assert!(message_may_match_requests(
            &wrap_msg(&non_08_body),
            &reqs,
            &done_none
        ));
    }
}
