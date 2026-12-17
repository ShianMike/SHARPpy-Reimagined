//! Time-aware SPC convective outlook resolution, GeoJSON decoding, and caching.

pub(crate) mod affected_areas;
pub mod forecast;

use crate::format_rfc3339_utc;
use crate::geojson_stream::skip::{
    parse_spc_label_raw, MaybeI64NoBoolSeed, MaybeStringSeed, ValidatedSkipSeed,
};
use crate::geojson_stream::{stream_feature_collection, FeatureProperties};
use crate::outlook_discussion::{parse_spc_discussion, OutlookDiscussion};
use reqwest::{Client, StatusCode};
use serde::de::MapAccess;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

const BASE: &str = "https://www.spc.noaa.gov/products/outlook";
const ARCHIVE_FIRST_YEAR: i32 = 2020;
const CONVECTIVE_DAY_START_HOUR: u8 = 12;
const MAX_CANDIDATES: usize = 12;
const MAX_OUTLOOK_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_SHAPES_PER_LAYER: usize = 256;
pub(crate) const MAX_POINTS_PER_LAYER: usize = 500_000;
const LIVE_CACHE_TTL: Duration = Duration::from_secs(300);
const ARCHIVE_CACHE_TTL: Duration = Duration::from_secs(24 * 3600);
const MISS_CACHE_TTL: Duration = Duration::from_secs(900);
const DAY_MISS_CACHE_TTL: Duration = Duration::from_secs(6 * 3600);
const CACHE_MAX_ENTRIES: usize = 512;
const SIGNIFICANT_RANK: i64 = 10_000;
pub const ATTRIBUTION: &str = "NOAA/NWS Storm Prediction Center";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlookRequest {
    pub url: String,
    pub day: u8,
    pub issued: Option<String>,
    pub label: String,
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlookArea {
    pub rings: Vec<Vec<[f64; 2]>>,
    pub bounds: [f64; 4],
    pub stroke: String,
    pub fill: String,
    pub label: String,
    pub description: String,
    pub rank: i64,
    pub hatch: bool,
    pub hatch_level: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlookLayer {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub short_name: String,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub issued: Option<String>,
    pub source_url: String,
    pub attribution: String,
    pub bounds: Option<[f64; 4]>,
    pub areas: Vec<OutlookArea>,
    #[serde(skip)]
    pub(crate) valid_from_dt: Option<OffsetDateTime>,
    #[serde(skip)]
    pub(crate) valid_to_dt: Option<OffsetDateTime>,
    #[serde(skip)]
    pub(crate) prefix_window_valid: bool,
    #[serde(skip)]
    pub(crate) geometry_truncated: bool,
}

impl OutlookLayer {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        key: String,
        title: String,
        subtitle: String,
        short_name: String,
        valid_from: Option<String>,
        valid_to: Option<String>,
        issued: Option<String>,
        source_url: String,
        attribution: String,
        bounds: Option<[f64; 4]>,
        areas: Vec<OutlookArea>,
        valid_from_dt: Option<OffsetDateTime>,
        valid_to_dt: Option<OffsetDateTime>,
    ) -> Self {
        let prefix_window_valid =
            matches!((valid_from_dt, valid_to_dt), (Some(from), Some(to)) if from < to);
        Self {
            key,
            title,
            subtitle,
            short_name,
            valid_from,
            valid_to,
            issued,
            source_url,
            attribution,
            bounds,
            areas,
            valid_from_dt,
            valid_to_dt,
            prefix_window_valid,
            geometry_truncated: false,
        }
    }

    /// Whether this layer can be cached and selected by an outlook client without silently
    /// promoting geometry-truncated or empty-polygon layers whose valid window came only from
    /// features excluded by the shape or point budget.
    pub fn qualifies_for_client(&self) -> bool {
        matches!((self.valid_from_dt, self.valid_to_dt), (Some(from), Some(to)) if from < to)
            && (self.prefix_window_valid || (!self.geometry_truncated && !self.areas.is_empty()))
    }
    /// State names for the highest non-hatched risk shown in the briefing.
    pub fn affected_states(&self) -> Vec<&'static str> {
        affected_areas::highest_risk_states(&self.areas)
    }

    /// The Python bridge forwards this field alongside the existing layer data.
    pub fn latest_json(&self) -> Result<String, serde_json::Error> {
        #[derive(Serialize)]
        struct LatestOutlook<'a> {
            #[serde(flatten)]
            layer: &'a OutlookLayer,
            affected_states: Vec<&'static str>,
        }
        serde_json::to_string(&LatestOutlook {
            layer: self,
            affected_states: self.affected_states(),
        })
    }

    pub fn covers(&self, when: OffsetDateTime) -> bool {
        if self.valid_from_dt.is_none() && self.valid_to_dt.is_none() {
            return true;
        }
        if self.valid_from_dt.is_some_and(|start| when < start) {
            return false;
        }
        if self.valid_to_dt.is_some_and(|end| when >= end) {
            return false;
        }
        true
    }
}

struct ProductSpec {
    key: &'static str,
    label: &'static str,
    days: &'static [u8],
    short: &'static str,
}

fn product_spec(product: &str) -> ProductSpec {
    match product {
        "torn" => ProductSpec {
            key: "torn",
            label: "Tornado probability",
            days: &[1, 2],
            short: "TOR",
        },
        "wind" => ProductSpec {
            key: "wind",
            label: "Wind probability",
            days: &[1, 2],
            short: "WIND",
        },
        "hail" => ProductSpec {
            key: "hail",
            label: "Hail probability",
            days: &[1, 2],
            short: "HAIL",
        },
        "prob" => ProductSpec {
            key: "prob",
            label: "Total severe probability",
            days: &[3],
            short: "SVR",
        },
        _ => ProductSpec {
            key: "cat",
            label: "Categorical risk",
            days: &[1, 2, 3],
            short: "",
        },
    }
}

pub fn convective_day_start(when: OffsetDateTime) -> OffsetDateTime {
    let utc = when.to_offset(UtcOffset::UTC);
    let date = if utc.hour() < CONVECTIVE_DAY_START_HOUR {
        utc.date().previous_day().unwrap_or(utc.date())
    } else {
        utc.date()
    };
    OffsetDateTime::new_utc(
        date,
        Time::from_hms(CONVECTIVE_DAY_START_HOUR, 0, 0).expect("12Z"),
    )
}

fn issuances_for(day: u8, day_start: OffsetDateTime) -> Vec<OffsetDateTime> {
    let slots: &[(u8, u8)] = match day {
        1 => &[(20, 0), (16, 30), (13, 0), (12, 0), (1, 0)],
        2 => &[(17, 30), (6, 0), (7, 0)],
        3 => &[(19, 30), (7, 30), (8, 30)],
        _ => &[],
    };
    let base_date = day_start.date() - time::Duration::days(i64::from(day) - 1);
    slots
        .iter()
        .map(|&(hour, minute)| {
            let date = if day == 1 && hour == 1 {
                base_date.next_day().unwrap_or(base_date)
            } else {
                base_date
            };
            OffsetDateTime::new_utc(
                date,
                Time::from_hms(hour, minute, 0).expect("valid issuance clock"),
            )
        })
        .collect()
}

fn live_request(day: u8, product: &str) -> OutlookRequest {
    OutlookRequest {
        url: format!("{BASE}/day{day}otlk_{product}.nolyr.geojson"),
        day,
        issued: None,
        label: format!("Day {day} (current)"),
        live: true,
    }
}

fn candidates_internal(
    valid_time: OffsetDateTime,
    now: OffsetDateTime,
    product: &str,
) -> Vec<(OutlookRequest, Option<OffsetDateTime>)> {
    let valid_utc = valid_time.to_offset(UtcOffset::UTC);
    let now_utc = now.to_offset(UtcOffset::UTC);
    let day_start = convective_day_start(valid_utc);
    if day_start.year() < ARCHIVE_FIRST_YEAR {
        return Vec::new();
    }
    let offset = (day_start - convective_day_start(now_utc)).whole_days();
    let spec = product_spec(product);
    let mut requests = Vec::new();
    for &day in spec.days {
        if offset == i64::from(day) - 1
            || (offset == i64::from(day) && now_utc.hour() < CONVECTIVE_DAY_START_HOUR)
        {
            requests.push((live_request(day, spec.key), None));
        }
        let mut issuances: Vec<OffsetDateTime> = issuances_for(day, day_start)
            .into_iter()
            .filter(|issued| *issued <= now_utc && issued.year() >= ARCHIVE_FIRST_YEAR)
            .collect();
        issuances.sort_unstable_by(|a, b| b.cmp(a));
        let mut ordered: Vec<OffsetDateTime> = issuances
            .iter()
            .copied()
            .filter(|issued| *issued <= valid_utc)
            .collect();
        ordered.extend(issuances.into_iter().filter(|issued| *issued > valid_utc));
        for issued in ordered {
            let url = format!(
                "{BASE}/archive/{:04}/day{day}otlk_{:04}{:02}{:02}_{:02}{:02}_{}.nolyr.geojson",
                issued.year(),
                issued.year(),
                u8::from(issued.month()),
                issued.day(),
                issued.hour(),
                issued.minute(),
                spec.key
            );
            let label = format!(
                "Day {day} · {:02}{:02}Z issuance",
                issued.hour(),
                issued.minute()
            );
            requests.push((
                OutlookRequest {
                    url,
                    day,
                    issued: Some(format_rfc3339_utc(issued)),
                    label,
                    live: false,
                },
                Some(issued),
            ));
        }
    }
    requests.truncate(MAX_CANDIDATES);
    requests
}

pub fn candidates_for(
    valid_time: OffsetDateTime,
    now: OffsetDateTime,
    product: &str,
) -> Vec<OutlookRequest> {
    candidates_internal(valid_time, now, product)
        .into_iter()
        .map(|(req, _)| req)
        .collect()
}

fn cig_level(label: &str) -> u8 {
    let text = label.trim().to_ascii_uppercase();
    let Some(rest) = text.strip_prefix("CIG") else {
        return 0;
    };
    rest.parse::<u8>()
        .ok()
        .filter(|&level| (1..=3).contains(&level))
        .unwrap_or(0)
}

fn is_qualifier_label(label: &str) -> bool {
    label.trim().eq_ignore_ascii_case("SIGN") || cig_level(label) > 0
}

fn palette_colour(product: &str, label: &str) -> Option<(&'static str, &'static str)> {
    match product {
        "torn" => match label {
            "0.02" => Some(("#005500", "#66A366")),
            "0.05" => Some(("#70380f", "#9d4e15")),
            "0.10" => Some(("#DDAA00", "#FFE066")),
            "0.15" => Some(("#CC0000", "#E06666")),
            "0.30" => Some(("#CC00CC", "#EE99EE")),
            "0.45" | "0.60" => Some(("#a300cc", "#d633ff")),
            "SIGN" => Some(("#000000", "#888888")),
            _ => None,
        },
        "wind" | "hail" | "prob" => match label {
            "0.05" => Some(("#70380f", "#9d4e15")),
            "0.15" => Some(("#DDAA00", "#FFE066")),
            "0.30" => Some(("#CC0000", "#E06666")),
            "0.45" => Some(("#CC00CC", "#EE99EE")),
            "0.60" => Some(("#a300cc", "#d633ff")),
            "0.75" => Some(("#7d00b3", "#c04dff")),
            "0.90" => Some(("#5c0080", "#a366ff")),
            "SIGN" => Some(("#000000", "#888888")),
            _ => None,
        },
        _ => None,
    }
}

fn categorical_spec(dn: i64) -> Option<(&'static str, i64, &'static str, &'static str)> {
    match dn {
        2 => Some(("General Thunderstorms", 0, "#55BB55", "#C1E9C1")),
        3 => Some(("Marginal Risk", 1, "#005500", "#66A366")),
        4 => Some(("Slight Risk", 2, "#DDAA00", "#FFE066")),
        5 => Some(("Enhanced Risk", 3, "#FF6600", "#FFA366")),
        6 => Some(("Moderate Risk", 4, "#CC0000", "#E06666")),
        8 => Some(("High Risk", 5, "#CC00CC", "#EE99EE")),
        _ => None,
    }
}

fn format_g(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        let text = format!("{value:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn feature_style(
    product: &str,
    dn: Option<i64>,
    label: &str,
) -> (String, i64, &'static str, &'static str, bool, u8) {
    let level = cig_level(label);
    if level > 0 || label.trim().eq_ignore_ascii_case("SIGN") {
        let (stroke, fill) = palette_colour(product, "SIGN").unwrap_or(("#000000", "#888888"));
        let name = if level > 0 {
            format!("Conditional Intensity Group {level}")
        } else {
            "Significant severe".to_owned()
        };
        return (
            name,
            SIGNIFICANT_RANK.saturating_add(i64::from(level)),
            stroke,
            fill,
            true,
            level,
        );
    }
    if product == "cat" {
        if let Some((name, rank, stroke, fill)) = dn.and_then(categorical_spec) {
            return (name.to_owned(), rank, stroke, fill, false, 0);
        }
        let name = if label.is_empty() { "Unknown" } else { label };
        return (
            name.to_owned(),
            6_i64.saturating_add(dn.unwrap_or(0)),
            "#FFFFFF",
            "#FFFFFF",
            false,
            0,
        );
    }
    let (stroke, fill) = palette_colour(product, label).unwrap_or(("#FFFFFF", "#FFFFFF"));
    let parsed = label.parse::<f64>().ok().filter(|v| v.is_finite());
    let rank = parsed
        .map(|v| (v * 1000.0).round() as i64)
        .unwrap_or_else(|| dn.unwrap_or(0));
    let name = parsed
        .map(|v| format!("{}% probability", format_g(v * 100.0)))
        .unwrap_or_else(|| label.to_owned());
    (name, rank, stroke, fill, false, 0)
}

fn display_label(product: &str, raw: &str) -> String {
    if product == "cat" || is_qualifier_label(raw) {
        return raw.to_owned();
    }
    match raw.parse::<f64>() {
        Ok(v) if v.is_finite() => format!("{}%", format_g(v * 100.0)),
        _ => raw.to_owned(),
    }
}

fn colour_or_fallback(value: Option<&str>, fallback: &str) -> String {
    if let Some(text) = value {
        let trimmed = text.trim();
        if trimmed.len() == 7
            && trimmed.starts_with('#')
            && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return trimmed.to_owned();
        }
    }
    fallback.to_owned()
}

fn parse_stamp(value: Option<&str>) -> Option<OffsetDateTime> {
    let text = value?;
    if text.len() != 12 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i32 = text[0..4].parse().ok()?;
    let month: u8 = text[4..6].parse().ok()?;
    let day: u8 = text[6..8].parse().ok()?;
    let hour: u8 = text[8..10].parse().ok()?;
    let minute: u8 = text[10..12].parse().ok()?;
    let month = Month::try_from(month).ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let time = Time::from_hms(hour, minute, 0).ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_utc())
}

#[derive(Default)]
struct SpcProps {
    valid: Option<String>,
    expire: Option<String>,
    issue: Option<String>,
    dn: Option<i64>,
    label: Option<String>,
    label2: Option<String>,
    stroke: Option<String>,
    fill: Option<String>,
}

impl<'de> FeatureProperties<'de> for SpcProps {
    fn deserialize_from_map<A: MapAccess<'de>>(
        mut map: A,
        field_depth: u8,
    ) -> Result<Self, A::Error> {
        let mut out = Self::default();
        while let Some(key) = map.next_key::<Cow<'de, str>>()? {
            match key.as_ref() {
                "VALID" => out.valid = map.next_value_seed(MaybeStringSeed(field_depth))?,
                "EXPIRE" => out.expire = map.next_value_seed(MaybeStringSeed(field_depth))?,
                "ISSUE" => out.issue = map.next_value_seed(MaybeStringSeed(field_depth))?,
                "DN" => out.dn = map.next_value_seed(MaybeI64NoBoolSeed(field_depth))?,
                "LABEL" => {
                    let raw = map.next_value::<&'de RawValue>()?;
                    out.label = parse_spc_label_raw(raw, field_depth)?;
                }
                "LABEL2" => out.label2 = map.next_value_seed(MaybeStringSeed(field_depth))?,
                "stroke" => out.stroke = map.next_value_seed(MaybeStringSeed(field_depth))?,
                "fill" => out.fill = map.next_value_seed(MaybeStringSeed(field_depth))?,
                _ => {
                    map.next_value_seed(ValidatedSkipSeed::new(field_depth))?;
                }
            }
        }
        Ok(out)
    }

    fn wants_geometry(&self) -> bool {
        let code = self.label.as_deref().unwrap_or("");
        !(self.dn == Some(0) || (code.is_empty() && self.dn.is_none()))
    }
}

pub(crate) fn bounds_of(rings: &[Vec<[f64; 2]>]) -> Option<[f64; 4]> {
    let mut min_lon = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    for ring in rings {
        for &[lon, lat] in ring {
            min_lon = min_lon.min(lon);
            max_lon = max_lon.max(lon);
            min_lat = min_lat.min(lat);
            max_lat = max_lat.max(lat);
        }
    }
    if min_lon > max_lon || min_lat > max_lat {
        return None;
    }
    Some([min_lon, max_lon, min_lat, max_lat])
}

fn short_month(month: Month) -> &'static str {
    match month {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}

pub(crate) fn format_window_subtitle(
    label: &str,
    valid_from: Option<OffsetDateTime>,
    valid_to: Option<OffsetDateTime>,
) -> String {
    match (valid_from, valid_to) {
        (Some(vf), Some(vt)) => {
            let prefix = if label.is_empty() {
                String::new()
            } else {
                format!("{label} · ")
            };
            if vf.date() == vt.date() {
                format!(
                    "{prefix}valid {:02} {} {:02}{:02}–{:02}{:02}Z",
                    vf.day(),
                    short_month(vf.month()),
                    vf.hour(),
                    vf.minute(),
                    vt.hour(),
                    vt.minute()
                )
            } else {
                format!(
                    "{prefix}valid {:02} {} {:02}{:02}Z → {:02} {} {:02}{:02}Z",
                    vf.day(),
                    short_month(vf.month()),
                    vf.hour(),
                    vf.minute(),
                    vt.day(),
                    short_month(vt.month()),
                    vt.hour(),
                    vt.minute()
                )
            }
        }
        _ => label.to_owned(),
    }
}

pub fn parse_outlook(
    payload: &[u8],
    source_url: &str,
    day: u8,
    label: &str,
    product: &str,
) -> Result<OutlookLayer, String> {
    let mut areas: Vec<OutlookArea> = Vec::new();
    let mut total_points = 0;
    let mut valid_from: Option<OffsetDateTime> = None;
    let mut valid_to: Option<OffsetDateTime> = None;
    let mut issued: Option<OffsetDateTime> = None;
    let mut prefix_valid_from: Option<OffsetDateTime> = None;
    let mut prefix_valid_to: Option<OffsetDateTime> = None;

    let outcome = stream_feature_collection::<SpcProps, _>(
        payload,
        "outlook payload",
        Some(MAX_SHAPES_PER_LAYER),
        |properties, geom| {
            let props = properties.as_ref();
            if let Some(props) = props {
                let vf = parse_stamp(props.valid.as_deref());
                let vt = parse_stamp(props.expire.as_deref());
                valid_from = valid_from.or(vf);
                valid_to = valid_to.or(vt);
                issued = issued.or_else(|| parse_stamp(props.issue.as_deref()));
                if geom.is_within_prefix() {
                    prefix_valid_from = prefix_valid_from.or(vf);
                    prefix_valid_to = prefix_valid_to.or(vt);
                }
            }
            if !geom.is_admitted() {
                return Ok(());
            }
            let dn = props.and_then(|p| p.dn);
            let code = props.and_then(|p| p.label.as_deref()).unwrap_or("");
            if dn == Some(0) || (code.is_empty() && dn.is_none()) {
                return Ok(());
            }
            let (default_name, rank, default_stroke, default_fill, hatch, hatch_level) =
                feature_style(product, dn, code);
            let description = props
                .and_then(|p| p.label2.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_name)
                .to_owned();
            let stroke =
                colour_or_fallback(props.and_then(|p| p.stroke.as_deref()), default_stroke);
            let fill = colour_or_fallback(props.and_then(|p| p.fill.as_deref()), default_fill);
            let display = display_label(product, code);

            geom.for_each_polygon(|rings| {
                let Some(bounds) = bounds_of(&rings) else {
                    return true;
                };
                let points: usize = rings.iter().map(Vec::len).sum();
                if total_points + points > MAX_POINTS_PER_LAYER {
                    return false;
                }
                total_points += points;
                areas.push(OutlookArea {
                    rings,
                    bounds,
                    stroke: stroke.clone(),
                    fill: fill.clone(),
                    label: display.clone(),
                    description: description.clone(),
                    rank,
                    hatch,
                    hatch_level,
                });
                true
            })
        },
    )?;

    areas.sort_by_key(|area| area.rank);
    let layer_bounds = if areas.is_empty() {
        None
    } else {
        let mut min_lon = f64::INFINITY;
        let mut max_lon = f64::NEG_INFINITY;
        let mut min_lat = f64::INFINITY;
        let mut max_lat = f64::NEG_INFINITY;
        for area in &areas {
            min_lon = min_lon.min(area.bounds[0]);
            max_lon = max_lon.max(area.bounds[1]);
            min_lat = min_lat.min(area.bounds[2]);
            max_lat = max_lat.max(area.bounds[3]);
        }
        Some([min_lon, max_lon, min_lat, max_lat])
    };

    let subtitle = format_window_subtitle(label, valid_from, valid_to);
    let spec = product_spec(product);
    let prefix_window_valid =
        matches!((prefix_valid_from, prefix_valid_to), (Some(from), Some(to)) if from < to);
    Ok(OutlookLayer {
        key: "spc_outlook".into(),
        title: format!(
            "SPC convective outlook — Day {day} {}",
            spec.label.to_ascii_lowercase()
        ),
        subtitle,
        short_name: spec.short.into(),
        valid_from: valid_from.map(format_rfc3339_utc),
        valid_to: valid_to.map(format_rfc3339_utc),
        issued: issued.map(format_rfc3339_utc),
        source_url: source_url.into(),
        attribution: ATTRIBUTION.into(),
        bounds: layer_bounds,
        areas,
        valid_from_dt: valid_from,
        valid_to_dt: valid_to,
        prefix_window_valid,
        geometry_truncated: outcome.geometry_truncated,
    })
}

struct CacheEntry {
    expires_at: Instant,
    layer: Option<Arc<OutlookLayer>>,
}

struct DiscussionCacheEntry {
    expires_at: Instant,
    discussion: Option<OutlookDiscussion>,
}

pub struct OutlookClient {
    client: Result<Client, String>,
    layers: Mutex<HashMap<String, CacheEntry>>,
    day_misses: Mutex<HashMap<String, Instant>>,
    discussions: Mutex<HashMap<u8, DiscussionCacheEntry>>,
    #[cfg(test)]
    responses: Option<HashMap<String, Option<Vec<u8>>>>,
}

pub fn client() -> &'static OutlookClient {
    static CLIENT: OnceLock<OutlookClient> = OnceLock::new();
    CLIENT.get_or_init(OutlookClient::default)
}

impl Default for OutlookClient {
    fn default() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let timeout = std::env::var("SHARPMOD_REMOTE_TIMEOUT")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(15.0);
        Self {
            client: Client::builder()
                .user_agent("SHARPpy-Reimagined")
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs_f64(timeout))
                .build()
                .map_err(|error| error.to_string()),
            layers: Mutex::new(HashMap::new()),
            day_misses: Mutex::new(HashMap::new()),
            discussions: Mutex::new(HashMap::new()),
            #[cfg(test)]
            responses: None,
        }
    }
}

impl OutlookClient {
    pub fn clear(&self) {
        self.layers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.day_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.discussions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    pub async fn fetch(
        &self,
        valid_time: OffsetDateTime,
        now: OffsetDateTime,
        product: &str,
    ) -> Result<Option<Arc<OutlookLayer>>, String> {
        let candidates = candidates_internal(valid_time, now, product);
        if candidates.is_empty() {
            return Ok(None);
        }
        let day_key = candidates
            .iter()
            .map(|(req, _)| req.url.as_str())
            .collect::<Vec<_>>()
            .join("|");
        if self.is_day_missed(&day_key) {
            return Ok(None);
        }
        let recent = candidates.iter().any(|(req, issued)| {
            req.live || issued.is_some_and(|stamp| stamp > now - time::Duration::days(1))
        });
        let miss_ttl = if recent {
            LIVE_CACHE_TTL
        } else {
            MISS_CACHE_TTL
        };
        let mut fallback: Option<Arc<OutlookLayer>> = None;
        let mut exhausted = true;
        for (request, _) in &candidates {
            match self.fetch_candidate(request, product, miss_ttl).await {
                Ok(Some(layer)) => {
                    if layer.covers(valid_time) {
                        return Ok(Some(layer));
                    }
                    fallback.get_or_insert(layer);
                }
                Ok(None) => {}
                Err(_) => exhausted = false,
            }
        }
        if fallback.is_some() {
            return Ok(fallback);
        }
        if exhausted {
            self.remember_day_miss(
                day_key,
                if recent {
                    LIVE_CACHE_TTL
                } else {
                    DAY_MISS_CACHE_TTL
                },
            );
        }
        Ok(None)
    }

    /// Read the latest issuance of this day and product, including future validity windows.
    pub async fn fetch_latest(
        &self,
        day: u8,
        product: &str,
    ) -> Result<Option<Arc<OutlookLayer>>, String> {
        let spec = product_spec(product);
        if !spec.days.contains(&day) {
            return Ok(None);
        }
        self.fetch_candidate(&live_request(day, spec.key), spec.key, LIVE_CACHE_TTL)
            .await
    }

    /// Fetch and parse SPC's plain-text discussion for Day 1, 2, or 3.
    pub async fn fetch_discussion(
        &self,
        day: u8,
        issued_fallback: Option<String>,
    ) -> Option<OutlookDiscussion> {
        if !(1..=3).contains(&day) {
            return None;
        }
        let now = Instant::now();
        {
            let mut cache = self
                .discussions
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(entry) = cache.get(&day) {
                if entry.expires_at >= now {
                    return entry.discussion.clone();
                }
                cache.remove(&day);
            }
        }
        let url = format!("{BASE}/day{day}otlk.txt");
        let parsed = match self.download(&url).await {
            Ok(Some(bytes)) => {
                let text = String::from_utf8_lossy(&bytes);
                let discussion = parse_spc_discussion(&text, day, issued_fallback);
                self.discussions
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        day,
                        DiscussionCacheEntry {
                            expires_at: Instant::now() + LIVE_CACHE_TTL,
                            discussion: discussion.clone(),
                        },
                    );
                discussion
            }
            Ok(None) => {
                self.discussions
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        day,
                        DiscussionCacheEntry {
                            expires_at: Instant::now() + Duration::from_secs(60),
                            discussion: None,
                        },
                    );
                None
            }
            Err(_) => None,
        };
        parsed
    }

    async fn fetch_candidate(
        &self,
        request: &OutlookRequest,
        product: &str,
        miss_ttl: Duration,
    ) -> Result<Option<Arc<OutlookLayer>>, String> {
        if let Some(cached) = self.cache_get(&request.url) {
            return Ok(cached);
        }
        let Some(bytes) = self.download(&request.url).await? else {
            self.cache_put(&request.url, None, miss_ttl);
            return Ok(None);
        };
        let parsed = parse_outlook(&bytes, &request.url, request.day, &request.label, product)?;
        if !parsed.qualifies_for_client() {
            return Err("the outlook has no valid issuance window".into());
        }
        let layer = Arc::new(parsed);
        let ttl = if request.live {
            LIVE_CACHE_TTL
        } else {
            ARCHIVE_CACHE_TTL
        };
        self.cache_put(&request.url, Some(Arc::clone(&layer)), ttl);
        Ok(Some(layer))
    }

    fn is_day_missed(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut misses = self
            .day_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match misses.get(key) {
            Some(&expires_at) if expires_at >= now => true,
            Some(_) => {
                misses.remove(key);
                false
            }
            None => false,
        }
    }

    fn remember_day_miss(&self, key: String, ttl: Duration) {
        let now = Instant::now();
        let mut misses = self
            .day_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if misses.len() >= CACHE_MAX_ENTRIES {
            misses.retain(|_, expires| *expires >= now);
        }
        if misses.len() >= CACHE_MAX_ENTRIES {
            if let Some(oldest) = misses
                .iter()
                .min_by_key(|(_, expires)| *expires)
                .map(|(k, _)| k.clone())
            {
                misses.remove(&oldest);
            }
        }
        misses.insert(key, now + ttl);
    }

    fn cache_get(&self, url: &str) -> Option<Option<Arc<OutlookLayer>>> {
        let now = Instant::now();
        let mut cache = self.layers.lock().unwrap_or_else(PoisonError::into_inner);
        match cache.get(url) {
            Some(entry) if entry.expires_at >= now => Some(entry.layer.clone()),
            Some(_) => {
                cache.remove(url);
                None
            }
            None => None,
        }
    }

    fn cache_put(&self, url: &str, layer: Option<Arc<OutlookLayer>>, ttl: Duration) {
        let now = Instant::now();
        let mut cache = self.layers.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= CACHE_MAX_ENTRIES {
            cache.retain(|_, entry| entry.expires_at >= now);
        }
        if cache.len() >= CACHE_MAX_ENTRIES {
            if let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, entry)| entry.expires_at)
                .map(|(k, _)| k.clone())
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(
            url.to_owned(),
            CacheEntry {
                expires_at: now + ttl,
                layer,
            },
        );
    }

    async fn download(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        #[cfg(test)]
        if let Some(ref map) = self.responses {
            return Ok(map.get(url).cloned().flatten());
        }
        let response = self
            .client
            .as_ref()
            .map_err(Clone::clone)?
            .get(url)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = response
            .error_for_status()
            .map_err(|error| error.to_string())?;
        crate::http::body(response, MAX_OUTLOOK_BYTES)
            .await
            .map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::format_description::well_known::Rfc3339;

    fn instant(value: &str) -> OffsetDateTime {
        OffsetDateTime::parse(value, &Rfc3339).unwrap()
    }

    fn sample_payload(valid: &str, expire: &str, issue: &str) -> Vec<u8> {
        serde_json::json!({
            "type": "FeatureCollection",
            "features": [
                {
                    "type": "Feature",
                    "geometry": {
                        "type": "MultiPolygon",
                        "coordinates": [[[[-97.0, 38.0], [-93.0, 38.0], [-93.0, 42.0], [-97.0, 42.0], [-97.0, 38.0]]]]
                    },
                    "properties": {
                        "DN": 8, "LABEL": "HIGH", "LABEL2": "High Risk",
                        "stroke": "#CC00CC", "fill": "#EE99EE",
                        "VALID": valid, "EXPIRE": expire, "ISSUE": issue
                    }
                },
                {
                    "type": "Feature",
                    "geometry": {
                        "type": "Polygon",
                        "coordinates": [
                            [[-100.0, 35.0], [-90.0, 35.0], [-90.0, 45.0], [-100.0, 45.0], [-100.0, 35.0]],
                            [[-97.0, 38.0], [-93.0, 38.0], [-93.0, 42.0], [-97.0, 42.0], [-97.0, 38.0]]
                        ]
                    },
                    "properties": {
                        "DN": 3, "LABEL": "MRGL", "LABEL2": "Marginal Risk",
                        "stroke": "#005500", "fill": "#66A366",
                        "VALID": valid, "EXPIRE": expire, "ISSUE": issue
                    }
                }
            ]
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn candidates_respect_convective_day_and_issuance_order() {
        let now = instant("2025-05-14T15:00:00Z");
        assert!(candidates_for(instant("1998-05-20T18:00:00Z"), now, "cat").is_empty());
        assert!(candidates_for(instant("2025-05-20T15:00:00Z"), now, "cat").is_empty());

        let got = candidates_for(instant("2023-03-31T18:00:00Z"), now, "cat");
        let day1: Vec<&OutlookRequest> = got.iter().filter(|c| c.day == 1).collect();
        assert_eq!(day1[0].issued.as_deref(), Some("2023-03-31T16:30:00Z"));
        assert!(day1
            .iter()
            .any(|c| c.url.contains("day1otlk_20230401_0100_cat")));

        let overnight = candidates_for(instant("2023-04-01T06:00:00Z"), now, "cat");
        assert!(overnight[0].url.contains("day1otlk_20230401_0100_cat"));
    }

    #[tokio::test]
    async fn latest_day_returns_its_published_window_even_before_it_starts() {
        let client = OutlookClient {
            client: Err("the test must use the live endpoint cache".into()),
            layers: Mutex::default(),
            day_misses: Mutex::default(),
            discussions: Mutex::default(),
            responses: None,
        };
        let now = instant("2025-05-14T09:00:00Z");
        for (day, product, valid, expires) in [
            (1, "cat", "202505140100", "202505141200"),
            (2, "cat", "202505151200", "202505161200"),
            (3, "prob", "202505161200", "202505171200"),
        ] {
            let request = live_request(day, product);
            let layer = parse_outlook(
                &sample_payload(valid, expires, "202505140100"),
                &request.url,
                day,
                &request.label,
                product,
            )
            .unwrap();
            client.cache_put(&request.url, Some(Arc::new(layer)), LIVE_CACHE_TTL);
            let actual = client.fetch_latest(day, product).await.unwrap().unwrap();
            assert_eq!(
                actual.source_url,
                format!("{BASE}/day{day}otlk_{product}.nolyr.geojson")
            );
            assert_eq!(actual.covers(now), day == 1);
        }
        assert!(client.fetch_latest(3, "torn").await.unwrap().is_none());
    }

    #[test]
    fn parse_orders_severity_preserves_holes_and_formats_window() {
        let payload = sample_payload("202503311630", "202504011200", "202503311619");
        let layer = parse_outlook(&payload, "u", 1, "Day 1 1630Z", "cat").unwrap();
        assert_eq!(layer.valid_from.as_deref(), Some("2025-03-31T16:30:00Z"));
        assert_eq!(layer.valid_to.as_deref(), Some("2025-04-01T12:00:00Z"));
        assert_eq!(layer.issued.as_deref(), Some("2025-03-31T16:19:00Z"));
        let labels: Vec<&str> = layer.areas.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, vec!["MRGL", "HIGH"]);
        assert_eq!(layer.areas[0].rings.len(), 2);
        assert_eq!(layer.areas[0].rings[0].len(), 4);
        assert!(layer.covers(instant("2025-03-31T18:00:00Z")));
        assert!(!layer.covers(instant("2025-04-01T12:00:00Z")));

        let same_day = parse_outlook(
            &sample_payload("202609230000", "202609231200", "202609230000"),
            "u",
            1,
            "Day 1 · 0000Z issuance",
            "cat",
        )
        .unwrap();
        assert!(same_day.subtitle.contains("valid 23 Sep 0000–1200Z"));
    }

    #[test]
    fn defers_styling_past_feature_cap_and_saturates_extreme_dn_ranks() {
        let poly = serde_json::json!({
            "type": "Polygon",
            "coordinates": [[[-98.0, 35.0], [-95.0, 35.0], [-95.0, 37.0], [-98.0, 37.0], [-98.0, 35.0]]]
        });
        let extreme_feature = serde_json::json!({
            "type": "Feature",
            "properties": {
                "DN": i64::MAX,
                "VALID": "202605141200",
                "EXPIRE": "202605151200",
                "ISSUE": "202605141130"
            },
            "geometry": poly
        });

        let mut features = vec![serde_json::Value::Null; MAX_SHAPES_PER_LAYER];
        features.push(extreme_feature.clone());
        let capped_payload =
            serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string();
        let capped_layer =
            parse_outlook(capped_payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
        assert!(capped_layer.areas.is_empty());
        assert_eq!(
            capped_layer.valid_from.as_deref(),
            Some("2026-05-14T12:00:00Z")
        );
        assert_eq!(
            capped_layer.valid_to.as_deref(),
            Some("2026-05-15T12:00:00Z")
        );
        assert_eq!(capped_layer.issued.as_deref(), Some("2026-05-14T11:30:00Z"));
        assert!(!capped_layer.qualifies_for_client());

        // Even when admitted as feature #1, extreme DN saturates cleanly without overflow.
        let admitted_payload =
            serde_json::json!({ "type": "FeatureCollection", "features": [extreme_feature] })
                .to_string();
        let admitted_layer =
            parse_outlook(admitted_payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
        assert_eq!(admitted_layer.areas.len(), 1);
        assert_eq!(admitted_layer.areas[0].rank, i64::MAX);
        assert!(admitted_layer.qualifies_for_client());
    }

    #[tokio::test]
    async fn post_cutoff_timestamps_do_not_preempt_covering_spc_fallback_or_promote_empty_layer() {
        let now = instant("2025-05-14T15:00:00Z");
        let valid_time = instant("2023-03-31T18:00:00Z");
        let cands = candidates_for(valid_time, now, "cat");
        assert!(cands.len() >= 2);

        let poly = serde_json::json!({
            "type": "Polygon",
            "coordinates": [[[-98.0, 35.0], [-95.0, 35.0], [-95.0, 37.0], [-98.0, 37.0], [-98.0, 35.0]]]
        });
        let intact_second = sample_payload("202303311300", "202304011200", "202303311245");

        // 1) 256-feature shape cap: first candidate lacks timestamps in the 256-feature prefix
        // and drops feature #257's HIGH polygon; client must fall through to second candidate.
        let mut shape_capped_features: Vec<serde_json::Value> = (0..MAX_SHAPES_PER_LAYER)
            .map(|_| {
                serde_json::json!({
                    "type": "Feature",
                    "properties": { "DN": 3, "LABEL": "MRGL" },
                    "geometry": poly
                })
            })
            .collect();
        shape_capped_features.push(serde_json::json!({
            "type": "Feature",
            "properties": {
                "DN": 8,
                "LABEL": "HIGH",
                "VALID": "202303311630",
                "EXPIRE": "202304011200",
                "ISSUE": "202303311619"
            },
            "geometry": poly
        }));
        let shape_capped_bytes = serde_json::json!({
            "type": "FeatureCollection",
            "features": shape_capped_features
        })
        .to_string()
        .into_bytes();

        let mut map = HashMap::new();
        map.insert(cands[0].url.clone(), Some(shape_capped_bytes));
        map.insert(cands[1].url.clone(), Some(intact_second.clone()));
        let client = OutlookClient {
            client: Err("mocked".into()),
            layers: Mutex::default(),
            day_misses: Mutex::default(),
            discussions: Mutex::default(),
            responses: Some(map),
        };
        let resolved = client
            .fetch(valid_time, now, "cat")
            .await
            .unwrap()
            .expect("must fall back to second covering candidate");
        assert_eq!(resolved.source_url, cands[1].url);
        assert!(resolved.areas.iter().any(|a| a.label == "HIGH"));
        assert!(client.cache_get(&cands[0].url).is_none());

        // 2) Point-budget truncation on feature #0 followed by feature #1 supplying timestamps.
        let dense_ring: Vec<[f64; 2]> = (0..90_000)
            .map(|i| {
                let angle = (i as f64) * 0.00005;
                [-95.0 + angle.cos(), 36.0 + angle.sin()]
            })
            .collect();
        let point_capped_bytes = serde_json::json!({
            "type": "FeatureCollection",
            "features": [
                {
                    "type": "Feature",
                    "properties": { "DN": 3, "LABEL": "MRGL" },
                    "geometry": {
                        "type": "MultiPolygon",
                        "coordinates": [
                            [&dense_ring], [&dense_ring], [&dense_ring],
                            [&dense_ring], [&dense_ring], [&dense_ring]
                        ]
                    }
                },
                {
                    "type": "Feature",
                    "properties": {
                        "DN": 8,
                        "LABEL": "HIGH",
                        "VALID": "202303311630",
                        "EXPIRE": "202304011200",
                        "ISSUE": "202303311619"
                    },
                    "geometry": poly
                }
            ]
        })
        .to_string()
        .into_bytes();

        let mut point_map = HashMap::new();
        point_map.insert(cands[0].url.clone(), Some(point_capped_bytes));
        point_map.insert(cands[1].url.clone(), Some(intact_second));
        let point_client = OutlookClient {
            client: Err("mocked".into()),
            layers: Mutex::default(),
            day_misses: Mutex::default(),
            discussions: Mutex::default(),
            responses: Some(point_map),
        };
        let point_resolved = point_client
            .fetch(valid_time, now, "cat")
            .await
            .unwrap()
            .expect("point-truncated candidate must yield to intact covering candidate");
        assert_eq!(point_resolved.source_url, cands[1].url);
        assert!(point_client.cache_get(&cands[0].url).is_none());

        // 3) Zero-polygon truncated candidate alone is not promoted or cached as a quiet outlook.
        let mut empty_prefix = vec![serde_json::Value::Null; MAX_SHAPES_PER_LAYER];
        empty_prefix.push(serde_json::json!({
            "type": "Feature",
            "properties": {
                "DN": 8,
                "LABEL": "HIGH",
                "VALID": "202303311630",
                "EXPIRE": "202304011200"
            },
            "geometry": poly
        }));
        let empty_trunc_bytes = serde_json::json!({
            "type": "FeatureCollection",
            "features": empty_prefix
        })
        .to_string()
        .into_bytes();

        let mut only_empty_map = HashMap::new();
        only_empty_map.insert(cands[0].url.clone(), Some(empty_trunc_bytes.clone()));
        only_empty_map.insert(live_request(1, "cat").url, Some(empty_trunc_bytes));
        let empty_client = OutlookClient {
            client: Err("mocked".into()),
            layers: Mutex::default(),
            day_misses: Mutex::default(),
            discussions: Mutex::default(),
            responses: Some(only_empty_map),
        };
        assert!(empty_client
            .fetch(valid_time, now, "cat")
            .await
            .unwrap()
            .is_none());
        assert!(empty_client.fetch_latest(1, "cat").await.is_err());
        assert!(empty_client.day_misses.lock().unwrap().is_empty());
    }
}
