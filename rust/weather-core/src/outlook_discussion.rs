//! Parsing and formatting of official NOAA SPC & WPC outlook text discussions.

use crate::format_rfc3339_utc;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

#[inline]
fn memchr(needle: u8, haystack: &[u8]) -> Option<usize> {
    haystack.iter().position(|&b| b == needle)
}

#[inline]
fn memchr2(n1: u8, n2: u8, haystack: &[u8]) -> Option<usize> {
    haystack.iter().position(|&b| b == n1 || b == n2)
}

const MAX_HEADLINE_CHARS: usize = 550;
const MAX_SUMMARY_CHARS: usize = 340;
const MAX_FIRST_SENTENCE_CHARS: usize = 500;
const MAX_SECTION_HEADING_CHARS: usize = 180;
const MAX_SECTION_BODY_CHARS: usize = 11_500;
const MAX_SECTIONS: usize = 16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscussionSection {
    pub heading: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlookDiscussion {
    pub headline: String,
    pub summary: String,
    pub sections: Vec<DiscussionSection>,
    pub issued: Option<String>,
    pub source_url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedWpcDayDiscussion {
    pub day: u8,
    pub valid_from: Option<OffsetDateTime>,
    pub valid_to: Option<OffsetDateTime>,
    pub issued: Option<OffsetDateTime>,
    pub discussion: OutlookDiscussion,
}

struct NormalizedLines<'a> {
    rest: &'a str,
    done: bool,
}

impl<'a> NormalizedLines<'a> {
    #[inline]
    fn new(raw: &'a str) -> Self {
        if raw.is_empty() {
            return Self {
                rest: "",
                done: true,
            };
        }
        let rest = if let Some(stripped) = raw.strip_suffix("\r\n") {
            stripped
        } else if let Some(stripped) = raw.strip_suffix(['\n', '\r']) {
            stripped
        } else {
            raw
        };
        Self { rest, done: false }
    }
}

impl<'a> Iterator for NormalizedLines<'a> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let bytes = self.rest.as_bytes();
        if let Some(pos) = memchr2(b'\n', b'\r', bytes) {
            let line = &self.rest[..pos];
            let skip = if bytes[pos] == b'\r' && bytes.get(pos + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
            self.rest = &self.rest[pos + skip..];
            Some(line)
        } else {
            self.done = true;
            let line = self.rest;
            self.rest = "";
            Some(line)
        }
    }
}

#[inline]
fn find_ascii_case_insensitive(haystack: &[u8], needle_lower: &[u8]) -> Option<usize> {
    if needle_lower.is_empty() {
        return Some(0);
    }
    if haystack.len() < needle_lower.len() {
        return None;
    }
    let first_lo = needle_lower[0];
    let first_hi = first_lo.to_ascii_uppercase();
    let last_start = haystack.len() - needle_lower.len();
    let mut offset = 0;
    while offset <= last_start {
        let rel = if first_lo == first_hi {
            memchr(first_lo, &haystack[offset..=last_start])?
        } else {
            memchr2(first_lo, first_hi, &haystack[offset..=last_start])?
        };
        let pos = offset + rel;
        if haystack[pos + 1..pos + needle_lower.len()].eq_ignore_ascii_case(&needle_lower[1..]) {
            return Some(pos);
        }
        offset = pos + 1;
    }
    None
}

#[inline]
fn starts_with_ascii_case_insensitive(text: &str, prefix_lower: &[u8]) -> bool {
    text.len() >= prefix_lower.len()
        && text.as_bytes()[..prefix_lower.len()].eq_ignore_ascii_case(prefix_lower)
}

pub fn cap_text(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= max_chars {
        return trimmed.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let mut char_count = 0usize;
    let mut keep_end_byte = 0usize;
    let mut exceeded = false;
    for (byte_idx, ch) in trimmed.char_indices() {
        if char_count == max_chars {
            exceeded = true;
            break;
        }
        char_count += 1;
        if char_count == keep {
            keep_end_byte = byte_idx + ch.len_utf8();
        }
    }
    if !exceeded {
        return trimmed.to_owned();
    }
    let kept = &trimmed[..keep_end_byte];
    let cut = match kept.rfind(' ') {
        Some(space)
            if (kept.is_ascii() && space > keep / 2)
                || (!kept.is_ascii() && kept[..space].chars().count() > keep / 2) =>
        {
            space
        }
        _ => keep_end_byte,
    };
    let mut out = String::with_capacity(cut + '…'.len_utf8());
    out.push_str(&trimmed[..cut]);
    out.push('…');
    out
}

fn cap_text_owned(text: String, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.len() == text.len() && text.len() <= max_chars {
        return text;
    }
    cap_text(trimmed, max_chars)
}

fn unwrap_paragraph_slice<S: AsRef<str>>(lines: &[S]) -> String {
    let cap: usize = lines
        .iter()
        .map(|line| line.as_ref().len() + 1)
        .sum::<usize>()
        .min(65_536);
    let mut out = String::with_capacity(cap);
    let mut has_paragraph = false;
    let mut in_paragraph = false;
    for line in lines {
        let mut words = line.as_ref().split_whitespace();
        if let Some(first_word) = words.next() {
            if !in_paragraph {
                if has_paragraph {
                    out.push_str("\n\n");
                }
                in_paragraph = true;
                has_paragraph = true;
            } else {
                out.push(' ');
            }
            out.push_str(first_word);
            for word in words {
                out.push(' ');
                out.push_str(word);
            }
        } else {
            in_paragraph = false;
        }
    }
    out
}

fn unwrap_paragraph_lines<'a>(lines: impl IntoIterator<Item = &'a str>, cap_hint: usize) -> String {
    let mut out = String::with_capacity(cap_hint.min(65_536));
    let mut has_paragraph = false;
    let mut in_paragraph = false;
    for line in lines {
        let mut words = line.split_whitespace();
        if let Some(first_word) = words.next() {
            if !in_paragraph {
                if has_paragraph {
                    out.push_str("\n\n");
                }
                in_paragraph = true;
                has_paragraph = true;
            } else {
                out.push(' ');
            }
            out.push_str(first_word);
            for word in words {
                out.push(' ');
                out.push_str(word);
            }
        } else {
            in_paragraph = false;
        }
    }
    out
}

/// Reflow NOAA 68-column hard-wrapped paragraphs into natural prose paragraphs.
pub fn unwrap_paragraphs(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(65_536));
    let mut has_paragraph = false;
    let mut in_paragraph = false;
    for line in NormalizedLines::new(raw) {
        let mut words = line.split_whitespace();
        if let Some(first_word) = words.next() {
            if !in_paragraph {
                if has_paragraph {
                    out.push_str("\n\n");
                }
                in_paragraph = true;
                has_paragraph = true;
            } else {
                out.push(' ');
            }
            out.push_str(first_word);
            for word in words {
                out.push(' ');
                out.push_str(word);
            }
        } else {
            in_paragraph = false;
        }
    }
    out
}

fn is_abbreviation_ending(prefix: &str) -> bool {
    const ABBREVS: &[&[u8]] = &[
        b"u.s.", b"st.", b"mt.", b"vs.", b"approx.", b"e.g.", b"i.e.", b"a.m.", b"p.m.", b"dr.",
        b"mr.", b"ms.", b"jr.", b"sr.", b"no.", b"fig.", b"est.", b"max.", b"min.", b"ave.",
        b"blvd.", b"hwy.",
    ];
    let bytes = prefix.as_bytes();
    ABBREVS.iter().any(|abbr| {
        bytes.len() >= abbr.len() && bytes[bytes.len() - abbr.len()..].eq_ignore_ascii_case(abbr)
    })
}

fn collapse_whitespace(text: &str) -> Cow<'_, str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Cow::Borrowed("");
    }
    let bytes = trimmed.as_bytes();
    let already_collapsed = bytes.is_ascii()
        && !bytes.iter().any(|&b| b != b' ' && b.is_ascii_whitespace())
        && !bytes.windows(2).any(|w| w == b"  ");
    if already_collapsed {
        return Cow::Borrowed(trimmed);
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut words = trimmed.split_whitespace();
    if let Some(first) = words.next() {
        out.push_str(first);
        for word in words {
            out.push(' ');
            out.push_str(word);
        }
    }
    Cow::Owned(out)
}

/// Extract the first 1-2 complete sentences from unwrapped prose.
pub fn extract_summary_sentences(text: &str, max_chars: usize) -> String {
    let single_space = collapse_whitespace(text);
    if single_space.is_empty() {
        return String::new();
    }
    let bytes = single_space.as_bytes();
    let mut sentence_ends = [0usize; 2];
    let mut end_count = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        if matches!(ch, b'.' | b'!' | b'?') {
            let prev_digit = i > 0 && bytes[i - 1].is_ascii_digit();
            let next_digit = i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit();
            let decimal_dot = ch == b'.' && prev_digit && next_digit;
            let ellipsis = ch == b'.'
                && ((i + 1 < bytes.len() && bytes[i + 1] == b'.')
                    || (i > 0 && bytes[i - 1] == b'.'));
            let end_pos = i + 1;
            let at_boundary = end_pos == bytes.len() || bytes[end_pos] == b' ';
            if !decimal_dot && !ellipsis && at_boundary {
                let prefix = &single_space[..end_pos];
                if !is_abbreviation_ending(prefix) {
                    sentence_ends[end_count] = end_pos;
                    end_count += 1;
                    if end_count == 2 {
                        break;
                    }
                }
            }
        }
        i += 1;
    }
    if end_count > 0 {
        let first_end = sentence_ends[0];
        if end_count == 2 {
            let second_end = sentence_ends[1];
            if single_space[..second_end].len() <= max_chars
                || single_space[..second_end].chars().count() <= max_chars
            {
                return single_space[..second_end].to_owned();
            }
        }
        if single_space[..first_end].len() <= MAX_FIRST_SENTENCE_CHARS
            || single_space[..first_end].chars().count() <= MAX_FIRST_SENTENCE_CHARS
        {
            return single_space[..first_end].to_owned();
        }
    }
    cap_text(&single_space, max_chars)
}

fn extract_pre_text_cow(raw: &str) -> Cow<'_, str> {
    let raw_bytes = raw.as_bytes();
    let content = if let Some(start) = find_ascii_case_insensitive(raw_bytes, b"<pre") {
        let after_tag = memchr(b'>', &raw_bytes[start..]).map_or(start, |gt| start + gt + 1);
        let end = find_ascii_case_insensitive(&raw_bytes[after_tag..], b"</pre>")
            .map_or(raw.len(), |rel| after_tag + rel);
        &raw[after_tag..end]
    } else {
        raw
    };
    let content_bytes = content.as_bytes();
    let stripped: Cow<'_, str> = if let Some(first_lt) = memchr(b'<', content_bytes) {
        let mut buf = String::with_capacity(content.len());
        buf.push_str(&content[..first_lt]);
        let mut pos = first_lt + 1;
        let mut in_tag = true;
        while pos < content_bytes.len() {
            if in_tag {
                if let Some(gt) = memchr(b'>', &content_bytes[pos..]) {
                    pos += gt + 1;
                    in_tag = false;
                } else {
                    break;
                }
            } else if let Some(lt) = memchr(b'<', &content_bytes[pos..]) {
                buf.push_str(&content[pos..pos + lt]);
                pos += lt + 1;
                in_tag = true;
            } else {
                buf.push_str(&content[pos..]);
                break;
            }
        }
        Cow::Owned(buf)
    } else {
        Cow::Borrowed(content)
    };
    if memchr(b'&', stripped.as_bytes()).is_none() {
        return stripped;
    }
    let mut text = stripped.into_owned();
    for (entity, replacement) in [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&nbsp;", " "),
    ] {
        if text.contains(entity) {
            text = text.replace(entity, replacement);
        }
    }
    Cow::Owned(text)
}

/// Strip minimal HTML wrapper tags from WPC discussion pages.
pub fn extract_pre_text(raw: &str) -> String {
    extract_pre_text_cow(raw).into_owned()
}

fn parse_month(token: &str) -> Option<Month> {
    if token.eq_ignore_ascii_case("jan") || token.eq_ignore_ascii_case("january") {
        Some(Month::January)
    } else if token.eq_ignore_ascii_case("feb") || token.eq_ignore_ascii_case("february") {
        Some(Month::February)
    } else if token.eq_ignore_ascii_case("mar") || token.eq_ignore_ascii_case("march") {
        Some(Month::March)
    } else if token.eq_ignore_ascii_case("apr") || token.eq_ignore_ascii_case("april") {
        Some(Month::April)
    } else if token.eq_ignore_ascii_case("may") {
        Some(Month::May)
    } else if token.eq_ignore_ascii_case("jun") || token.eq_ignore_ascii_case("june") {
        Some(Month::June)
    } else if token.eq_ignore_ascii_case("jul") || token.eq_ignore_ascii_case("july") {
        Some(Month::July)
    } else if token.eq_ignore_ascii_case("aug") || token.eq_ignore_ascii_case("august") {
        Some(Month::August)
    } else if token.eq_ignore_ascii_case("sep")
        || token.eq_ignore_ascii_case("sept")
        || token.eq_ignore_ascii_case("september")
    {
        Some(Month::September)
    } else if token.eq_ignore_ascii_case("oct") || token.eq_ignore_ascii_case("october") {
        Some(Month::October)
    } else if token.eq_ignore_ascii_case("nov") || token.eq_ignore_ascii_case("november") {
        Some(Month::November)
    } else if token.eq_ignore_ascii_case("dec") || token.eq_ignore_ascii_case("december") {
        Some(Month::December)
    } else {
        None
    }
}

fn tz_offset_hours(tz: &str) -> Option<i8> {
    if tz.eq_ignore_ascii_case("UTC")
        || tz.eq_ignore_ascii_case("GMT")
        || tz.eq_ignore_ascii_case("Z")
    {
        Some(0)
    } else if tz.eq_ignore_ascii_case("EST") || tz.eq_ignore_ascii_case("CDT") {
        Some(-5)
    } else if tz.eq_ignore_ascii_case("EDT") || tz.eq_ignore_ascii_case("AST") {
        Some(-4)
    } else if tz.eq_ignore_ascii_case("CST") || tz.eq_ignore_ascii_case("MDT") {
        Some(-6)
    } else if tz.eq_ignore_ascii_case("MST") || tz.eq_ignore_ascii_case("PDT") {
        Some(-7)
    } else if tz.eq_ignore_ascii_case("PST") || tz.eq_ignore_ascii_case("AKDT") {
        Some(-8)
    } else if tz.eq_ignore_ascii_case("AKST") {
        Some(-9)
    } else {
        None
    }
}

/// Parse NWS bulletin header timestamp lines like `1159 PM CST Tue Nov 24 2026`.
pub fn parse_nws_local_time(line: &str) -> Option<OffsetDateTime> {
    if !line
        .trim_start()
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    let mut it = line.split_whitespace();
    let tokens = [
        it.next()?,
        it.next()?,
        it.next()?,
        it.next()?,
        it.next()?,
        it.next()?,
        it.next()?,
    ];
    if it.next().is_some() {
        return None;
    }
    let hhmm = tokens[0];
    if !(3..=4).contains(&hhmm.len()) || !hhmm.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let split = hhmm.len() - 2;
    let mut hour: u8 = hhmm[..split].parse().ok()?;
    let minute: u8 = hhmm[split..].parse().ok()?;
    if tokens[1].eq_ignore_ascii_case("AM") {
        if hour == 12 {
            hour = 0;
        }
    } else if tokens[1].eq_ignore_ascii_case("PM") {
        if hour != 12 {
            hour = hour.checked_add(12)?;
        }
    } else {
        return None;
    }
    let offset_hours = tz_offset_hours(tokens[2])?;
    let month = parse_month(tokens[4])?;
    let day: u8 = tokens[5].parse().ok()?;
    let year: i32 = tokens[6].parse().ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let time = Time::from_hms(hour, minute, 0).ok()?;
    let offset = UtcOffset::from_hms(offset_hours, 0, 0).ok()?;
    Some(
        PrimitiveDateTime::new(date, time)
            .assume_offset(offset)
            .to_offset(UtcOffset::UTC),
    )
}

fn parse_wpc_valid_endpoint(part: &str) -> Option<OffsetDateTime> {
    let mut it = part.split_whitespace();
    let t0 = it.next()?;
    let t1 = it.next()?;
    let t2 = it.next()?;
    let t3 = it.next()?;
    let t4 = it.next();
    if it.next().is_some() {
        return None;
    }
    let z_token = t0.trim_end_matches('Z').trim_end_matches('z');
    let (hour, minute): (u8, u8) = match z_token.len() {
        1 | 2 => (z_token.parse().ok()?, 0),
        4 if z_token.is_ascii() => (z_token[..2].parse().ok()?, z_token[2..].parse().ok()?),
        _ => return None,
    };
    let (month_tok, day_tok, year_tok) = match t4 {
        Some(y) => (t2, t3, y),
        None => (t1, t2, t3),
    };
    let month = parse_month(month_tok)?;
    let day: u8 = day_tok.parse().ok()?;
    let year: i32 = year_tok.parse().ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let time = Time::from_hms(hour, minute, 0).ok()?;
    Some(OffsetDateTime::new_utc(date, time))
}

/// Parse `Valid 12Z Wed Nov 25 2026 - 12Z Thu Nov 26 2026`.
pub fn parse_wpc_valid_range(line: &str) -> Option<(OffsetDateTime, OffsetDateTime)> {
    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix("Valid ")
        .or_else(|| trimmed.strip_prefix("VALID "))?;
    let (left, right) = rest.split_once(" - ")?;
    Some((
        parse_wpc_valid_endpoint(left)?,
        parse_wpc_valid_endpoint(right)?,
    ))
}

fn is_spc_signature_line(trimmed: &str) -> bool {
    if trimmed == "$$" || !trimmed.starts_with("..") {
        return false;
    }
    if let Some(after) = trimmed[2..].find("..") {
        let name = trimmed[2..2 + after].trim();
        let rest = trimmed[2 + after + 2..].trim();
        return !name.is_empty() && (rest.is_empty() || rest.contains('/'));
    }
    false
}

fn push_section_slice(sections: &mut Vec<DiscussionSection>, heading: String, body_lines: &[&str]) {
    if sections.len() >= MAX_SECTIONS {
        return;
    }
    let body = unwrap_paragraph_slice(body_lines);
    let heading = cap_text_owned(heading, MAX_SECTION_HEADING_CHARS);
    if !heading.is_empty() && !body.is_empty() {
        sections.push(DiscussionSection {
            heading,
            body: cap_text_owned(body, MAX_SECTION_BODY_CHARS),
        });
    }
}

fn push_section(sections: &mut Vec<DiscussionSection>, heading: String, raw_body: &str) {
    if sections.len() >= MAX_SECTIONS {
        return;
    }
    let body = unwrap_paragraphs(raw_body);
    let heading = cap_text_owned(heading, MAX_SECTION_HEADING_CHARS);
    if !heading.is_empty() && !body.is_empty() {
        sections.push(DiscussionSection {
            heading,
            body: cap_text_owned(body, MAX_SECTION_BODY_CHARS),
        });
    }
}

/// Parse an SPC Day 1/2/3 plain-text convective outlook (`day{1,2,3}otlk.txt`).
pub fn parse_spc_discussion(
    raw: &str,
    day: u8,
    issued_fallback: Option<String>,
) -> Option<OutlookDiscussion> {
    let mut issued: Option<OffsetDateTime> = None;
    let mut lines: Vec<&str> = Vec::with_capacity((raw.len() / 48 + 8).min(4_096));
    for line in NormalizedLines::new(raw) {
        let trimmed = line.trim();
        if trimmed == "$$" || is_spc_signature_line(trimmed) {
            break;
        }
        if issued.is_none() {
            issued = parse_nws_local_time(trimmed);
        }
        lines.push(line);
    }

    let mut headline = String::new();
    let mut summary = String::new();
    let mut sections: Vec<DiscussionSection> = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_body: Vec<&str> = Vec::new();
    let mut header_parts: Vec<&str> = Vec::with_capacity(4);

    let mut idx = 0;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.starts_with("...") && !trimmed.starts_with("....") {
            if let Some(heading) = current_heading.take() {
                if heading.eq_ignore_ascii_case("SUMMARY") {
                    summary = unwrap_paragraph_slice(&current_body);
                } else {
                    push_section_slice(&mut sections, heading, &current_body);
                }
                current_body.clear();
            }

            header_parts.clear();
            header_parts.push(trimmed);
            while !lines[idx].trim().ends_with("...") && idx + 1 < lines.len() {
                let next_trimmed = lines[idx + 1].trim();
                if next_trimmed.is_empty() || next_trimmed.starts_with("...") {
                    break;
                }
                idx += 1;
                header_parts.push(next_trimmed);
                if next_trimmed.ends_with("...") {
                    break;
                }
            }
            let joined = header_parts.join(" ");
            let label = joined.trim_matches('.').trim();
            if headline.is_empty() && !label.eq_ignore_ascii_case("SUMMARY") {
                headline = unwrap_paragraphs(label);
            } else {
                current_heading = Some(label.to_owned());
            }
        } else if current_heading.is_some() {
            current_body.push(lines[idx]);
        }
        idx += 1;
    }
    if let Some(heading) = current_heading {
        if heading.eq_ignore_ascii_case("SUMMARY") {
            summary = unwrap_paragraph_slice(&current_body);
        } else {
            push_section_slice(&mut sections, heading, &current_body);
        }
    }

    if summary.is_empty() {
        summary = sections
            .first()
            .map(|section| extract_summary_sentences(&section.body, MAX_SUMMARY_CHARS))
            .unwrap_or_else(|| headline.clone());
    }
    if headline.is_empty() && summary.is_empty() {
        return None;
    }
    Some(OutlookDiscussion {
        headline: cap_text_owned(headline, MAX_HEADLINE_CHARS),
        summary: cap_text_owned(summary, 1_450),
        sections,
        issued: issued.map(format_rfc3339_utc).or(issued_fallback),
        source_url: format!("https://www.spc.noaa.gov/products/outlook/day{day}otlk.html"),
    })
}

fn is_wpc_forecaster_line(trimmed: &str) -> bool {
    if is_spc_signature_line(trimmed) {
        return true;
    }
    if trimmed.is_empty()
        || trimmed.len() > 36
        || trimmed
            .bytes()
            .any(|b| matches!(b, b'.' | b',' | b':' | b'!' | b'?') || b.is_ascii_digit())
    {
        return false;
    }
    let mut count = 0usize;
    for word in trimmed.split_whitespace() {
        count += 1;
        if count > 3 || !word.bytes().next().is_some_and(|b| b.is_ascii_uppercase()) {
            return false;
        }
    }
    count > 0
}

fn trimmed_block_end(lines: &[&str]) -> usize {
    let mut end = lines.len();
    while end > 0 {
        let trimmed = lines[end - 1].trim();
        if trimmed.is_empty()
            || trimmed == "$$"
            || trimmed.starts_with("Day 1 threat area:")
            || trimmed.starts_with("Day 2 threat area:")
            || trimmed.starts_with("Day 3 threat area:")
            || trimmed.contains("epoints.txt")
        {
            end -= 1;
            continue;
        }
        let preceded_by_blank = end
            .checked_sub(2)
            .is_some_and(|i| lines[i].trim().is_empty());
        if preceded_by_blank && is_wpc_forecaster_line(trimmed) {
            end -= 1;
            continue;
        }
        break;
    }
    end
}

fn looks_like_wpc_risk_headline(text: &str) -> bool {
    let bytes = text.as_bytes();
    find_ascii_case_insensitive(bytes, b"risk of excessive rainfall").is_some()
        || find_ascii_case_insensitive(bytes, b"less than 5 percent").is_some()
        || find_ascii_case_insensitive(bytes, b"less than 5%").is_some()
}

fn parse_wpc_day_block(
    day: u8,
    block_lines: &[&str],
    issued: Option<OffsetDateTime>,
    source_url: &str,
) -> Option<ParsedWpcDayDiscussion> {
    let mut valid_from = None;
    let mut valid_to = None;
    let mut body_start = 0;
    for (idx, line) in block_lines.iter().take(6).enumerate() {
        if let Some((vf, vt)) = parse_wpc_valid_range(line) {
            valid_from = Some(vf);
            valid_to = Some(vt);
            body_start = idx + 1;
            break;
        }
    }

    let body_slice = &block_lines[body_start..];
    let lines = &body_slice[..trimmed_block_end(body_slice)];

    let mut headline = String::new();
    let mut sections: Vec<DiscussionSection> = Vec::new();
    let mut general_lines: Vec<&str> = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_body: Vec<&str> = Vec::new();
    let mut header_parts: Vec<&str> = Vec::with_capacity(4);

    let mut idx = 0;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.starts_with("...") && !trimmed.starts_with("....") {
            header_parts.clear();
            header_parts.push(trimmed);
            while idx + 1 < lines.len() {
                let current = lines[idx].trim();
                if current.len() > 3 && current.ends_with("...") {
                    break;
                }
                let next_trimmed = lines[idx + 1].trim();
                if next_trimmed.is_empty() || next_trimmed.starts_with("...") {
                    break;
                }
                idx += 1;
                header_parts.push(next_trimmed);
                if next_trimmed.ends_with("...") || next_trimmed.ends_with('.') {
                    break;
                }
            }
            let joined = header_parts.join(" ");
            let stripped = joined
                .trim_start_matches('.')
                .trim_end_matches("...")
                .trim_end_matches('.')
                .trim();
            if headline.is_empty() && looks_like_wpc_risk_headline(stripped) {
                headline = unwrap_paragraphs(stripped);
            } else {
                if !general_lines.is_empty() {
                    push_section_slice(&mut sections, "Overview".into(), &general_lines);
                    general_lines.clear();
                }
                if let Some(heading) = current_heading.take() {
                    push_section_slice(&mut sections, heading, &current_body);
                    current_body.clear();
                }
                current_heading = Some(stripped.to_owned());
            }
        } else if current_heading.is_some() {
            current_body.push(lines[idx]);
        } else {
            general_lines.push(lines[idx]);
        }
        idx += 1;
    }

    if let Some(heading) = current_heading {
        push_section_slice(&mut sections, heading, &current_body);
    } else if !general_lines.is_empty() {
        let general_unwrapped = unwrap_paragraph_slice(&general_lines);
        if !general_unwrapped.is_empty() {
            let remaining = if let Some((first_para, rest)) = general_unwrapped.split_once("\n\n") {
                if headline.is_empty() && looks_like_wpc_risk_headline(first_para) {
                    headline = first_para.to_owned();
                    rest
                } else {
                    general_unwrapped.as_str()
                }
            } else if headline.is_empty() && looks_like_wpc_risk_headline(&general_unwrapped) {
                headline = general_unwrapped;
                ""
            } else {
                general_unwrapped.as_str()
            };
            if !remaining.is_empty() {
                push_section(&mut sections, "Discussion".into(), remaining);
            }
        }
    }

    if headline.is_empty() && sections.is_empty() {
        return None;
    }
    let summary = sections
        .first()
        .map(|section| extract_summary_sentences(&section.body, MAX_SUMMARY_CHARS))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| headline.clone());
    Some(ParsedWpcDayDiscussion {
        day,
        valid_from,
        valid_to,
        issued,
        discussion: OutlookDiscussion {
            headline: cap_text_owned(headline, MAX_HEADLINE_CHARS),
            summary: cap_text_owned(summary, 1_450),
            sections,
            issued: issued.map(format_rfc3339_utc),
            source_url: source_url.to_owned(),
        },
    })
}

fn day_heading(trimmed: &str) -> Option<u8> {
    if trimmed.eq_ignore_ascii_case("day 1") {
        Some(1)
    } else if trimmed.eq_ignore_ascii_case("day 2") {
        Some(2)
    } else if trimmed.eq_ignore_ascii_case("day 3") {
        Some(3)
    } else {
        None
    }
}

/// Parse all Day 1-3 blocks from WPC `QPFERD` plain text or HTML wrapper.
pub fn parse_wpc_qpferd(raw: &str) -> HashMap<u8, ParsedWpcDayDiscussion> {
    let text = extract_pre_text_cow(raw);
    let mut issued: Option<OffsetDateTime> = None;
    let lines: Vec<&str> = NormalizedLines::new(&text).collect();
    for line in lines.iter().take(20) {
        if issued.is_none() {
            issued = parse_nws_local_time(line.trim());
        }
    }

    let mut markers: Vec<(usize, Option<u8>)> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if let Some(day) = day_heading(trimmed) {
            markers.push((idx, Some(day)));
        } else if starts_with_ascii_case_insensitive(trimmed, b"day 4")
            || starts_with_ascii_case_insensitive(trimmed, b"day 1 threat area:")
            || trimmed == "$$"
        {
            markers.push((idx, None));
        }
    }

    let mut out = HashMap::new();
    for pos in 0..markers.len() {
        let (start_idx, Some(day)) = markers[pos] else {
            continue;
        };
        let end_idx = markers.get(pos + 1).map_or(lines.len(), |&(i, _)| i);
        let source_url = format!("https://www.wpc.ncep.noaa.gov/qpf/ero.php?opt=curr&day={day}");
        if let Some(parsed) =
            parse_wpc_day_block(day, &lines[start_idx + 1..end_idx], issued, &source_url)
        {
            out.insert(day, parsed);
        }
    }
    out
}

/// Parse a single WPC `ero.php` page (`opt=prev&day=1` or `opt=curr&day=N`).
pub fn parse_wpc_ero_page(raw: &str, day: u8, source_url: &str) -> Option<ParsedWpcDayDiscussion> {
    let text = extract_pre_text_cow(raw);
    let lines: Vec<&str> = NormalizedLines::new(&text).collect();
    let mut issued: Option<OffsetDateTime> = None;
    let mut start_idx = None;
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if issued.is_none() {
            issued = parse_nws_local_time(trimmed);
        }
        if day_heading(trimmed) == Some(day) {
            start_idx = Some(idx + 1);
            break;
        }
    }
    let start = start_idx?;
    parse_wpc_day_block(day, &lines[start..], issued, source_url)
}

#[derive(Clone, Debug)]
struct QpfhsdSection<'a> {
    heading: String,
    days: [bool; 3],
    day_label: Option<String>,
    callout: Option<String>,
    body_lines: Vec<Cow<'a, str>>,
}

fn parse_qpfhsd_day_tag(trimmed: &str) -> Option<([bool; 3], String)> {
    let clean = trimmed.trim_end_matches('.').trim_end_matches(':').trim();
    if clean.is_empty() || clean.len() > 40 {
        return None;
    }
    let bytes = clean.as_bytes();
    if find_ascii_case_insensitive(bytes, b"day").is_none()
        || find_ascii_case_insensitive(bytes, b"day 4").is_some()
        || find_ascii_case_insensitive(bytes, b"day 5").is_some()
        || memchr(b'%', bytes).is_some()
    {
        return None;
    }
    let has1 = memchr(b'1', bytes).is_some();
    let has2 = memchr(b'2', bytes).is_some();
    let has3 = memchr(b'3', bytes).is_some();
    let days = if has1 && has3 {
        [true, true, true]
    } else if has1 && has2 {
        [true, true, false]
    } else if has2 && has3 {
        [false, true, true]
    } else if has1 {
        [true, false, false]
    } else if has2 {
        [false, true, false]
    } else if has3 {
        [false, false, true]
    } else {
        return None;
    };
    let mut label = clean.to_owned();
    for (pat, rep) in [("1-2", "1–2"), ("2-3", "2–3"), ("1-3", "1–3")] {
        if label.contains(pat) {
            label = label.replace(pat, rep);
        }
    }
    Some((days, label))
}

/// Parse WPC Probabilistic Heavy Snow and Icing Discussion (`QPFHSD`).
pub fn parse_wpc_qpfhsd(
    raw: &str,
    day: Option<u8>,
    source_url: &str,
) -> Option<(
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
    OutlookDiscussion,
)> {
    let text = extract_pre_text_cow(raw);
    let all_lines: Vec<&str> = NormalizedLines::new(&text).collect();
    let mut issued: Option<OffsetDateTime> = None;
    let mut valid_from: Option<OffsetDateTime> = None;
    let mut valid_to: Option<OffsetDateTime> = None;
    let mut body_start = 0;

    for (idx, line) in all_lines.iter().take(24).enumerate() {
        let trimmed = line.trim();
        if issued.is_none() {
            issued = parse_nws_local_time(trimmed);
        }
        if let Some((vf, vt)) = parse_wpc_valid_range(trimmed) {
            valid_from = Some(vf);
            valid_to = Some(vt);
            body_start = idx + 1;
            break;
        }
    }

    let body_slice = &all_lines[body_start..];
    let lines = &body_slice[..trimmed_block_end(body_slice)];

    let mut parsed_sections: Vec<QpfhsdSection<'_>> = Vec::new();
    let mut general_lines: Vec<&str> = Vec::new();
    let mut current: Option<QpfhsdSection<'_>> = None;
    let mut parts: Vec<&str> = Vec::with_capacity(4);

    let mut idx = 0;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.starts_with("...") && !trimmed.starts_with("....") {
            parts.clear();
            parts.push(trimmed);
            while idx + 1 < lines.len() {
                let cur = lines[idx].trim();
                if cur.len() > 3 && cur.ends_with("...") {
                    break;
                }
                let next_t = lines[idx + 1].trim();
                if next_t.is_empty() || next_t.starts_with("...") {
                    break;
                }
                idx += 1;
                parts.push(next_t);
                if next_t.ends_with("...") {
                    break;
                }
            }
            let stripped = unwrap_paragraphs(
                parts
                    .join(" ")
                    .trim_start_matches('.')
                    .trim_end_matches("...")
                    .trim_end_matches('.')
                    .trim(),
            );
            let is_callout = current.as_ref().is_some_and(|sec| {
                sec.body_lines.is_empty() && (sec.day_label.is_some() || stripped.len() > 64)
            });
            if is_callout {
                if let Some(sec) = current.as_mut() {
                    if sec.callout.is_none() {
                        sec.callout = Some(stripped.clone());
                    }
                    sec.body_lines.push(Cow::Owned(stripped));
                    sec.body_lines.push(Cow::Borrowed(""));
                }
            } else {
                if let Some(prev) = current.take() {
                    parsed_sections.push(prev);
                } else if !general_lines.is_empty() {
                    let body = unwrap_paragraph_slice(&general_lines);
                    if !body.is_empty() {
                        parsed_sections.push(QpfhsdSection {
                            heading: "Overview".into(),
                            days: [true, true, true],
                            day_label: None,
                            callout: None,
                            body_lines: vec![Cow::Owned(body)],
                        });
                    }
                    general_lines.clear();
                }
                current = Some(QpfhsdSection {
                    heading: stripped,
                    days: [true, true, true],
                    day_label: None,
                    callout: None,
                    body_lines: Vec::new(),
                });
            }
        } else if let Some(sec) = current.as_mut() {
            if sec.body_lines.is_empty() {
                if trimmed.is_empty() {
                    idx += 1;
                    continue;
                }
                if sec.day_label.is_none() {
                    if let Some((days, label)) = parse_qpfhsd_day_tag(trimmed) {
                        sec.days = days;
                        sec.day_label = Some(label);
                        idx += 1;
                        continue;
                    }
                }
            }
            sec.body_lines.push(Cow::Borrowed(lines[idx]));
        } else {
            general_lines.push(lines[idx]);
        }
        idx += 1;
    }
    if let Some(prev) = current.take() {
        parsed_sections.push(prev);
    } else if !general_lines.is_empty() {
        let body = unwrap_paragraph_slice(&general_lines);
        if !body.is_empty() {
            parsed_sections.push(QpfhsdSection {
                heading: "Discussion".into(),
                days: [true, true, true],
                day_label: None,
                callout: None,
                body_lines: vec![Cow::Owned(body)],
            });
        }
    }

    let day_idx = day.and_then(|d| (1..=3).contains(&d).then_some((d - 1) as usize));
    let selected: Vec<&QpfhsdSection<'_>> = match day_idx {
        Some(di) => {
            let matching: Vec<&QpfhsdSection<'_>> =
                parsed_sections.iter().filter(|sec| sec.days[di]).collect();
            if matching.is_empty() {
                parsed_sections.iter().collect()
            } else {
                matching
            }
        }
        None => parsed_sections.iter().collect(),
    };

    let mut sections: Vec<DiscussionSection> = Vec::new();
    let mut headline = String::new();
    let mut region_names: Vec<&str> = Vec::new();
    for sec in selected {
        let heading = match &sec.day_label {
            Some(label) => format!("{} ({label})", sec.heading),
            None => sec.heading.clone(),
        };
        if headline.is_empty() {
            if let Some(callout) = &sec.callout {
                headline = callout.clone();
            }
        }
        region_names.push(sec.heading.as_str());
        if sections.len() < MAX_SECTIONS {
            let cap_hint: usize = sec.body_lines.iter().map(|line| line.len() + 1).sum();
            let body = unwrap_paragraph_lines(
                sec.body_lines.iter().flat_map(|line| {
                    if line.is_empty() {
                        NormalizedLines {
                            rest: "",
                            done: false,
                        }
                    } else {
                        NormalizedLines::new(line.as_ref())
                    }
                }),
                cap_hint,
            );
            let capped_heading = cap_text_owned(heading, MAX_SECTION_HEADING_CHARS);
            if !capped_heading.is_empty() && !body.is_empty() {
                sections.push(DiscussionSection {
                    heading: capped_heading,
                    body: cap_text_owned(body, MAX_SECTION_BODY_CHARS),
                });
            }
        }
    }
    if sections.is_empty() {
        return None;
    }
    if headline.is_empty() && !region_names.is_empty() {
        headline = format!(
            "Heavy snow and icing discussion: {}",
            region_names.join("; ")
        );
    }
    let summary = sections
        .first()
        .map(|sec| extract_summary_sentences(&sec.body, MAX_SUMMARY_CHARS))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| headline.clone());
    Some((
        valid_from,
        valid_to,
        OutlookDiscussion {
            headline: cap_text_owned(headline, MAX_HEADLINE_CHARS),
            summary: cap_text_owned(summary, 1_450),
            sections,
            issued: issued.map(format_rfc3339_utc),
            source_url: source_url.to_owned(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spc_day1_summary_headline_and_regional_sections() {
        let sample = "\
ZCZC SPCSWODY1 ALL
ACUS01 KWNS 250559
SPC AC 250559

Day 1 Convective Outlook\x20\x20
NWS Storm Prediction Center Norman OK
1159 PM CST Tue Nov 24 2026

Valid 251200Z - 261200Z

...THERE IS A SLIGHT RISK OF SEVERE THUNDERSTORMS ACROSS THE FLORIDA
KEYS AND FAR SOUTHERN FLORIDA PENINSULA...

...SUMMARY...
Isolated severe storms capable of damaging winds and tornadoes or
waterspouts appear possible over the Florida Keys and southern
Florida peninsula today.

...Synopsis...
Late-evening water-vapor imagery reveals an upper low over the
southern Plains drifting east.

...Florida Keys/southern FL peninsula...
As of 05:30 UTC, imagery already shows mid-level rotation.

..Moore/Dean.. 11/25/2026

$$";
        let got = parse_spc_discussion(sample, 1, None).unwrap();
        assert_eq!(
            got.headline,
            "THERE IS A SLIGHT RISK OF SEVERE THUNDERSTORMS ACROSS THE FLORIDA KEYS AND FAR SOUTHERN FLORIDA PENINSULA"
        );
        assert_eq!(
            got.summary,
            "Isolated severe storms capable of damaging winds and tornadoes or waterspouts appear possible over the Florida Keys and southern Florida peninsula today."
        );
        assert_eq!(got.issued.as_deref(), Some("2026-11-25T05:59:00Z"));
        assert_eq!(got.sections.len(), 2);
        assert_eq!(got.sections[0].heading, "Synopsis");
        assert_eq!(
            got.sections[1].heading,
            "Florida Keys/southern FL peninsula"
        );
        assert_eq!(
            got.source_url,
            "https://www.spc.noaa.gov/products/outlook/day1otlk.html"
        );
    }

    #[test]
    fn parses_spc_quiet_day_without_trailing_signature() {
        let sample = "\
Day 3 Convective Outlook\x20\x20
NWS Storm Prediction Center Norman OK
0105 AM CST Wed Nov 25 2026

Valid 271200Z - 281200Z

...NO THUNDERSTORM AREAS FORECAST...

...SUMMARY...
Thunderstorms are unlikely on Friday.

...Synopsis...
High pressure will reinforce stable conditions across much of the U.S. through late afternoon.

..Jewell.. 11/25/2026

$$";
        let got = parse_spc_discussion(sample, 3, None).unwrap();
        assert_eq!(got.headline, "NO THUNDERSTORM AREAS FORECAST");
        assert_eq!(got.summary, "Thunderstorms are unlikely on Friday.");
        assert_eq!(got.issued.as_deref(), Some("2026-11-25T07:05:00Z"));
        assert_eq!(got.sections.len(), 1);
    }

    #[test]
    fn parses_wpc_qpferd_all_three_days_and_quiet_day3() {
        let sample = "\
FOUS30 KWBC 250736
QPFERD

Excessive Rainfall Discussion
NWS Weather Prediction Center College Park MD
236 AM EST Wed Nov 25 2026

Day 1
Valid 12Z Wed Nov 25 2026 - 12Z Thu Nov 26 2026

...THERE IS A SLIGHT RISK OF EXCESSIVE RAINFALL ACROSS PORTIONS OF
THE COASTAL CAROLINAS AND SOUTH FLORIDA...

...Southeast U.S. Coast...

A strong surface low is organizing off the Florida coast. Rates of
1-1.5 inches per hour may reach 3.5 inches near Morehead City.

Day 2
Valid 12Z Thu Nov 26 2026 - 12Z Fri Nov 27 2026

...THERE IS A SLIGHT RISK OF EXCESSIVE RAINFALL FROM THE DELMARVA
PENINSULA TO THE GREATER NEW YORK CITY AREA.

The powerful surface low tracking along the East Coast will make
weather headlines for the holiday. Rainfall rates near 1 inch per hour
are likely along the corridor. Another sentence follows later.

Day 3
Valid 12Z Fri Nov 27 2026 - 12Z Sat Nov 28 2026

The probability of rainfall exceeding flash flood guidance is less
than 5 percent.

It is important to note that southwestern Washington is close to
needing a Marginal Risk for Day 3. Higher IVT values could warrant an
upgrade.

Hamrick

Day 4 and Day 5
Valid 12Z Sat Nov 28 2026 - 12Z Mon Nov 30 2026

Day 1 threat area: www.wpc.ncep.noaa.gov/qpf/94epoints.txt";

        let days = parse_wpc_qpferd(sample);
        assert_eq!(days.len(), 3);

        let d1 = &days[&1];
        assert_eq!(
            d1.valid_from.map(format_rfc3339_utc).as_deref(),
            Some("2026-11-25T12:00:00Z")
        );
        assert_eq!(
            d1.valid_to.map(format_rfc3339_utc).as_deref(),
            Some("2026-11-26T12:00:00Z")
        );
        assert_eq!(
            d1.discussion.issued.as_deref(),
            Some("2026-11-25T07:36:00Z")
        );
        assert_eq!(d1.discussion.sections[0].heading, "Southeast U.S. Coast");
        assert!(d1.discussion.summary.contains("3.5 inches"));

        let d2 = &days[&2];
        assert_eq!(
            d2.discussion.headline,
            "THERE IS A SLIGHT RISK OF EXCESSIVE RAINFALL FROM THE DELMARVA PENINSULA TO THE GREATER NEW YORK CITY AREA"
        );
        assert_eq!(d2.discussion.sections.len(), 1);
        assert_eq!(d2.discussion.sections[0].heading, "Discussion");
        assert_eq!(
            d2.discussion.summary,
            "The powerful surface low tracking along the East Coast will make weather headlines for the holiday. Rainfall rates near 1 inch per hour are likely along the corridor."
        );

        let d3 = &days[&3];
        assert!(d3.discussion.headline.contains("less than 5 percent"));
        assert!(!d3.discussion.sections[0].body.contains("Hamrick"));
        assert!(d3.discussion.summary.contains("southwestern Washington"));
    }

    #[test]
    fn parses_wpc_prev_day1_html_and_strips_links() {
        let html = r#"<html><body><pre>
Excessive Rainfall Discussion
NWS Weather Prediction Center College Park MD
754 PM EST Tue Nov 24 2026
Day 1
Valid 01Z Wed Nov 25 2026 - 12Z Wed Nov 25 2026

...THERE IS A MARGINAL RISK OF EXCESSIVE RAINFALL ACROSS PORTIONS
OF FLORIDA AND CALIFORNIA...

...Northern California...

Changes made earlier today remain valid.

Day 1 threat area: <a href="https://www.wpc.ncep.noaa.gov/qpf/94epoints.txt"<u>www.wpc.ncep.noaa.gov/qpf/94epoints.txt</u></a>
</pre></body></html>"#;
        let url = "https://www.wpc.ncep.noaa.gov/qpf/ero.php?opt=prev&day=1";
        let got = parse_wpc_ero_page(html, 1, url).unwrap();
        assert_eq!(
            got.valid_from.map(format_rfc3339_utc).as_deref(),
            Some("2026-11-25T01:00:00Z")
        );
        assert_eq!(got.discussion.source_url, url);
        assert_eq!(got.discussion.sections.len(), 1);
        assert_eq!(
            got.discussion.summary,
            "Changes made earlier today remain valid."
        );
    }

    #[test]
    fn parses_wpc_qpfhsd_with_day_filtering_callout_and_html() {
        let sample = r#"<pre><font face="arial,helvetica">
FOUS11 KWBC 250834
QPFHSD

Probabilistic Heavy Snow and Icing Discussion
NWS Weather Prediction Center College Park MD
334 AM EST Wed Nov 25 2026

Valid 12Z Wed Nov 25 2026 - 12Z Sat Nov 28 2026


...Middle Mississippi Valley...

Days 1-2...

...Significant snowfall likely to produce hazardous travel impacts
in eastern Missouri and western Illinois tonight and into
Thanksgiving Day...

Over the last 24 hours, guidance has converged on heavy snow.
Rates may reach 1 to 2 inches per hour tonight.

...Central Appalachians...

Day 3...

Upslope snow develops behind the departing low on Friday.
Light accumulations remain possible along higher ridges.

Fracasso/Asherman/Mullinax

$$
</font></pre>"#;
        let url = "https://www.wpc.ncep.noaa.gov/wwd/wssi/wssi.php";
        let (vf, vt, d1) = parse_wpc_qpfhsd(sample, Some(1), url).unwrap();
        assert_eq!(
            vf.map(format_rfc3339_utc).as_deref(),
            Some("2026-11-25T12:00:00Z")
        );
        assert_eq!(
            vt.map(format_rfc3339_utc).as_deref(),
            Some("2026-11-28T12:00:00Z")
        );
        assert_eq!(d1.issued.as_deref(), Some("2026-11-25T08:34:00Z"));
        assert_eq!(d1.sections.len(), 1);
        assert_eq!(
            d1.sections[0].heading,
            "Middle Mississippi Valley (Days 1–2)"
        );
        assert!(d1.headline.contains("Significant snowfall likely"));
        assert_eq!(
            d1.sections[0].body,
            "Significant snowfall likely to produce hazardous travel impacts in eastern Missouri and western Illinois tonight and into Thanksgiving Day\n\nOver the last 24 hours, guidance has converged on heavy snow. Rates may reach 1 to 2 inches per hour tonight."
        );
        assert!(!d1.sections[0].body.contains("Fracasso"));

        let (_, _, d3) = parse_wpc_qpfhsd(sample, Some(3), url).unwrap();
        assert_eq!(d3.sections.len(), 1);
        assert_eq!(d3.sections[0].heading, "Central Appalachians (Day 3)");
        assert!(d3.headline.contains("Central Appalachians"));
        assert!(d3.summary.contains("Upslope snow develops"));
    }

    #[test]
    fn parses_wpc_qpfhsd_preserving_paragraph_and_callout_separators() {
        let sample = "\
Probabilistic Heavy Snow and Icing Discussion
NWS Weather Prediction Center College Park MD
334 AM EST Wed Nov 25 2026

Valid 12Z Wed Nov 25 2026 - 12Z Sat Nov 28 2026

...Northern Plains...

First paragraph.

Second paragraph.

...Upper Great Lakes...

Days 1-2...

...Heavy lake-effect snow bands will create hazardous travel...
First paragraph after callout.

Second paragraph after blank line.

$$";
        let url = "https://www.wpc.ncep.noaa.gov/wwd/wssi/wssi.php";
        let (_, _, got) = parse_wpc_qpfhsd(sample, None, url).unwrap();
        assert_eq!(got.sections.len(), 2);
        assert_eq!(got.sections[0].heading, "Northern Plains");
        assert_eq!(
            got.sections[0].body,
            "First paragraph.\n\nSecond paragraph."
        );
        assert_eq!(got.sections[1].heading, "Upper Great Lakes (Days 1–2)");
        assert_eq!(
            got.sections[1].body,
            "Heavy lake-effect snow bands will create hazardous travel\n\nFirst paragraph after callout.\n\nSecond paragraph after blank line."
        );
    }

    #[test]
    fn normalized_lines_and_unwrap_match_reference_crlf_and_cr_semantics() {
        let tokens = ["", "alpha", "  beta  gamma ", "\n", "\r", "\r\n"];
        for a in tokens {
            for b in tokens {
                for c in tokens {
                    for d in tokens {
                        let input = format!("{a}{b}{c}{d}");
                        let expected_norm = input.replace("\r\n", "\n").replace('\r', "\n");
                        let expected_lines: Vec<&str> = expected_norm.lines().collect();
                        let got_lines: Vec<&str> = NormalizedLines::new(&input).collect();
                        assert_eq!(got_lines, expected_lines, "lines mismatch for {input:?}");

                        let mut ref_paras = Vec::new();
                        let mut cur = Vec::new();
                        for line in expected_norm.lines() {
                            let t = line.split_whitespace().collect::<Vec<_>>().join(" ");
                            if t.is_empty() {
                                if !cur.is_empty() {
                                    ref_paras.push(cur.join(" "));
                                    cur.clear();
                                }
                            } else {
                                cur.push(t);
                            }
                        }
                        if !cur.is_empty() {
                            ref_paras.push(cur.join(" "));
                        }
                        assert_eq!(
                            unwrap_paragraphs(&input),
                            ref_paras.join("\n\n"),
                            "unwrap mismatch for {input:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cap_text_and_pre_extraction_preserve_unicode_and_entity_semantics() {
        assert_eq!(cap_text("  hello world  ", 0), "…");
        assert_eq!(cap_text("  hello world  ", 1), "…");
        assert_eq!(cap_text("éé", 2), "éé");
        assert_eq!(cap_text("ééé", 2), "é…");
        assert_eq!(cap_text("alpha beta gamma", 12), "alpha beta…");
        assert_eq!(cap_text("🎉🎉 1234567890", 10), "🎉🎉 123456…");
        assert!(parse_wpc_valid_range("Valid 🔥Z Wed Nov 25 2026 - 12Z Thu Nov 26 2026").is_none());
        assert!(parse_wpc_valid_range("Valid 12Z Wed Nov 25 2026 - a€Z Thu Nov 26 2026").is_none());

        let html = "<HTML><BODY><PRE class=\"bulletin\">Line 1 &amp; &lt;tag&gt; &quot;q&quot; &#39;s&#39;&nbsp;ok\r\n<b>Line 2</b> &amp;lt;kept</PRE>trailing</BODY></HTML>";
        assert_eq!(
            extract_pre_text(html),
            "Line 1 & <tag> \"q\" 's' ok\r\nLine 2 <kept"
        );
        assert_eq!(
            extract_pre_text("Plain bulletin text"),
            "Plain bulletin text"
        );

        let summary = extract_summary_sentences(
            "Rates near 1.5 in/hr across the U.S. by 6 a.m. CDT... Widespread flooding is possible. Second sentence follows. Third sentence dropped.",
            340,
        );
        assert_eq!(
            summary,
            "Rates near 1.5 in/hr across the U.S. by 6 a.m. CDT... Widespread flooding is possible. Second sentence follows."
        );
    }
}
