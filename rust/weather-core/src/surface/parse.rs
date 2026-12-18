use super::{Observation, Station};
use serde_json::Value;
use time::{
    format_description::well_known::Rfc3339, Date, Duration, Month, OffsetDateTime,
    PrimitiveDateTime, Time, UtcOffset,
};

fn finite(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|number| number.is_finite())
}

enum Unit {
    Celsius,
    Knots,
    Degrees,
    Metres,
}

#[inline]
fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn match_unit_ascii(unit: &[u8], target: Unit, number: f64) -> Option<f64> {
    match target {
        Unit::Celsius if contains_subslice(unit, b"degc") || matches!(unit, b"c" | b"celsius") => {
            Some(number)
        }
        Unit::Celsius
            if contains_subslice(unit, b"degf") || matches!(unit, b"f" | b"fahrenheit") =>
        {
            Some((number - 32.) * 5. / 9.)
        }
        Unit::Celsius if matches!(unit, b"k" | b"kelvin") => Some(number - 273.15),
        Unit::Knots if contains_subslice(unit, b"m/s") || has_ms_minus_1(unit) => {
            Some(number * 1.9438444924406)
        }
        Unit::Knots if contains_subslice(unit, b"kmh-1") || contains_subslice(unit, b"km/h") => {
            Some(number * 0.539956803)
        }
        Unit::Knots if contains_subslice(unit, b"kt") || contains_subslice(unit, b"knot") => {
            Some(number)
        }
        Unit::Knots if contains_subslice(unit, b"mih-1") || contains_subslice(unit, b"mph") => {
            Some(number * 0.868976242)
        }
        Unit::Degrees if contains_subslice(unit, b"degree") || unit == b"deg" => {
            Some(number.rem_euclid(360.))
        }
        Unit::Metres if matches!(unit, b"m" | b"meter" | b"metre") => Some(number),
        Unit::Metres if contains_subslice(unit, b"ft") || contains_subslice(unit, b"foot") => {
            Some(number * 0.3048)
        }
        _ => None,
    }
}

fn has_ms_minus_1(unit: &[u8]) -> bool {
    if contains_subslice(unit, b"ms-1") {
        return true;
    }
    if !unit.contains(&b'^') || unit.len() > 64 {
        return false;
    }
    let mut stripped = [0u8; 64];
    let mut len = 0;
    for &b in unit {
        if b != b'^' {
            stripped[len] = b;
            len += 1;
        }
    }
    contains_subslice(&stripped[..len], b"ms-1")
}

fn quantity(value: Option<&Value>, target: Unit) -> Option<f64> {
    let value = value?;
    let number = finite(value.get("value")?)?;
    let suffix = value.get("unitCode")?.as_str()?.rsplit(':').next()?;
    if suffix.is_ascii() && suffix.len() <= 64 {
        let mut buf = [0u8; 64];
        let mut len = 0;
        for b in suffix.bytes() {
            if b != b'_' {
                buf[len] = b.to_ascii_lowercase();
                len += 1;
            }
        }
        return match_unit_ascii(&buf[..len], target, number);
    }
    let unit = suffix.replace('_', "").to_lowercase();
    match target {
        Unit::Celsius if unit.contains("degc") || matches!(unit.as_str(), "c" | "celsius") => {
            Some(number)
        }
        Unit::Celsius if unit.contains("degf") || matches!(unit.as_str(), "f" | "fahrenheit") => {
            Some((number - 32.) * 5. / 9.)
        }
        Unit::Celsius if matches!(unit.as_str(), "k" | "kelvin") => Some(number - 273.15),
        Unit::Knots if unit.contains("m/s") || unit.replace('^', "").contains("ms-1") => {
            Some(number * 1.9438444924406)
        }
        Unit::Knots if unit.contains("kmh-1") || unit.contains("km/h") => {
            Some(number * 0.539956803)
        }
        Unit::Knots if unit.contains("kt") || unit.contains("knot") => Some(number),
        Unit::Knots if unit.contains("mih-1") || unit.contains("mph") => Some(number * 0.868976242),
        Unit::Degrees if unit.contains("degree") || unit == "deg" => Some(number.rem_euclid(360.)),
        Unit::Metres if matches!(unit.as_str(), "m" | "meter" | "metre") => Some(number),
        Unit::Metres if unit.contains("ft") || unit.contains("foot") => Some(number * 0.3048),
        _ => None,
    }
}

pub fn stations(payload: &Value) -> Vec<Station> {
    payload
        .get("features")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|feature| {
            let properties = feature.get("properties")?;
            let coordinates = feature.get("geometry")?.get("coordinates")?.as_array()?;
            let lon = finite(coordinates.first()?)?;
            let lat = finite(coordinates.get(1)?)?;
            let id = properties
                .get("stationIdentifier")?
                .as_str()?
                .trim()
                .to_uppercase();
            if id.is_empty() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                return None;
            }
            Some(Station {
                name: properties
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .unwrap_or(&id)
                    .into(),
                id,
                lat,
                lon,
                elevation_m: quantity(properties.get("elevation"), Unit::Metres),
                source_url: feature
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .into(),
            })
        })
        .collect()
}

#[inline]
fn two_digits(b0: u8, b1: u8) -> Option<u8> {
    if b0.is_ascii_digit() && b1.is_ascii_digit() {
        Some((b0 - b'0') * 10 + (b1 - b'0'))
    } else {
        None
    }
}

fn fast_rfc3339_utc(timestamp: &str) -> Option<Option<OffsetDateTime>> {
    let b = timestamp.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let y_hi = two_digits(b[0], b[1])?;
    let y_lo = two_digits(b[2], b[3])?;
    let year = i32::from(y_hi) * 100 + i32::from(y_lo);
    let month = Month::try_from(two_digits(b[5], b[6])?).ok()?;
    let day = two_digits(b[8], b[9])?;
    let hour = two_digits(b[11], b[12])?;
    let minute = two_digits(b[14], b[15])?;
    let second = two_digits(b[17], b[18])?;
    if second >= 60 {
        return None;
    }
    let mut pos = 19;
    let mut nanos = 0u32;
    if b.get(pos) == Some(&b'.') {
        pos += 1;
        let frac_start = pos;
        while pos < b.len() && b[pos].is_ascii_digit() {
            pos += 1;
        }
        let digits = pos - frac_start;
        if digits == 0 || digits > 9 {
            return None;
        }
        for &d in &b[frac_start..pos] {
            nanos = nanos * 10 + u32::from(d - b'0');
        }
        nanos *= 10u32.pow((9 - digits) as u32);
    }
    let offset = match &b[pos..] {
        [b'Z' | b'z'] => UtcOffset::UTC,
        [sign @ (b'+' | b'-'), h0, h1, b':', m0, m1] => {
            let hh = two_digits(*h0, *h1)?;
            let mm = two_digits(*m0, *m1)?;
            if (*sign == b'-' && hh == 0 && mm == 0) || hh > 23 || mm > 59 {
                return None;
            }
            let secs =
                (i32::from(hh) * 3600 + i32::from(mm) * 60) * if *sign == b'-' { -1 } else { 1 };
            UtcOffset::from_whole_seconds(secs).ok()?
        }
        _ => return None,
    };
    let Ok(date) = Date::from_calendar_date(year, month, day) else {
        return Some(None);
    };
    let Ok(time) = Time::from_hms_nano(hour, minute, second, nanos) else {
        return Some(None);
    };
    let Some(instant) = PrimitiveDateTime::new(date, time)
        .assume_offset(offset)
        .checked_to_offset(UtcOffset::UTC)
    else {
        return Some(None);
    };
    Some((1..=9999).contains(&instant.year()).then_some(instant))
}

pub(super) fn observation_time(timestamp: &str) -> Option<OffsetDateTime> {
    if let Some(parsed) = fast_rfc3339_utc(timestamp) {
        return parsed;
    }
    let instant = OffsetDateTime::parse(timestamp, &Rfc3339)
        .ok()?
        .checked_to_offset(UtcOffset::UTC)?;
    (1..=9999).contains(&instant.year()).then_some(instant)
}

pub fn observations(payload: &Value) -> Vec<Observation> {
    let mut observations: Vec<_> = payload
        .get("features")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|feature| {
            let properties = feature.get("properties")?;
            Some(Observation {
                observed_at: observation_time(properties.get("timestamp")?.as_str()?)?,
                temperature_c: quantity(properties.get("temperature"), Unit::Celsius),
                dewpoint_c: quantity(properties.get("dewpoint"), Unit::Celsius),
                direction_deg: quantity(properties.get("windDirection"), Unit::Degrees),
                speed_kt: quantity(properties.get("windSpeed"), Unit::Knots),
                gust_kt: quantity(properties.get("windGust"), Unit::Knots),
                text: properties
                    .get("textDescription")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .into(),
                source_url: feature
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .into(),
            })
        })
        .collect();
    observations.sort_by_key(|observation| observation.observed_at);
    observations
}

pub fn nearest_index(
    times: impl IntoIterator<Item = OffsetDateTime>,
    requested: OffsetDateTime,
    tolerance: Duration,
) -> Option<usize> {
    times
        .into_iter()
        .enumerate()
        .min_by_key(|(_, time)| ((*time - requested).abs(), *time))
        .filter(|(_, time)| (*time - requested).abs() <= tolerance)
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests;
