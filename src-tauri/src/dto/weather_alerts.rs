//! NWS warning/watch snapshots: exact polygons and official hazard colours.

use std::collections::HashSet;

use crate::dto::map::colour_ok;
use crate::dto::stations::check_text_fast;
use serde::{Deserialize, Serialize};
use time::{format_description::well_known::Rfc3339, Date, Month, OffsetDateTime, Time, UtcOffset};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct WeatherAlert {
    pub id: String,
    pub event: String,
    pub kind: String,
    pub office: String,
    pub issued: String,
    pub expires: String,
    pub colour: String,
    pub source_url: String,
    pub polygons: Vec<Vec<Vec<[f64; 2]>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct WeatherAlerts {
    pub valid_time: String,
    pub fetched_at: String,
    pub alerts: Vec<WeatherAlert>,
}

fn digits2(a: u8, b: u8) -> Option<u8> {
    if a.is_ascii_digit() && b.is_ascii_digit() {
        Some((a - b'0') * 10 + (b - b'0'))
    } else {
        None
    }
}

fn parse_rfc3339_fast(bytes: &[u8]) -> Option<OffsetDateTime> {
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year =
        i32::from(digits2(bytes[0], bytes[1])?) * 100 + i32::from(digits2(bytes[2], bytes[3])?);
    let month = Month::try_from(digits2(bytes[5], bytes[6])?).ok()?;
    let day = digits2(bytes[8], bytes[9])?;
    let hour = digits2(bytes[11], bytes[12])?;
    let minute = digits2(bytes[14], bytes[15])?;
    let second = digits2(bytes[17], bytes[18])?;
    let mut pos = 19;
    let mut nano = 0_u32;
    if bytes.get(pos) == Some(&b'.') {
        pos += 1;
        let frac_start = pos;
        let mut scale = 100_000_000_u32;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            if scale == 0 {
                return None;
            }
            nano += u32::from(bytes[pos] - b'0') * scale;
            scale /= 10;
            pos += 1;
        }
        if pos == frac_start {
            return None;
        }
    }
    let offset = match bytes.get(pos) {
        Some(&b'Z') if pos + 1 == bytes.len() => UtcOffset::UTC,
        Some(&sign @ (b'+' | b'-')) if pos + 6 == bytes.len() && bytes[pos + 3] == b':' => {
            let oh = digits2(bytes[pos + 1], bytes[pos + 2])?;
            let om = digits2(bytes[pos + 4], bytes[pos + 5])?;
            if oh > 23 || om > 59 || (sign == b'-' && oh == 0 && om == 0) {
                return None;
            }
            let oh_i8 = i8::try_from(oh).ok()?;
            let om_i8 = i8::try_from(om).ok()?;
            if sign == b'-' {
                UtcOffset::from_hms(-oh_i8, -om_i8, 0).ok()?
            } else {
                UtcOffset::from_hms(oh_i8, om_i8, 0).ok()?
            }
        }
        _ => return None,
    };
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let time = Time::from_hms_nano(hour, minute, second, nano).ok()?;
    Some(OffsetDateTime::new_in_offset(date, time, offset))
}

fn is_fast_weather_gov_url(source_url: &str) -> bool {
    let Some(rest) = source_url.strip_prefix("https://api.weather.gov/") else {
        return false;
    };
    rest.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b':' | b'.' | b'-' | b'_' | b'~'))
}

pub fn alert_time(value: &str) -> Result<OffsetDateTime, String> {
    check_text_fast("alert time", value, 20, 40)?;
    if let Some(dt) = parse_rfc3339_fast(value.as_bytes()) {
        return Ok(dt);
    }
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| "invalid RFC 3339 alert time".into())
}

impl WeatherAlerts {
    pub fn validate(&self) -> Result<(), String> {
        alert_time(&self.valid_time)?;
        let fetched = alert_time(&self.fetched_at)?;
        if self.alerts.len() > 4000 {
            return Err("too many weather alerts".into());
        }
        let mut seen = HashSet::with_capacity(self.alerts.len());
        let mut points = 0;
        for alert in &self.alerts {
            for (label, value, limit) in [
                ("id", &alert.id, 500),
                ("event", &alert.event, 120),
                ("office", &alert.office, 20),
                ("sourceUrl", &alert.source_url, 1000),
            ] {
                check_text_fast(label, value, 1, limit)?;
            }
            if !seen.insert(alert.id.as_str())
                || !matches!(alert.kind.as_str(), "warning" | "watch")
                || !colour_ok(&alert.colour)
            {
                return Err("invalid weather alert identity, kind or colour".into());
            }
            if !is_fast_weather_gov_url(&alert.source_url) {
                let url = tauri::Url::parse(&alert.source_url).map_err(|_| "invalid alert URL")?;
                if url.scheme() != "https"
                    || url.host_str() != Some("api.weather.gov")
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.port().is_some()
                {
                    return Err("unsupported alert URL".into());
                }
            }
            if !(alert_time(&alert.issued)? <= fetched && fetched < alert_time(&alert.expires)?) {
                return Err("alert must be active when fetched".into());
            }
            if alert.polygons.is_empty() {
                return Err("an alert needs polygons".into());
            }
            for polygon in &alert.polygons {
                if polygon.is_empty() {
                    return Err("empty alert polygon".into());
                }
                for ring in polygon {
                    points += ring.len();
                    if ring.len() < 4
                        || ring.first() != ring.last()
                        || points > sharpmod_weather::alerts::MAX_ALERT_POINTS
                    {
                        return Err("invalid or excessive alert boundary".into());
                    }
                    for &[lon, lat] in ring {
                        if !(-90.0..=90.0).contains(&lat) {
                            return Err("latitude must be within [-90, 90]".into());
                        }
                        if !(-180.0..=180.0).contains(&lon) {
                            return Err("longitude must be within [-180, 180]".into());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "weather_alerts_tests.rs"]
mod tests;
