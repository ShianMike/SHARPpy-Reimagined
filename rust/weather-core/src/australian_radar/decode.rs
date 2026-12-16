//! Native MRRL Archive II message 31 reflectivity and velocity decoding.
//!
//! Field layout follows NOAA RDA/RPG ICD 2620002, message 31. Archive control
//! words frame independent BZip2 streams; they are not radial boundaries.
//! REF values remain in dBZ and VEL values in m/s, using each moment's source
//! scale and offset. Missing gates are NaN; range-folded velocity is +infinity.

pub(super) use crate::polar_radar::{Radial, Sweep};
use bzip2::bufread::BzDecoder;
use std::borrow::Cow;
use std::io::Read;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
const MAX_DECOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
const MAX_RECORDS: usize = 100_000;
const MAX_CUTS: usize = 64;
const MAX_RADIALS: usize = 720;
const MAX_GATES: usize = 8192;

// Borrow the packed moment until the lowest complete cut is known.
struct EncodedRadial<'a> {
    azimuth: f64,
    width: f64,
    first_gate_m: f64,
    gate_spacing_m: f64,
    codes: Codes<'a>,
    scale: f32,
    offset: f32,
}

enum Codes<'a> {
    Bytes(&'a [u8]),
    Words(&'a [[u8; 2]]),
}

struct ByteCalibrationCache {
    key: Option<(u32, u32)>,
    lut: [f32; 256],
}

impl ByteCalibrationCache {
    fn new() -> Self {
        Self {
            key: None,
            lut: [f32::NAN; 256],
        }
    }

    fn lut_for(&mut self, scale: f32, offset: f32, folded: f32) -> Option<&[f32; 256]> {
        let key = (scale.to_bits(), offset.to_bits());
        if self.key == Some(key) {
            return Some(&self.lut);
        }
        let calibrate = |raw: u8| (f32::from(raw) - offset) / scale;
        if !calibrate(2).is_finite() || !calibrate(u8::MAX).is_finite() {
            return None;
        }
        self.lut[0] = f32::NAN;
        self.lut[1] = folded;
        for (raw, slot) in self.lut.iter_mut().enumerate().skip(2) {
            *slot = calibrate(raw as u8);
        }
        self.key = Some(key);
        Some(&self.lut)
    }
}

impl EncodedRadial<'_> {
    fn decode(self, folded: f32, cache: &mut ByteCalibrationCache) -> Radial {
        let sample = |code: u16| match code {
            0 => f32::NAN,
            1 => folded,
            _ => (f32::from(code) - self.offset) / self.scale,
        };
        let values = match self.codes {
            Codes::Bytes(bytes) => {
                if let Some(lut) = cache.lut_for(self.scale, self.offset, folded) {
                    bytes.iter().map(|&b| lut[usize::from(b)]).collect()
                } else {
                    bytes.iter().map(|&b| sample(u16::from(b))).collect()
                }
            }
            Codes::Words(words) => words
                .iter()
                .map(|&b| sample(u16::from_be_bytes(b)))
                .collect(),
        };
        Radial {
            azimuth: self.azimuth,
            width: self.width,
            elevation_angle: None,
            first_gate_m: self.first_gate_m,
            gate_spacing_m: self.gate_spacing_m,
            values,
        }
    }
}

struct Cut<'a> {
    number: u8,
    angle: f64,
    time_key: (u16, u32),
    started: bool,
    seen: [bool; MAX_RADIALS],
    radials: Vec<EncodedRadial<'a>>,
}

struct Ray<'a> {
    number: usize,
    elevation: u8,
    angle: f64,
    time_key: (u16, u32),
    status: u8,
    data: Option<EncodedRadial<'a>>,
}

/// Decode the lowest elevation containing the requested moment with both start
/// and end markers. Missing sectors remain absent rather than being interpolated
/// into neighbouring radial widths.
pub fn decode(bytes: &[u8], product: &str) -> Result<Sweep, String> {
    let moment = match product {
        "reflectivity" => b"REF",
        "velocity" => b"VEL",
        _ => return Err("Australian Archive II supports reflectivity and velocity only".into()),
    };
    if !(24..=MAX_FILE_BYTES).contains(&bytes.len()) || !bytes.starts_with(b"AR2V0006.") {
        return Err("invalid or oversized Australian Archive II volume".into());
    }
    let site = &bytes[20..24];
    if !site.iter().all(u8::is_ascii_alphanumeric) {
        return Err("invalid Archive II site identifier".into());
    }
    let site_id = String::from_utf8(site.to_vec()).map_err(|e| e.to_string())?;
    scan_time(u32_at(bytes, 12)?, u32_at(bytes, 16)?)?;
    let records = unpack(&bytes[24..], MAX_DECOMPRESSED_BYTES)?;
    let mut offset = 0;
    let mut record_count = 0;
    let mut cuts = 0;
    let mut current: Option<Cut<'_>> = None;
    let mut best: Option<Cut<'_>> = None;
    while offset < records.len() {
        record_count += 1;
        if record_count > MAX_RECORDS {
            return Err("too many Archive II records".into());
        }
        let header = records
            .get(offset + 12..offset + 28)
            .ok_or("truncated Archive II message header")?;
        let halfwords = u16_at(header, 0)?;
        let kind = header[3];
        let length = match halfwords {
            0 => 2432,
            u16::MAX => (u32_at(header, 12)? as usize)
                .checked_add(12)
                .ok_or("oversized Archive II message")?,
            _ if matches!(kind, 29 | 31) => 12 + usize::from(halfwords) * 2,
            _ if halfwords <= 1208 => 2432,
            _ => return Err("invalid legacy Archive II record length".into()),
        };
        if !(28..=256 * 1024).contains(&length) {
            return Err("invalid Archive II message length".into());
        }
        let message = records
            .get(offset..offset + length)
            .ok_or("truncated Archive II message")?;
        if halfwords == 0 {
            if header.iter().any(|byte| *byte != 0) {
                return Err("invalid Archive II padding record".into());
            }
        } else if kind == 31 {
            if halfwords != u16::MAX && (u16_at(header, 12)? != 1 || u16_at(header, 14)? != 1) {
                return Err("segmented Archive II radials are unsupported".into());
            }
            let ray = read_ray(&message[28..], site, moment)?;
            let started = matches!(ray.status, 0 | 3 | 5);
            if started || current.as_ref().map(|cut| cut.number) != Some(ray.elevation) {
                cuts += 1;
                if cuts > MAX_CUTS {
                    return Err("too many Archive II elevations".into());
                }
                current = Some(Cut {
                    number: ray.elevation,
                    angle: ray.angle,
                    time_key: ray.time_key,
                    started,
                    seen: [false; MAX_RADIALS],
                    radials: Vec::new(),
                });
            }
            let cut = current.as_mut().ok_or("missing Archive II elevation")?;
            if (cut.angle - ray.angle).abs() > 0.3 || cut.seen[ray.number - 1] {
                return Err("inconsistent elevation or duplicate Archive II radial".into());
            }
            cut.seen[ray.number - 1] = true;
            cut.time_key = cut.time_key.min(ray.time_key);
            if let Some(radial) = ray.data {
                cut.radials.push(radial);
            }
            if matches!(ray.status, 2 | 4) {
                let completed = current.take().ok_or("missing Archive II elevation")?;
                if completed.started
                    && !completed.radials.is_empty()
                    && best.as_ref().is_none_or(|cut| completed.angle < cut.angle)
                {
                    best = Some(completed);
                }
            }
        } else if kind == 1 {
            return Err(
                "legacy Archive II message 1 is unsupported; message 31 is required".into(),
            );
        }
        offset += length;
    }
    let cut =
        best.ok_or_else(|| format!("no complete {product} elevation in Archive II volume"))?;
    let folded = if moment == b"VEL" {
        f32::INFINITY
    } else {
        f32::NAN
    };
    let mut cache = ByteCalibrationCache::new();
    let mut radials: Vec<_> = cut
        .radials
        .into_iter()
        .map(|ray| ray.decode(folded, &mut cache))
        .collect();
    radials.sort_unstable_by(|a, b| a.azimuth.total_cmp(&b.azimuth));
    let cut_time = scan_time(u32::from(cut.time_key.0), cut.time_key.1)?;
    Ok(Sweep {
        site_id,
        valid_time: cut_time.format(&Rfc3339).map_err(|e| e.to_string())?,
        elevation_angle: cut.angle,
        radials,
    })
}

fn unpack(bytes: &[u8], limit: usize) -> Result<Cow<'_, [u8]>, String> {
    if bytes.get(4..7) != Some(b"BZh") {
        return if bytes.len() <= limit {
            Ok(Cow::Borrowed(bytes))
        } else {
            Err("Archive II decompressed byte limit exceeded".into())
        };
    }
    if bytes.len() >= 64 * 1024 {
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        if workers > 1 {
            if let Some(output) = unpack_parallel(bytes, limit, workers) {
                return Ok(Cow::Owned(output));
            }
        }
    }
    inflate(bytes, limit).map(Cow::Owned)
}

fn next_block<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8], String> {
    let control = i32::from_be_bytes(field(bytes, 0)?);
    let length = control.unsigned_abs() as usize;
    let rest = &bytes[4..];
    if length == 0 || length > MAX_FILE_BYTES || (control < 0 && length != rest.len()) {
        return Err("invalid Archive II compression block length".into());
    }
    let (block, remaining) = rest
        .split_at_checked(length)
        .ok_or("truncated Archive II compression block")?;
    *bytes = remaining;
    Ok(block)
}

// Partition by compressed size at complete stream boundaries. A worker can
// never spend more than its share of the expansion limit. On a skewed scan
// or failed worker, release partial results and retry in source order.
fn unpack_parallel(bytes: &[u8], limit: usize, workers: usize) -> Option<Vec<u8>> {
    if workers < 2 {
        return None;
    }
    let mut rest = bytes;
    let mut start = 0;
    let mut groups = Vec::with_capacity(workers);
    for i in 1..workers {
        let target = bytes.len() * i / workers;
        while bytes.len() - rest.len() < target {
            next_block(&mut rest).ok()?;
        }
        let end = bytes.len() - rest.len();
        if end > start {
            groups.push(&bytes[start..end]);
            start = end;
        }
        if rest.is_empty() {
            break;
        }
    }
    if !rest.is_empty() {
        groups.push(rest);
    }
    let active_workers = groups.len();
    if active_workers < 2 {
        return None;
    }
    let share = limit / active_workers;
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(active_workers - 1);
        for &group in &groups[1..] {
            handles.push(
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || inflate(group, share))
                    .ok()?,
            );
        }
        let mut output = inflate(groups[0], share).ok()?;
        let parts = handles
            .into_iter()
            .map(|h| h.join().ok()?.ok())
            .collect::<Option<Vec<_>>>()?;
        output.reserve_exact(parts.iter().map(Vec::len).sum());
        for part in parts {
            output.extend(part);
        }
        Some(output)
    })
}

fn inflate(mut bytes: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    while !bytes.is_empty() {
        let block = next_block(&mut bytes)?;
        let mut decoder = BzDecoder::new(block);
        decoder
            .by_ref()
            .take((limit - output.len() + 1) as u64)
            .read_to_end(&mut output)
            .map_err(|e| format!("invalid Archive II BZip2 block: {e}"))?;
        if output.len() > limit {
            return Err("Archive II decompressed byte limit exceeded".into());
        }
        if decoder.total_in() != block.len() as u64 {
            return Err("trailing bytes in Archive II compression block".into());
        }
    }
    Ok(output)
}

fn read_ray<'a>(bytes: &'a [u8], site: &[u8], moment: &[u8; 3]) -> Result<Ray<'a>, String> {
    if bytes.len() < 32 || &bytes[..4] != site {
        return Err("truncated Archive II radial or mismatched site".into());
    }
    let day = u16_at(bytes, 8)?;
    let millis = u32_at(bytes, 4)?;
    if day == 0 || millis >= 86_400_000 {
        return Err("invalid Archive II acquisition time".into());
    }
    let time_key = (day, millis);
    let number = usize::from(u16_at(bytes, 10)?);
    let azimuth = f64::from(f32_at(bytes, 12)?);
    let angle = f64::from(f32_at(bytes, 24)?);
    let elevation = bytes[22];
    let status = bytes[21] & 0x0f;
    if !(1..=MAX_RADIALS).contains(&number)
        || !azimuth.is_finite()
        || !(0.0..360.0).contains(&azimuth)
        || !angle.is_finite()
        || !(-1.0..=90.0).contains(&angle)
        || elevation == 0
        || status > 5
        || bytes[16] != 0
    {
        return Err("invalid or unsupported Archive II radial header".into());
    }
    let width = match bytes[20] {
        1 => 0.5,
        2 => 1.0,
        _ => return Err("unsupported Archive II angular spacing".into()),
    };
    let radial_length = usize::from(u16_at(bytes, 18)?);
    let count = usize::from(u16_at(bytes, 30)?);
    let table_end = 32 + count * 4;
    if !(1..=10).contains(&count)
        || radial_length < table_end
        || radial_length > bytes.len()
        || bytes.len() - radial_length > 1
    {
        return Err("invalid Archive II radial length or block count".into());
    }
    let bytes = &bytes[..radial_length];
    let mut pointers = [0_usize; 10];
    let mut ptr_len = 0_usize;
    for index in 0..count {
        let pointer = u32_at(bytes, 32 + 4 * index)? as usize;
        if pointer != 0 {
            if pointer < table_end || pointer > radial_length.saturating_sub(4) {
                return Err("Archive II block pointer is outside radial data".into());
            }
            pointers[ptr_len] = pointer;
            ptr_len += 1;
        }
    }
    let pointers = &mut pointers[..ptr_len];
    pointers.sort_unstable();
    let mut data = None;
    for index in 0..pointers.len() {
        let start = pointers[index];
        let end = pointers.get(index + 1).copied().unwrap_or(radial_length);
        let block = &bytes[start..end];
        if block.len() < 4 {
            return Err("duplicate or overlapping Archive II block pointers".into());
        }
        match block[0] {
            b'R' => {
                let length = usize::from(u16_at(block, 4)?);
                if length < 6 || length > block.len() {
                    return Err("truncated Archive II constant block".into());
                }
            }
            b'D' => {
                if block.len() < 28 {
                    return Err("truncated Archive II moment header".into());
                }
                let gates = usize::from(u16_at(block, 8)?);
                let word_bytes = match block[19] {
                    8 => 1,
                    16 => 2,
                    _ => return Err("unsupported Archive II moment word size".into()),
                };
                if gates > MAX_GATES || 28 + gates * word_bytes > block.len() {
                    return Err("truncated or oversized Archive II gate data".into());
                }
                let scale = f32_at(block, 20)?;
                let offset = f32_at(block, 24)?;
                if !scale.is_finite() || scale <= 0.0 || !offset.is_finite() {
                    return Err("invalid Archive II moment calibration".into());
                }
                if &block[1..4] == moment {
                    if data.is_some() || u16_at(block, 12)? == 0 {
                        return Err("duplicate requested moment or invalid gate spacing".into());
                    }
                    let samples = &block[28..28 + gates * word_bytes];
                    let codes = if word_bytes == 1 {
                        Codes::Bytes(samples)
                    } else {
                        Codes::Words(samples.as_chunks::<2>().0)
                    };
                    // Validate even discarded cuts. Positive scale makes the
                    // calibration monotone. Scan actual codes only if an endpoint
                    // can overflow, excluding missing and range-folded samples.
                    let overflow =
                        |code: u16| code >= 2 && !((f32::from(code) - offset) / scale).is_finite();
                    if overflow(2) || overflow(if word_bytes == 1 { 255 } else { u16::MAX }) {
                        let invalid = match codes {
                            Codes::Bytes(bytes) => bytes.iter().any(|&b| overflow(u16::from(b))),
                            Codes::Words(words) => {
                                words.iter().any(|&b| overflow(u16::from_be_bytes(b)))
                            }
                        };
                        if invalid {
                            return Err("non-finite calibrated Archive II moment".into());
                        }
                    }
                    data = Some(EncodedRadial {
                        azimuth,
                        width,
                        first_gate_m: f64::from(i16::from_be_bytes(field(block, 10)?)),
                        gate_spacing_m: f64::from(u16_at(block, 12)?),
                        codes,
                        scale,
                        offset,
                    });
                }
            }
            _ => return Err("unknown Archive II radial data block".into()),
        }
    }
    // Bad-data status and spot blanking must not turn into painted sectors.
    if bytes[21] & 0xf0 != 0 || bytes[28] & 7 != 0 {
        data = None;
    }
    Ok(Ray {
        number,
        elevation,
        angle,
        time_key,
        status,
        data,
    })
}

fn scan_time(day: u32, millis: u32) -> Result<OffsetDateTime, String> {
    if day == 0 || millis >= 86_400_000 {
        return Err("invalid Archive II acquisition time".into());
    }
    let nanos = ((i128::from(day) - 1) * 86_400_000 + i128::from(millis)) * 1_000_000;
    OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map_err(|e| format!("invalid Archive II acquisition date: {e}"))
}

fn field<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], String> {
    bytes
        .get(offset..)
        .and_then(|rest| rest.get(..N))
        .and_then(|value| value.try_into().ok())
        .ok_or_else(|| "truncated Archive II field".into())
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, String> {
    field(bytes, offset).map(u16::from_be_bytes)
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
    field(bytes, offset).map(u32::from_be_bytes)
}

fn f32_at(bytes: &[u8], offset: usize) -> Result<f32, String> {
    field(bytes, offset).map(f32::from_be_bytes)
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
