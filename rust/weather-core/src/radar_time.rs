//! NOAA WMS GetCapabilities XML parsing and historical scan selection.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use time::{
    format_description::well_known::Rfc3339, Date, Month, OffsetDateTime, PrimitiveDateTime, Time,
    UtcOffset,
};

const HISTORY: time::Duration = time::Duration::minutes(60);
const TOLERANCE: time::Duration = time::Duration::minutes(10);
const SCAN_TOLERANCE: time::Duration = time::Duration::minutes(20);
const CAPABILITIES_TTL: Duration = Duration::from_secs(45);
const MAX_CAPABILITIES_BYTES: usize = 2 * 1024 * 1024;
const CACHE_LIMIT: usize = 24;

#[derive(Debug)]
pub enum TimeError {
    Missing(String),
    Other(String),
}

impl std::fmt::Display for TimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(msg) | Self::Other(msg) => f.write_str(msg),
        }
    }
}

struct CapEntry {
    endpoint: String,
    expires_at: Instant,
    layers: HashMap<String, Vec<OffsetDateTime>>,
}

fn cap_cache() -> &'static Mutex<VecDeque<CapEntry>> {
    static CACHE: OnceLock<Mutex<VecDeque<CapEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn clear_cache() {
    cap_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

pub fn stamp(value: OffsetDateTime) -> String {
    let utc = value.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        utc.year(),
        u8::from(utc.month()),
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second(),
        utc.millisecond()
    )
}

fn local_name(tag: &str) -> &str {
    tag.rsplit(':').next().unwrap_or(tag)
}

fn attr_value<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq].split_whitespace().last().unwrap_or("");
        let after_eq = rest[eq + 1..].trim_start();
        let quote = after_eq.chars().next()?;
        if quote != '"' && quote != '\'' {
            rest = after_eq;
            continue;
        }
        let inner = &after_eq[1..];
        let end = inner.find(quote)?;
        let value = &inner[..end];
        if name.eq_ignore_ascii_case(key) {
            return Some(value);
        }
        rest = &inner[end + 1..];
    }
    None
}

pub(crate) fn has_xml_unsafe_decl(text: &str, check_entity: bool) -> bool {
    let mut rest = text;
    while let Some(pos) = rest.find('<') {
        let after = &rest.as_bytes()[pos..];
        if after.get(1) == Some(&b'!')
            && ((after.len() >= 9 && after[..9].eq_ignore_ascii_case(b"<!doctype"))
                || (check_entity
                    && after.len() >= 8
                    && after[..8].eq_ignore_ascii_case(b"<!entity")))
        {
            return true;
        }
        rest = &rest[pos + 1..];
    }
    false
}

#[inline]
pub(crate) fn parse_ascii_digits<const N: usize>(bytes: &[u8]) -> Option<u32> {
    const { assert!(N <= 9) };
    if bytes.len() != N {
        return None;
    }
    let mut val = 0u32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val * 10 + u32::from(b - b'0');
    }
    Some(val)
}

#[inline]
pub(crate) fn utc_from_parts(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    nano: u32,
) -> Option<OffsetDateTime> {
    let month = Month::try_from(month).ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let time = Time::from_hms_nano(hour, minute, second, nano).ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_utc())
}

#[inline]
pub(crate) fn parse_ymdhms_bytes(bytes: &[u8], underscore: bool) -> Option<OffsetDateTime> {
    let time_start = if underscore {
        if bytes.len() != 15 || bytes[8] != b'_' {
            return None;
        }
        9
    } else {
        if bytes.len() != 14 {
            return None;
        }
        8
    };
    let year = parse_ascii_digits::<4>(&bytes[0..4])? as i32;
    let month = parse_ascii_digits::<2>(&bytes[4..6])? as u8;
    let day = parse_ascii_digits::<2>(&bytes[6..8])? as u8;
    let hour = parse_ascii_digits::<2>(&bytes[time_start..time_start + 2])? as u8;
    let minute = parse_ascii_digits::<2>(&bytes[time_start + 2..time_start + 4])? as u8;
    let second = parse_ascii_digits::<2>(&bytes[time_start + 4..time_start + 6])? as u8;
    utc_from_parts(year, month, day, hour, minute, second, 0)
}

#[inline]
fn parse_rfc3339_utc_fast(trimmed: &str) -> Option<OffsetDateTime> {
    let b = trimmed.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if matches!(b[10], b'T' | b't')
        && b[13] == b':'
        && b[16] == b':'
        && matches!(b[b.len() - 1], b'Z' | b'z')
    {
        if let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
            parse_ascii_digits::<4>(&b[0..4]),
            parse_ascii_digits::<2>(&b[5..7]),
            parse_ascii_digits::<2>(&b[8..10]),
            parse_ascii_digits::<2>(&b[11..13]),
            parse_ascii_digits::<2>(&b[14..16]),
            parse_ascii_digits::<2>(&b[17..19]),
        ) {
            let frac = &b[19..b.len() - 1];
            let nano = if frac.is_empty() {
                Some(0u32)
            } else if frac.starts_with(b".")
                && frac.len() >= 2
                && frac.len() <= 10
                && frac[1..].iter().all(u8::is_ascii_digit)
            {
                let mut ns = 0u32;
                let mut scale = 100_000_000u32;
                for &d in &frac[1..] {
                    ns += u32::from(d - b'0') * scale;
                    scale /= 10;
                }
                Some(ns)
            } else {
                None
            };
            if let Some(nano) = nano {
                if second <= 59 {
                    return utc_from_parts(
                        year as i32,
                        month as u8,
                        day as u8,
                        hour as u8,
                        minute as u8,
                        second as u8,
                        nano,
                    );
                }
            }
        }
    }
    OffsetDateTime::parse(trimmed, &Rfc3339)
        .ok()
        .map(|dt| dt.to_offset(UtcOffset::UTC))
}

#[inline]
pub(crate) fn sort_and_dedup_scans<T: Ord>(scans: &mut Vec<T>) {
    if !scans.windows(2).all(|w| w[0] < w[1]) {
        scans.sort_unstable();
        scans.dedup();
    }
}

fn parse_times(text: &str) -> Vec<OffsetDateTime> {
    let mut parsed = if text.len() >= 48 {
        Vec::with_capacity(text.len() / 22)
    } else {
        Vec::new()
    };
    for token in text.split(',') {
        if token.contains('/') {
            continue;
        }
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(dt) = parse_rfc3339_utc_fast(trimmed) {
            parsed.push(dt);
        }
    }
    sort_and_dedup_scans(&mut parsed);
    parsed
}

pub fn parse_capabilities(
    payload: &[u8],
) -> Result<HashMap<String, Vec<OffsetDateTime>>, TimeError> {
    if payload.len() > MAX_CAPABILITIES_BYTES {
        return Err(TimeError::Other(
            "radar capabilities exceed the safety limits".into(),
        ));
    }
    let text = std::str::from_utf8(payload)
        .map_err(|_| TimeError::Other("radar service returned invalid capabilities".into()))?;
    struct Frame<'a> {
        tag: &'a str,
        name: Option<String>,
        times: Option<Rc<Vec<OffsetDateTime>>>,
        is_time_dim: bool,
        is_name: bool,
        slice: Option<&'a str>,
        text: String,
    }

    let mut stack: Vec<Frame<'_>> = Vec::with_capacity(16);
    let mut result: HashMap<String, Vec<OffsetDateTime>> = HashMap::new();
    let mut saw_root = false;
    let mut rest = text;
    let invalid_or_unsafe = |remaining: &str| {
        if has_xml_unsafe_decl(remaining, false) {
            TimeError::Other("radar capabilities exceed the safety limits".into())
        } else {
            TimeError::Other("radar service returned invalid capabilities".into())
        }
    };

    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        if !before.is_empty() {
            if let Some(top) = stack.last_mut() {
                if top.is_time_dim || top.is_name {
                    if top.text.is_empty() {
                        if let Some(prev) = top.slice.take() {
                            top.text.reserve(prev.len() + before.len());
                            top.text.push_str(prev);
                            top.text.push_str(before);
                        } else {
                            top.slice = Some(before);
                        }
                    } else {
                        top.text.push_str(before);
                    }
                }
            }
        }
        let after_lt = &rest[lt + 1..];
        if let Some(after_comment) = after_lt.strip_prefix("!--") {
            let Some(end) = after_comment.find("-->") else {
                return Err(invalid_or_unsafe(after_comment));
            };
            if has_xml_unsafe_decl(&after_comment[..end], false) {
                return Err(TimeError::Other(
                    "radar capabilities exceed the safety limits".into(),
                ));
            }
            rest = &after_comment[end + 3..];
            continue;
        }
        if let Some(after_pi) = after_lt.strip_prefix('?') {
            let Some(end) = after_pi.find("?>") else {
                return Err(invalid_or_unsafe(after_pi));
            };
            if has_xml_unsafe_decl(&after_pi[..end], false) {
                return Err(TimeError::Other(
                    "radar capabilities exceed the safety limits".into(),
                ));
            }
            rest = &after_pi[end + 2..];
            continue;
        }
        if after_lt
            .as_bytes()
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"!doctype"))
        {
            return Err(TimeError::Other(
                "radar capabilities exceed the safety limits".into(),
            ));
        }
        let Some(gt) = after_lt.find('>') else {
            return Err(invalid_or_unsafe(after_lt));
        };
        let inside = &after_lt[..gt];
        if inside.len() >= 9 && has_xml_unsafe_decl(inside, false) {
            return Err(TimeError::Other(
                "radar capabilities exceed the safety limits".into(),
            ));
        }
        rest = &after_lt[gt + 1..];
        let trimmed = inside.trim();
        if trimmed.is_empty() {
            return Err(invalid_or_unsafe(rest));
        }
        if let Some(closing) = trimmed.strip_prefix('/') {
            let close_name = local_name(closing.trim());
            let Some(popped) = stack.pop() else {
                return Err(invalid_or_unsafe(rest));
            };
            if popped.tag != close_name {
                return Err(invalid_or_unsafe(rest));
            }
            if popped.is_time_dim {
                let content = popped.slice.unwrap_or(&popped.text);
                if let Some(parent) = stack.last_mut() {
                    parent.times = Some(Rc::new(parse_times(content)));
                }
            } else if popped.is_name {
                let layer_name = popped.slice.unwrap_or(&popped.text).trim();
                if !layer_name.is_empty() {
                    if let Some(parent) = stack.last_mut().filter(|frame| frame.tag == "Layer") {
                        parent.name = Some(local_name(layer_name).to_owned());
                    }
                }
            } else if popped.tag == "Layer" {
                if let Some(name) = popped.name {
                    let times = popped.times.map_or_else(Vec::new, |rc| {
                        Rc::try_unwrap(rc).unwrap_or_else(|r| (*r).clone())
                    });
                    result.insert(name, times);
                }
            }
            continue;
        }
        let (self_closing, body) = match trimmed.strip_suffix('/') {
            Some(b) => (true, b.trim()),
            None => (false, trimmed),
        };
        let mut split = body.splitn(2, char::is_whitespace);
        let raw_tag = split.next().unwrap_or("");
        let attrs = split.next().unwrap_or("");
        let tag = local_name(raw_tag);
        if !saw_root {
            if !matches!(tag, "WMS_Capabilities" | "WMT_MS_Capabilities") {
                return Err(invalid_or_unsafe(rest));
            }
            saw_root = true;
        }
        if self_closing {
            continue;
        }
        let inherited = stack.last().and_then(|f| f.times.as_ref().map(Rc::clone));
        let is_time_dim = matches!(tag, "Dimension" | "Extent")
            && attr_value(attrs, "name").is_some_and(|v| v.eq_ignore_ascii_case("time"));
        let is_name = tag == "Name";
        stack.push(Frame {
            tag,
            name: None,
            times: inherited,
            is_time_dim,
            is_name,
            slice: None,
            text: String::new(),
        });
    }

    if !saw_root || !stack.is_empty() {
        return Err(TimeError::Other(
            "radar service returned invalid capabilities".into(),
        ));
    }
    Ok(result)
}

pub async fn select_time(
    client: &reqwest::Client,
    endpoint: &str,
    layer: &str,
    requested: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<OffsetDateTime, TimeError> {
    let reference = now.to_offset(UtcOffset::UTC);
    let requested = requested.to_offset(UtcOffset::UTC);
    if requested < reference - HISTORY - TOLERANCE
        || requested > reference + time::Duration::minutes(1)
    {
        return Err(TimeError::Other(
            "radar history is available only for the past 60 minutes".into(),
        ));
    }
    let cached = {
        let now_inst = Instant::now();
        cap_cache()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|entry| entry.endpoint == endpoint && entry.expires_at > now_inst)
            .map(|entry| entry.layers.clone())
    };
    let layers = match cached {
        Some(found) => found,
        None => {
            let mut url =
                reqwest::Url::parse(endpoint).map_err(|e| TimeError::Other(e.to_string()))?;
            url.query_pairs_mut().extend_pairs([
                ("service", "WMS"),
                ("version", "1.3.0"),
                ("request", "GetCapabilities"),
            ]);
            let response = client
                .get(url)
                .send()
                .await
                .map_err(|e| TimeError::Other(e.to_string()))?
                .error_for_status()
                .map_err(|e| TimeError::Other(e.to_string()))?;
            let body = crate::http::body(response, MAX_CAPABILITIES_BYTES)
                .await
                .map_err(TimeError::Other)?;
            let parsed = parse_capabilities(&body)?;
            let mut cache = cap_cache().lock().unwrap_or_else(PoisonError::into_inner);
            cache.retain(|entry| entry.endpoint != endpoint);
            if cache.len() >= CACHE_LIMIT {
                cache.pop_front();
            }
            cache.push_back(CapEntry {
                endpoint: endpoint.to_owned(),
                expires_at: Instant::now() + CAPABILITIES_TTL,
                layers: parsed.clone(),
            });
            parsed
        }
    };
    let key = local_name(layer);
    let times = layers.get(key).map(Vec::as_slice).unwrap_or(&[]);
    let selected = times
        .iter()
        .copied()
        .filter(|&scan| scan >= reference - HISTORY && scan <= reference && scan <= requested)
        .max()
        .ok_or_else(|| {
            TimeError::Missing(format!(
                "{layer} advertises no historical scans in the past 60 minutes"
            ))
        })?;
    let current = (reference - requested).abs() <= time::Duration::minutes(2);
    if !current && requested - selected > SCAN_TOLERANCE {
        return Err(TimeError::Missing(format!(
            "{layer} has no advertised scan within 20 minutes before the requested time"
        )));
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_inheritance_namespaces_and_safety_checks() {
        let xml = br#"<WMS_Capabilities xmlns="http://www.opengis.net/wms"><Capability><Layer><Dimension name="time" units="ISO8601" nearestValue="1">2026-10-17T11:39:00Z,2026-10-17T11:41:00Z,not-a-date,2026-10-17T10:00:00Z/2026-10-17T12:00:00Z/PT2M</Dimension><Layer><Name>conus:radar</Name></Layer></Layer></Capability></WMS_Capabilities>"#;
        let parsed = parse_capabilities(xml).unwrap();
        assert_eq!(parsed["radar"].len(), 2);
        assert!(parse_capabilities(b"<!DOCTYPE wms><wms/>").is_err());
        assert!(parse_capabilities(b"<!dOcTyPe wms><wms/>").is_err());
        assert!(parse_capabilities(b"not XML").is_err());
    }

    #[test]
    fn capabilities_fast_utc_and_offset_timestamps_match_rfc3339() {
        let xml = br#"<WMS_Capabilities><Capability><Layer><Name>ns:layer_a</Name><Dimension name="time">2026-10-17t12:00:00.250z,2026-10-17T10:00:00-02:00,2026-10-17T12:00:00Z,2026-10-17T11:30:00Z,2026-02-30T00:00:00Z</Dimension><Layer><Name>ns:child</Name></Layer><Layer><Name>ns:overridden</Name><Dimension name="time">2026-10-17T13:00:00+01:00</Dimension></Layer></Layer></Capability></WMS_Capabilities>"#;
        let parsed = parse_capabilities(xml).unwrap();
        assert_eq!(parsed["layer_a"].len(), 3);
        assert_eq!(stamp(parsed["layer_a"][0]), "2026-10-17T11:30:00.000Z");
        assert_eq!(stamp(parsed["layer_a"][1]), "2026-10-17T12:00:00.000Z");
        assert_eq!(stamp(parsed["layer_a"][2]), "2026-10-17T12:00:00.250Z");
        assert_eq!(parsed["child"], parsed["layer_a"]);
        assert_eq!(stamp(parsed["overridden"][0]), "2026-10-17T12:00:00.000Z");

        for sample in [
            "2016-12-31T23:59:60Z",
            "2026-10-17T12:00:00.1234567899Z",
            "2026-10-17 12:00:00Z",
            "2026-10-17T12:00:00.Z",
        ] {
            assert_eq!(
                parse_rfc3339_utc_fast(sample),
                OffsetDateTime::parse(sample, &Rfc3339)
                    .ok()
                    .map(|dt| dt.to_offset(UtcOffset::UTC)),
                "Rfc3339 parity failed for {sample}"
            );
        }
    }

    #[test]
    fn capabilities_read_times_after_layer_names() {
        let xml = br#"<WMS_Capabilities><Capability><Layer><Name>conus:parent</Name><Dimension name="time">2026-11-13T09:00:00Z,2026-11-13T09:02:00Z</Dimension><Layer><Name>conus:inherited</Name></Layer><Layer><Name>conus:override</Name><Dimension name="time">2026-11-13T09:04:00Z</Dimension></Layer></Layer></Capability></WMS_Capabilities>"#;
        let parsed = parse_capabilities(xml).unwrap();
        assert_eq!(parsed["parent"].len(), 2);
        assert_eq!(parsed["inherited"], parsed["parent"]);
        assert_eq!(stamp(parsed["override"][0]), "2026-11-13T09:04:00.000Z");
    }

    #[tokio::test]
    async fn historical_wms_requests_choose_a_preceding_advertised_scan() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request).unwrap();
            let xml = r#"<WMS_Capabilities><Capability><Layer><Name>radar</Name><Dimension name="time">2026-10-17T11:30:00Z,2026-10-17T11:45:00Z,2026-10-17T11:52:00Z</Dimension></Layer></Capability></WMS_Capabilities>"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                xml.len(),
                xml
            )
            .unwrap();
        });
        let client = reqwest::Client::new();
        let parse = |value| OffsetDateTime::parse(value, &Rfc3339).unwrap();
        let now = parse("2026-10-17T12:00:00Z");
        let selected = select_time(
            &client,
            &endpoint,
            "radar",
            parse("2026-10-17T11:50:00Z"),
            now,
        )
        .await
        .unwrap();
        assert_eq!(selected, parse("2026-10-17T11:45:00Z"));
        let delayed = select_time(
            &client,
            &endpoint,
            "radar",
            parse("2026-10-17T11:44:00Z"),
            now,
        )
        .await
        .unwrap();
        assert_eq!(delayed, parse("2026-10-17T11:30:00Z"));
        assert!(matches!(
            select_time(
                &client,
                &endpoint,
                "radar",
                parse("2026-10-17T11:29:00Z"),
                now
            )
            .await,
            Err(TimeError::Missing(_))
        ));
        server.join().unwrap();
    }

    #[test]
    fn capabilities_handle_split_text_and_unsafe_decl_precedence() {
        let split_xml = br#"<WMS_Capabilities><Capability><Layer><Name>ns:par<!-- c -->ent</Name><Dimension name="time">2026-10-17T11:30:00Z<!-- mid -->,2026-10-17T11:35:00Z</Dimension></Layer></Capability></WMS_Capabilities>"#;
        let parsed = parse_capabilities(split_xml).unwrap();
        assert_eq!(parsed["parent"].len(), 2);
        assert_eq!(stamp(parsed["parent"][0]), "2026-10-17T11:30:00.000Z");
        assert_eq!(stamp(parsed["parent"][1]), "2026-10-17T11:35:00.000Z");

        for unsafe_payload in [
            b"<!-- <!DOCTYPE x> --><WMS_Capabilities/>".as_slice(),
            b"<?xml <!doctype x?><WMS_Capabilities/>".as_slice(),
            b"<!DOCTYPE".as_slice(),
            b"<!-- <!DOCTYPE".as_slice(),
            b"<?pi <!dOcTyPe".as_slice(),
            b"<WMS_Capabilities attr=\"<!DOCTYPE\">".as_slice(),
            b"<><!DOCTYPE x>".as_slice(),
            b"</x><!DOCTYPE x>".as_slice(),
            b"<WMS_Capabilities></Wrong><!DOCTYPE x>".as_slice(),
            b"<html><!DOCTYPE x></html>".as_slice(),
        ] {
            match parse_capabilities(unsafe_payload) {
                Err(TimeError::Other(msg)) => {
                    assert_eq!(msg, "radar capabilities exceed the safety limits");
                }
                other => panic!("expected safety-limit error, got {other:?}"),
            }
        }
    }
}
