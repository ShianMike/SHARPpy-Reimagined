//! IGRA v2 fixed-width records in the application's existing units.

use std::borrow::Cow;

const MISSING: f64 = -9999.;

#[derive(Debug)]
pub(crate) enum Error {
    PastEnd,
    DivisionByZero,
    Overflow,
}

pub(crate) struct Header {
    pub station: String,
    pub date: [i64; 4],
    pub release: i64,
    pub levels: i64,
    pub sources: [String; 2],
    pub position: [f64; 2],
    pub line: usize,
}

pub(crate) struct Level {
    pub values: [f64; 6],
    pub surface: bool,
    pub reconstructed: bool,
}

pub(crate) struct SoundingRows {
    pub columns: [Vec<f64>; 6],
    pub reconstructed: usize,
    pub dropped: usize,
}

#[inline]
fn field_with_ascii(line: &str, ascii: bool, start: usize, end: usize) -> Cow<'_, str> {
    if ascii {
        Cow::Borrowed(line.get(start..end.min(line.len())).unwrap_or(""))
    } else {
        Cow::Owned(line.chars().skip(start).take(end - start).collect())
    }
}

#[inline]
fn fast_ascii_i64(trimmed: &[u8]) -> Option<i64> {
    let (&first, rest) = trimmed.split_first()?;
    let (neg, digits) = match first {
        b'-' => (true, rest),
        b'+' => (false, rest),
        b'0'..=b'9' => (false, trimmed),
        _ => return None,
    };
    if digits.is_empty() || digits.len() > 18 {
        return None;
    }
    let mut acc: i64 = 0;
    for &b in digits {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc * 10 + i64::from(b - b'0');
    }
    Some(if neg { -acc } else { acc })
}

#[inline]
fn integer_with_ascii(line: &str, ascii: bool, start: usize, end: usize, default: i64) -> i64 {
    if ascii {
        let token = line.get(start..end.min(line.len())).unwrap_or("").trim();
        if token.is_empty() {
            return default;
        }
        if let Some(val) = fast_ascii_i64(token.as_bytes()) {
            return val;
        }
        return token.parse().unwrap_or_else(|_| {
            crate::parsing::python_float_literal(token)
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(default)
        });
    }
    let field = field_with_ascii(line, false, start, end);
    let token = field.trim();
    token.parse().unwrap_or_else(|_| {
        crate::parsing::python_float_literal(token)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    })
}

fn usable(value: i64) -> bool {
    !matches!(value, -9999 | -8888)
}

#[inline]
pub(crate) fn is_standard_ascii_lines(bytes: &[u8]) -> bool {
    bytes.is_ascii()
        && memchr::memchr3(11, 12, 28, bytes).is_none()
        && memchr::memchr2(29, 30, bytes).is_none()
        && memchr::memchr_iter(b'\r', bytes).all(|index| bytes.get(index + 1) == Some(&b'\n'))
}

fn header_with_ascii(line: &str, ascii: bool, index: usize) -> Header {
    let position = [(55, 62, -98.8888), (63, 71, -998.8888)].map(|(start, end, mobile)| {
        let raw = integer_with_ascii(line, ascii, start, end, -9999);
        let coordinate = raw as f64 / 10000.;
        if usable(raw) && (coordinate - mobile).abs() > 1e-4 {
            coordinate
        } else {
            f64::NAN
        }
    });
    Header {
        station: field_with_ascii(line, ascii, 1, 12).trim().to_uppercase(),
        date: [(13, 17, 0), (18, 20, 0), (21, 23, 0), (24, 26, 99)]
            .map(|(start, end, default)| integer_with_ascii(line, ascii, start, end, default)),
        release: integer_with_ascii(line, ascii, 27, 31, 9999),
        levels: integer_with_ascii(line, ascii, 32, 36, 0),
        sources: [
            field_with_ascii(line, ascii, 37, 45).trim().into(),
            field_with_ascii(line, ascii, 46, 54).trim().into(),
        ],
        position,
        line: index,
    }
}

pub(crate) fn header(line: &str, index: usize) -> Header {
    header_with_ascii(line, line.is_ascii(), index)
}

pub(crate) fn headers(text: &str) -> Vec<Header> {
    let bytes = text.as_bytes();
    // Published ASCII LF/CRLF archives can jump straight between newline boundaries via SIMD memchr.
    if is_standard_ascii_lines(bytes) {
        let mut out = Vec::new();
        if bytes.is_empty() {
            return out;
        }
        let mut line_idx = 0usize;
        let mut start = 0usize;
        for nl_pos in memchr::memchr_iter(b'\n', bytes) {
            if bytes[start] == b'#' {
                let end = if nl_pos > start && bytes[nl_pos - 1] == b'\r' {
                    nl_pos - 1
                } else {
                    nl_pos
                };
                out.push(header_with_ascii(&text[start..end], true, line_idx));
            }
            start = nl_pos + 1;
            line_idx += 1;
        }
        if start < bytes.len() && bytes[start] == b'#' {
            out.push(header_with_ascii(&text[start..], true, line_idx));
        }
        out
    } else {
        crate::parsing::python_splitlines(text)
            .into_iter()
            .enumerate()
            .filter(|(_, line)| line.starts_with('#'))
            .map(|(index, line)| header(line, index))
            .collect()
    }
}

pub(crate) fn dewpoint(temperature: f64, humidity: f64) -> Result<f64, Error> {
    if !temperature.is_finite() || !humidity.is_finite() || humidity <= 0. {
        return Ok(MISSING);
    }
    if temperature + 243.04 == 0. {
        return Err(Error::DivisionByZero);
    }
    let ratio = (17.625 * temperature) / (temperature + 243.04);
    let exponential = ratio.exp();
    if ratio.is_finite() && exponential.is_infinite() {
        return Err(Error::Overflow);
    }
    let saturation = 6.1094 * exponential;
    let vapour = saturation * humidity.clamp(0., 100.) / 100.;
    if vapour <= 0. {
        return Ok(MISSING);
    }
    let logarithm = (vapour / 6.1094).ln();
    let denominator = 17.625 - logarithm;
    Ok(if denominator.abs() < 1e-12 {
        MISSING
    } else {
        (243.04 * logarithm) / denominator
    })
}

fn level_with_ascii(line: &str, ascii: bool) -> Result<Option<Level>, Error> {
    let pressure = integer_with_ascii(line, ascii, 9, 15, -9999);
    if !usable(pressure) || pressure <= 0 {
        return Ok(None);
    }
    let [height, temperature, humidity, depression, direction, speed] =
        [(16, 21), (22, 27), (28, 33), (34, 39), (40, 45), (46, 51)]
            .map(|(start, end)| integer_with_ascii(line, ascii, start, end, -9999));
    let temperature = if usable(temperature) {
        temperature as f64 / 10.
    } else {
        MISSING
    };
    let mut dewpoint_value = MISSING;
    let mut reconstructed = false;
    if temperature != MISSING {
        if usable(depression) {
            dewpoint_value = temperature - depression as f64 / 10.;
        } else if usable(humidity) {
            dewpoint_value = dewpoint(temperature, humidity as f64 / 10.)?;
            reconstructed = dewpoint_value != MISSING;
        }
    }
    let surface = if ascii {
        line.as_bytes().get(1) == Some(&b'1')
    } else {
        field_with_ascii(line, false, 1, 2) == "1"
    };
    Ok(Some(Level {
        values: [
            pressure as f64 / 100.,
            if usable(height) {
                height as f64
            } else {
                MISSING
            },
            temperature,
            dewpoint_value,
            if usable(direction) && (0..=360).contains(&direction) {
                direction as f64
            } else {
                MISSING
            },
            if usable(speed) {
                speed as f64 / 10. * (3600. / 1852.)
            } else {
                MISSING
            },
        ],
        surface,
        reconstructed,
    }))
}

pub(crate) fn level(line: &str) -> Result<Option<Level>, Error> {
    level_with_ascii(line, line.is_ascii())
}

fn try_ascii_window<'a>(
    text: &'a str,
    index: usize,
    take_count: usize,
) -> Option<Result<std::iter::Take<std::str::Lines<'a>>, Error>> {
    let bytes = text.as_bytes();
    let mut nl_iter = memchr::memchr_iter(b'\n', bytes);
    let start_offset = if index == 0 {
        0
    } else {
        match nl_iter.nth(index - 1) {
            Some(pos) => pos + 1,
            None => {
                // Only valid to report PastEnd via ASCII fast path if the entire buffer is standard ASCII lines.
                return is_standard_ascii_lines(bytes).then_some(Err(Error::PastEnd));
            }
        }
    };
    // Find the byte end covering line `index` plus `take_count` subsequent lines (plus 1 byte for `\r\n` check).
    let check_end = match nl_iter.nth(take_count) {
        Some(pos) => pos + 1,
        None => bytes.len(),
    };
    if !is_standard_ascii_lines(&bytes[..check_end]) {
        return None;
    }
    let mut sub_lines = text[start_offset..check_end].lines();
    if sub_lines.next().is_none() {
        return Some(Err(Error::PastEnd));
    }
    Some(Ok(sub_lines.take(take_count)))
}

pub(crate) fn sounding_rows(text: &str, index: usize, count: i64) -> Result<SoundingRows, Error> {
    let take_count = count.max(0) as usize;
    let cap = take_count.min(512);
    if let Some(window) = try_ascii_window(text, index, take_count) {
        let lines = window?;
        let mut result = SoundingRows {
            columns: std::array::from_fn(|_| Vec::with_capacity(cap)),
            reconstructed: 0,
            dropped: 0,
        };
        let mut last_pressure = f64::INFINITY;
        for line in lines {
            if line.as_bytes().first() == Some(&b'#') {
                break;
            }
            if let Some(lvl) =
                level_with_ascii(line, true)?.filter(|lvl| lvl.values[0] < last_pressure)
            {
                last_pressure = lvl.values[0];
                for (column, value) in result.columns.iter_mut().zip(lvl.values) {
                    column.push(value);
                }
                result.reconstructed += usize::from(lvl.reconstructed);
            } else {
                result.dropped += 1;
            }
        }
        return Ok(result);
    }

    let mut lines = crate::parsing::python_splitlines(text).into_iter();
    if lines.nth(index).is_none() {
        return Err(Error::PastEnd);
    }
    let mut result = SoundingRows {
        columns: std::array::from_fn(|_| Vec::with_capacity(cap)),
        reconstructed: 0,
        dropped: 0,
    };
    let mut last_pressure = f64::INFINITY;
    for line in lines.take(take_count) {
        if line.starts_with('#') {
            break;
        }
        if let Some(lvl) = level(line)?.filter(|lvl| lvl.values[0] < last_pressure) {
            last_pressure = lvl.values[0];
            for (column, value) in result.columns.iter_mut().zip(lvl.values) {
                column.push(value);
            }
            result.reconstructed += usize::from(lvl.reconstructed);
        } else {
            result.dropped += 1;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
