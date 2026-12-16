//! GOES ABI-L2-CMIPC S3 discovery, NetCDF4/HDF5 decoding, and fixed-grid PNG rendering.

use crate::format_rfc3339_utc;
use crate::polar_radar::Bounds;
use hdf5_reader::{ByteOrder, Datatype, H5Type, Hdf5File, OpenOptions, SliceInfo, SliceInfoElem};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

pub const FRAME_BOUNDS: Bounds = Bounds {
    west: -134.5,
    east: -60.5,
    south: 20.5,
    north: 53.0,
};
pub const MAX_OUTPUT_PIXELS: usize = 4_000_000;
pub const MAX_SOURCE_BYTES: usize = 96 * 1024 * 1024;
const MAX_READ_BYTES: usize = 160 * 1024 * 1024;
const MAX_PARALLEL_DECODE_BYTES: usize = 32 * 1024 * 1024;
const MAX_LISTING_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_TIME_TOLERANCE: time::Duration = time::Duration::minutes(20);
pub const ATTRIBUTION: &str = "NOAA/NESDIS GOES · NOAA Open Data Dissemination";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SatelliteCandidate {
    pub satellite: String,
    pub channel: String,
    pub scan_start: String,
    pub key: String,
    pub url: String,
    pub size_bytes: Option<usize>,
    #[serde(skip)]
    pub scan_unix: i64,
    #[serde(skip)]
    pub(crate) scan_dt: Option<OffsetDateTime>,
}

pub struct SatelliteFrame {
    pub product: String,
    pub satellite: String,
    pub label: String,
    pub bounds: Bounds,
    pub requested_time: String,
    pub retrieved_at: String,
    pub valid_time: String,
    pub update_interval_s: f64,
    pub coverage_fraction: f64,
    pub native_resolution_km: f64,
    pub attribution: String,
    pub source_url: String,
    pub png_bytes: Vec<u8>,
}

fn bucket_url(satellite: &str) -> Option<&'static str> {
    match satellite {
        "G18" => Some("https://noaa-goes18.s3.amazonaws.com"),
        "G19" => Some("https://noaa-goes19.s3.amazonaws.com"),
        _ => None,
    }
}

fn channel_spec(channel: &str) -> Option<(u8, &'static str, f64)> {
    match channel {
        "visible" => Some((2, "Visible (0.64 µm)", 0.5)),
        "infrared" => Some((13, "Clean IR (10.3 µm)", 2.0)),
        _ => None,
    }
}

pub fn choose_satellite(bounds: Bounds) -> &'static str {
    let centre = (bounds.west + bounds.east) * 0.5;
    if centre < -114.0 {
        "G18"
    } else {
        "G19"
    }
}

fn xml_tag<'a>(xml: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = xml.split_once(open)?;
    let (value, _) = rest.split_once(close)?;
    Some(value)
}

fn contains_xml_decl(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut offset = 0;
    while let Some(rel) = text[offset..].find("<!") {
        let pos = offset + rel;
        let tail = &bytes[pos..];
        if (tail.len() >= 9 && tail[..9].eq_ignore_ascii_case(b"<!DOCTYPE"))
            || (tail.len() >= 8 && tail[..8].eq_ignore_ascii_case(b"<!ENTITY"))
        {
            return true;
        }
        offset = pos + 2;
    }
    false
}

fn parse_abi_channel(key: &str) -> Option<u8> {
    let bytes = key.as_bytes();
    for i in 0..bytes.len().saturating_sub(4) {
        if bytes[i] == b'M' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1
                && j + 2 < bytes.len()
                && bytes[j] == b'C'
                && bytes[j + 1].is_ascii_digit()
                && bytes[j + 2].is_ascii_digit()
            {
                if let Ok(ch) = key[j + 1..j + 3].parse::<u8>() {
                    return Some(ch);
                }
            }
        }
    }
    None
}

fn parse_abi_scan_start(key: &str) -> Option<OffsetDateTime> {
    let bytes = key.as_bytes();
    for i in 0..bytes.len().saturating_sub(15) {
        if &bytes[i..i + 2] == b"_s" && bytes[i + 2..i + 15].iter().all(u8::is_ascii_digit) {
            let s = &key[i + 2..i + 15];
            let year: i32 = s[0..4].parse().ok()?;
            let ordinal: u16 = s[4..7].parse().ok()?;
            let hour: u8 = s[7..9].parse().ok()?;
            let minute: u8 = s[9..11].parse().ok()?;
            let second: u8 = s[11..13].parse().ok()?;
            let date = Date::from_ordinal_date(year, ordinal).ok()?;
            let time = Time::from_hms(hour, minute, second).ok()?;
            return Some(PrimitiveDateTime::new(date, time).assume_utc());
        }
    }
    None
}

pub fn parse_listing(
    payload: &[u8],
    satellite: &str,
    channel: &str,
) -> Result<Vec<SatelliteCandidate>, String> {
    let base = bucket_url(satellite).ok_or("unknown GOES satellite or channel")?;
    let (wanted_channel, _, _) =
        channel_spec(channel).ok_or("unknown GOES satellite or channel")?;
    let text = std::str::from_utf8(payload)
        .map_err(|error| format!("GOES listing is not valid XML: {error}"))?;
    if contains_xml_decl(text) || !text.contains("<ListBucketResult") {
        return Err("GOES listing is not valid XML".into());
    }
    let marker = format!("_{satellite}_");
    let mut candidates = Vec::new();
    for chunk in text.split("<Contents>").skip(1) {
        let Some((body, _)) = chunk.split_once("</Contents>") else {
            return Err("GOES listing is not valid XML".into());
        };
        let Some(key) = xml_tag(body, "<Key>", "</Key>") else {
            continue;
        };
        if !key.ends_with(".nc") || !key.contains(&marker) {
            continue;
        }
        if parse_abi_channel(key) != Some(wanted_channel) {
            continue;
        }
        let Some(scan) = parse_abi_scan_start(key) else {
            continue;
        };
        let size_bytes =
            xml_tag(body, "<Size>", "</Size>").and_then(|s| s.trim().parse::<usize>().ok());
        candidates.push(SatelliteCandidate {
            satellite: satellite.to_owned(),
            channel: channel.to_owned(),
            scan_start: format_rfc3339_utc(scan),
            key: key.to_owned(),
            url: format!("{base}/{key}"),
            size_bytes,
            scan_unix: scan.unix_timestamp(),
            scan_dt: Some(scan),
        });
    }
    candidates.sort_by_key(|item| item.scan_dt);
    Ok(candidates)
}

pub fn render_dimensions(bounds: Bounds, resolution_km: f64, max_pixels: usize) -> (usize, usize) {
    let latitude = ((bounds.south + bounds.north) * 0.5).to_radians();
    let width = 2_usize.max(
        ((bounds.east - bounds.west).abs() * 111.2 * latitude.cos().max(0.15) / resolution_km)
            as usize,
    );
    let height =
        2_usize.max(((bounds.north - bounds.south).abs() * 111.2 / resolution_km) as usize);
    let scale = 1.0_f64.min((max_pixels as f64 / (width * height) as f64).sqrt());
    (
        2_usize.max((width as f64 * scale) as usize),
        2_usize.max((height as f64 * scale) as usize),
    )
}

// Keep the source grids packed. A projected frame may sample only a small
// fraction of the image, while the coordinate axes are read in full.
enum SampleKind {
    U8,
    I8,
    U16(ByteOrder),
    I16(ByteOrder),
    F32(ByteOrder),
    F64(ByteOrder),
}

struct Samples {
    raw: Vec<u8>,
    kind: SampleKind,
    fill: Option<f64>,
    scale: f64,
    offset: f64,
}

impl Samples {
    fn value(&self, index: usize) -> f64 {
        let scale_float = |value: f64, tolerance: f64| {
            if !value.is_finite()
                || self
                    .fill
                    .is_some_and(|f| (value - f).abs() <= tolerance * f.abs().max(1.0))
            {
                f64::NAN
            } else {
                value * self.scale + self.offset
            }
        };
        let value = match self.kind {
            SampleKind::U8 => f64::from(self.raw[index]),
            SampleKind::I8 => f64::from(self.raw[index] as i8),
            SampleKind::U16(order) => {
                let bytes = self.raw.as_chunks::<2>().0[index];
                f64::from(match order {
                    ByteOrder::LittleEndian => u16::from_le_bytes(bytes),
                    ByteOrder::BigEndian => u16::from_be_bytes(bytes),
                })
            }
            SampleKind::I16(order) => {
                let bytes = self.raw.as_chunks::<2>().0[index];
                f64::from(match order {
                    ByteOrder::LittleEndian => i16::from_le_bytes(bytes),
                    ByteOrder::BigEndian => i16::from_be_bytes(bytes),
                })
            }
            SampleKind::F32(order) => {
                let bytes = self.raw.as_chunks::<4>().0[index];
                let v = f64::from(match order {
                    ByteOrder::LittleEndian => f32::from_le_bytes(bytes),
                    ByteOrder::BigEndian => f32::from_be_bytes(bytes),
                });
                return scale_float(v, 1e-6);
            }
            SampleKind::F64(order) => {
                let bytes = self.raw.as_chunks::<8>().0[index];
                let v = match order {
                    ByteOrder::LittleEndian => f64::from_le_bytes(bytes),
                    ByteOrder::BigEndian => f64::from_be_bytes(bytes),
                };
                return scale_float(v, 1e-12);
            }
        };
        if self.fill == Some(value) {
            f64::NAN
        } else {
            value * self.scale + self.offset
        }
    }
}

fn read_samples(
    dataset: &hdf5_reader::Dataset,
    expected_len: usize,
    default_fill: Option<f64>,
) -> Result<Samples, String> {
    let raw = dataset.read_raw_bytes().map_err(|e| e.to_string())?;
    let fill = dataset
        .attribute("_FillValue")
        .ok()
        .and_then(|a| a.read_as_f64().ok())
        .or(default_fill);
    let scale = dataset
        .attribute("scale_factor")
        .ok()
        .and_then(|a| a.read_as_f64().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(1.0);
    let offset = dataset
        .attribute("add_offset")
        .ok()
        .and_then(|a| a.read_as_f64().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0);
    let unsigned_attr = dataset
        .attribute("_Unsigned")
        .ok()
        .and_then(|a| a.read_string().ok())
        .is_some_and(|s| s.eq_ignore_ascii_case("true"));
    let kind = match *dataset.dtype() {
        Datatype::FixedPoint {
            size: 1, signed, ..
        } if raw.len() == expected_len => {
            if signed && !unsigned_attr {
                SampleKind::I8
            } else {
                SampleKind::U8
            }
        }
        Datatype::FixedPoint {
            size: 2,
            signed,
            byte_order,
        } if raw.len() == expected_len * 2 => {
            if signed && !unsigned_attr {
                SampleKind::I16(byte_order)
            } else {
                SampleKind::U16(byte_order)
            }
        }
        Datatype::FloatingPoint {
            size: 4,
            byte_order,
        } if raw.len() == expected_len * 4 => SampleKind::F32(byte_order),
        Datatype::FloatingPoint {
            size: 8,
            byte_order,
        } if raw.len() == expected_len * 8 => SampleKind::F64(byte_order),
        _ => return Err("GOES netCDF lacks supported imagery array dtype".into()),
    };
    Ok(Samples {
        raw,
        kind,
        scale,
        offset,
        fill,
    })
}

fn read_axis(dataset: &hdf5_reader::Dataset, len: usize) -> Result<Vec<f64>, String> {
    let samples = read_samples(dataset, len, None)?;
    Ok((0..len).map(|i| samples.value(i)).collect())
}

struct AxisLookup<'a> {
    axis: &'a [f64],
    first: f64,
    min_v: f64,
    max_v: f64,
    ascending: bool,
    ordered: bool,
    scale: f64,
    edges: Vec<f64>,
    inv_edge_span: f64,
    use_tan: bool,
}

#[derive(Clone, Copy)]
struct AxisCursor {
    hint: usize,
    step: isize,
    lo: f64,
    hi: f64,
    idx: usize,
}

impl AxisCursor {
    #[inline(always)]
    const fn new() -> Self {
        Self {
            hint: 0,
            step: 0,
            lo: f64::INFINITY,
            hi: f64::NEG_INFINITY,
            idx: 0,
        }
    }
}

impl<'a> AxisLookup<'a> {
    const SAFE_ANGLE_LIMIT: f64 = 1.4;
    const EDGE_MARGIN: f64 = 1e-11;

    fn new(axis: &'a [f64], use_tan: bool) -> Self {
        let n = axis.len();
        let first = axis[0];
        let last = axis[n - 1];
        let ascending = last > first;
        let min_v = first.min(last);
        let max_v = first.max(last);
        let ordered = axis
            .windows(2)
            .all(|w| if ascending { w[0] < w[1] } else { w[0] > w[1] });
        let scale = (n - 1) as f64 / (last - first);
        let (edges, inv_edge_span) =
            if ordered && min_v >= -Self::SAFE_ANGLE_LIMIT && max_v <= Self::SAFE_ANGLE_LIMIT {
                let transform = |v: f64| if use_tan { v.tan() } else { v.sin() };
                let mut edges = Vec::with_capacity(n + 1);
                if ascending {
                    edges.push(transform(axis[0]));
                    for w in axis.windows(2) {
                        edges.push(transform(0.5 * (w[0] + w[1])));
                    }
                    edges.push(transform(axis[n - 1]));
                } else {
                    edges.push(transform(axis[n - 1]));
                    for i in (1..n).rev() {
                        edges.push(transform(0.5 * (axis[i - 1] + axis[i])));
                    }
                    edges.push(transform(axis[0]));
                }
                let span = edges[n] - edges[0];
                if span > 0.0 && span.is_finite() {
                    (edges, (n as f64) / span)
                } else {
                    (Vec::new(), 0.0)
                }
            } else {
                (Vec::new(), 0.0)
            };
        Self {
            axis,
            first,
            min_v,
            max_v,
            ascending,
            ordered,
            scale,
            edges,
            inv_edge_span,
            use_tan,
        }
    }

    #[inline]
    fn exact_angle(&self, value: f64) -> Option<usize> {
        if !value.is_finite() || value < self.min_v || value > self.max_v {
            return None;
        }
        let n = self.axis.len();
        let before = |&entry: &f64| {
            if self.ascending {
                entry < value
            } else {
                entry > value
            }
        };
        let guess = (((value - self.first) * self.scale) as usize).min(n - 2);
        let lower = if self.ordered && before(&self.axis[guess]) && !before(&self.axis[guess + 1]) {
            guess
        } else {
            self.axis.partition_point(before).clamp(1, n - 1) - 1
        };
        let upper = lower + 1;
        Some(
            if (self.axis[upper] - value).abs() < (self.axis[lower] - value).abs() {
                upper
            } else {
                lower
            },
        )
    }

    #[inline(always)]
    fn bin_to_index(&self, bin: usize) -> usize {
        if self.ascending {
            bin
        } else {
            self.axis.len() - 1 - bin
        }
    }

    #[inline(always)]
    fn accept_bin(&self, u: f64, bin: usize, cursor: &mut AxisCursor) -> Option<usize> {
        let lo = self.edges[bin] + Self::EDGE_MARGIN;
        let hi = self.edges[bin + 1] - Self::EDGE_MARGIN;
        if u > lo && u < hi {
            let idx = self.bin_to_index(bin);
            cursor.step = bin as isize - cursor.hint as isize;
            cursor.hint = bin;
            cursor.lo = lo;
            cursor.hi = hi;
            cursor.idx = idx;
            Some(idx)
        } else {
            None
        }
    }

    #[inline(always)]
    fn lookup_ratio(&self, u: f64, cursor: &mut AxisCursor) -> Option<usize> {
        if u > cursor.lo && u < cursor.hi {
            return Some(cursor.idx);
        }
        self.lookup_ratio_slow(u, cursor)
    }

    #[inline]
    fn lookup_ratio_slow(&self, u: f64, cursor: &mut AxisCursor) -> Option<usize> {
        if !u.is_finite() {
            return None;
        }
        let edges = &self.edges;
        if edges.is_empty() {
            let angle = if self.use_tan { u.atan() } else { u.asin() };
            return self.exact_angle(angle);
        }
        let n = self.axis.len();
        let lo0 = edges[0];
        let hi_n = edges[n];
        if u < lo0 - Self::EDGE_MARGIN || u > hi_n + Self::EDGE_MARGIN {
            return None;
        }
        if u <= lo0 + Self::EDGE_MARGIN || u >= hi_n - Self::EDGE_MARGIN {
            let angle = if self.use_tan { u.atan() } else { u.asin() };
            return self.exact_angle(angle);
        }
        let pred = (cursor.hint as isize + cursor.step).clamp(0, (n - 1) as isize) as usize;
        if let Some(idx) = self.accept_bin(u, pred, cursor) {
            return Some(idx);
        }
        if pred + 1 < n {
            if let Some(idx) = self.accept_bin(u, pred + 1, cursor) {
                return Some(idx);
            }
        }
        if pred > 0 {
            if let Some(idx) = self.accept_bin(u, pred - 1, cursor) {
                return Some(idx);
            }
        }
        let g = (((u - lo0) * self.inv_edge_span) as usize).min(n - 1);
        if let Some(idx) = self.accept_bin(u, g, cursor) {
            return Some(idx);
        }
        let b = edges
            .partition_point(|&e| e <= u)
            .saturating_sub(1)
            .min(n - 1);
        if let Some(idx) = self.accept_bin(u, b, cursor) {
            return Some(idx);
        }
        let angle = if self.use_tan { u.atan() } else { u.asin() };
        self.exact_angle(angle)
    }
}

#[cfg(test)]
fn axis_lookup(axis: &[f64]) -> impl Fn(f64) -> Option<usize> + '_ {
    let lookup = AxisLookup::new(axis, true);
    move |value| lookup.exact_angle(value)
}

struct SampleMeta {
    fill: Option<f64>,
    scale: f64,
    offset: f64,
    unsigned_attr: bool,
}

fn read_sample_meta(dataset: &hdf5_reader::Dataset, default_fill: Option<f64>) -> SampleMeta {
    let fill = dataset
        .attribute("_FillValue")
        .ok()
        .and_then(|a| a.read_as_f64().ok())
        .or(default_fill);
    let scale = dataset
        .attribute("scale_factor")
        .ok()
        .and_then(|a| a.read_as_f64().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(1.0);
    let offset = dataset
        .attribute("add_offset")
        .ok()
        .and_then(|a| a.read_as_f64().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0);
    let unsigned_attr = dataset
        .attribute("_Unsigned")
        .ok()
        .and_then(|a| a.read_string().ok())
        .is_some_and(|s| s.eq_ignore_ascii_case("true"));
    SampleMeta {
        fill,
        scale,
        offset,
        unsigned_attr,
    }
}

enum TypedData {
    U8(Vec<u8>),
    I8(Vec<i8>),
    U16(Vec<u16>),
    I16(Vec<i16>),
    F32(Vec<f32>),
    F64(Vec<f64>),
}

struct GridSamples {
    data: TypedData,
    unsigned_attr: bool,
    fill: Option<f64>,
    scale: f64,
    offset: f64,
}

impl GridSamples {
    #[inline]
    fn value(&self, index: usize) -> f64 {
        let scale_float = |value: f64, tolerance: f64| {
            if !value.is_finite()
                || self
                    .fill
                    .is_some_and(|f| (value - f).abs() <= tolerance * f.abs().max(1.0))
            {
                f64::NAN
            } else {
                value * self.scale + self.offset
            }
        };
        let value = match &self.data {
            TypedData::U8(v) => f64::from(v[index]),
            TypedData::I8(v) => {
                if self.unsigned_attr {
                    f64::from(v[index] as u8)
                } else {
                    f64::from(v[index])
                }
            }
            TypedData::U16(v) => f64::from(v[index]),
            TypedData::I16(v) => {
                if self.unsigned_attr {
                    f64::from(v[index] as u16)
                } else {
                    f64::from(v[index])
                }
            }
            TypedData::F32(v) => return scale_float(f64::from(v[index]), 1e-6),
            TypedData::F64(v) => return scale_float(v[index], 1e-12),
        };
        if self.fill == Some(value) {
            f64::NAN
        } else {
            value * self.scale + self.offset
        }
    }

    fn build_dqf_ok_byte_lut(&self) -> Option<[bool; 256]> {
        let signed = match &self.data {
            TypedData::U8(_) => false,
            TypedData::I8(_) => !self.unsigned_attr,
            _ => return None,
        };
        let mut lut = [false; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let raw_f = if signed {
                f64::from(i as i8)
            } else {
                f64::from(i as u8)
            };
            if self.fill != Some(raw_f) {
                let flag = raw_f * self.scale + self.offset;
                *slot = flag.is_finite() && flag <= 1.0;
            }
        }
        Some(lut)
    }

    fn build_visible_lut(&self, total_pixels: usize) -> Option<Vec<[u8; 2]>> {
        let (len, signed) = match &self.data {
            TypedData::U8(_) => (256, false),
            TypedData::I8(_) => (256, !self.unsigned_attr),
            TypedData::U16(_) if total_pixels >= 65_536 => (65_536, false),
            TypedData::I16(_) if total_pixels >= 65_536 => (65_536, !self.unsigned_attr),
            _ => return None,
        };
        let mut lut = vec![[0_u8; 2]; len];
        for (i, slot) in lut.iter_mut().enumerate() {
            let raw_f = if len == 256 {
                if signed {
                    f64::from(i as i8)
                } else {
                    f64::from(i as u8)
                }
            } else if signed {
                f64::from(i as i16)
            } else {
                f64::from(i as u16)
            };
            if self.fill == Some(raw_f) {
                continue;
            }
            let val = raw_f * self.scale + self.offset;
            if !val.is_finite() {
                continue;
            }
            let grey = if val <= 0.0 {
                0
            } else if val >= 1.2 {
                255
            } else {
                colour_visible_grey(val)
            };
            *slot = [grey, 255];
        }
        Some(lut)
    }

    fn build_infrared_lut(&self, total_pixels: usize) -> Option<Vec<[u8; 4]>> {
        let (len, signed) = match &self.data {
            TypedData::U8(_) => (256, false),
            TypedData::I8(_) => (256, !self.unsigned_attr),
            TypedData::U16(_) if total_pixels >= 65_536 => (65_536, false),
            TypedData::I16(_) if total_pixels >= 65_536 => (65_536, !self.unsigned_attr),
            _ => return None,
        };
        let mut lut = vec![[0_u8; 4]; len];
        for (i, slot) in lut.iter_mut().enumerate() {
            let raw_f = if len == 256 {
                if signed {
                    f64::from(i as i8)
                } else {
                    f64::from(i as u8)
                }
            } else if signed {
                f64::from(i as i16)
            } else {
                f64::from(i as u16)
            };
            if self.fill == Some(raw_f) {
                continue;
            }
            let val = raw_f * self.scale + self.offset;
            if !val.is_finite() {
                continue;
            }
            let rgb = if val >= 310.0 {
                [15, 20, 30]
            } else if val <= 190.0 {
                [255, 255, 255]
            } else {
                colour_infrared(val)
            };
            *slot = [rgb[0], rgb[1], rgb[2], 255];
        }
        Some(lut)
    }
}

fn try_alloc_vec<T: Default + Copy>(len: usize) -> Result<Vec<T>, String> {
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| "GOES decoded grid exceeded available memory".to_owned())?;
    out.resize(len, T::default());
    Ok(out)
}

fn checked_region_elems(
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    elem_size: usize,
) -> Result<(usize, usize, usize, usize), String> {
    let Some(sub_ny) = y1.checked_sub(y0).filter(|&n| n > 0) else {
        return Err("GOES region selection is empty".into());
    };
    let Some(sub_nx) = x1.checked_sub(x0).filter(|&n| n > 0) else {
        return Err("GOES region selection is empty".into());
    };
    let total_elems = sub_ny
        .checked_mul(sub_nx)
        .ok_or_else(|| "GOES decoded grid exceeds safety limit".to_owned())?;
    let total_bytes = total_elems
        .checked_mul(elem_size)
        .ok_or_else(|| "GOES decoded grid exceeds safety limit".to_owned())?;
    if total_bytes > MAX_READ_BYTES {
        return Err(format!(
            "GOES decoded grid ({total_bytes} bytes) exceeds safety limit ({MAX_READ_BYTES} bytes)"
        ));
    }
    Ok((sub_ny, sub_nx, total_elems, total_bytes))
}

fn read_slice_2d<T: H5Type>(
    dataset: &hdf5_reader::Dataset,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> Result<Vec<T>, String> {
    let selection = SliceInfo {
        selections: vec![
            SliceInfoElem::Slice {
                start: y0 as u64,
                end: y1 as u64,
                step: 1,
            },
            SliceInfoElem::Slice {
                start: x0 as u64,
                end: x1 as u64,
                step: 1,
            },
        ],
    };
    let arr = dataset
        .read_slice::<T>(&selection)
        .map_err(|e| e.to_string())?;
    let expected = (y1 - y0)
        .checked_mul(x1 - x0)
        .ok_or_else(|| "GOES decoded grid exceeds safety limit".to_owned())?;
    let (vec, offset) = arr.into_raw_vec_and_offset();
    if offset == Some(0) && vec.len() == expected {
        Ok(vec)
    } else {
        Err("GOES slice storage was not contiguous".into())
    }
}

fn read_typed_region<T: H5Type + Default + Copy + Send + Sync>(
    dataset: &hdf5_reader::Dataset,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    workers: usize,
    decode_budget_bytes: usize,
) -> Result<Vec<T>, String> {
    read_typed_region_with(
        dataset.chunks().as_deref(),
        y0,
        y1,
        x0,
        x1,
        workers,
        decode_budget_bytes,
        |r0, r1, c0, c1| read_slice_2d::<T>(dataset, r0, r1, c0, c1),
    )
}

#[allow(clippy::too_many_arguments)]
fn read_typed_region_with<T, F>(
    chunks: Option<&[u32]>,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    workers: usize,
    decode_budget_bytes: usize,
    read_slice: F,
) -> Result<Vec<T>, String>
where
    T: Default + Copy + Send + Sync,
    F: Fn(usize, usize, usize, usize) -> Result<Vec<T>, String> + Sync,
{
    let elem_size = std::mem::size_of::<T>();
    let (sub_ny, sub_nx, total_elems, total_bytes) =
        checked_region_elems(y0, y1, x0, x1, elem_size)?;
    let Some(chunks) = chunks else {
        return read_slice(y0, y1, x0, x1);
    };
    if workers <= 1 || chunks.len() != 2 || decode_budget_bytes == 0 {
        return read_slice(y0, y1, x0, x1);
    }
    let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX).max(1);
    let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX).max(1);
    let cr0 = y0 / cy;
    let cr1 = (y1 - 1) / cy;
    let cc0 = x0 / cx;
    let cc1 = (x1 - 1) / cx;
    let num_cr = cr1 - cr0 + 1;
    let num_cc = cc1 - cc0 + 1;
    if num_cr.saturating_mul(num_cc) <= 1 {
        return read_slice(y0, y1, x0, x1);
    }
    let chunk_bytes = cy.saturating_mul(cx).saturating_mul(elem_size);
    if num_cr >= workers || num_cc == 1 {
        let strip_bytes = cy.min(sub_ny) * sub_nx * elem_size;
        let default_bands = workers.min(num_cr);
        let (bands_count, max_cr_per_call) = if total_bytes
            .saturating_add(default_bands.saturating_mul(chunk_bytes))
            <= decode_budget_bytes
        {
            (default_bands, num_cr.div_ceil(default_bands))
        } else {
            let worker_min_bytes = strip_bytes.saturating_add(chunk_bytes);
            let max_workers = decode_budget_bytes / worker_min_bytes;
            if max_workers <= 1 {
                return read_slice(y0, y1, x0, x1);
            }
            let bands_count = workers.min(num_cr).min(max_workers);
            let worker_slice_budget =
                (decode_budget_bytes / bands_count).saturating_sub(chunk_bytes);
            (bands_count, (worker_slice_budget / strip_bytes).max(1))
        };
        let mut bands = Vec::with_capacity(bands_count);
        let cr_per_band = num_cr.div_ceil(bands_count);
        for b in 0..bands_count {
            let b_cr0 = cr0 + b * cr_per_band;
            if b_cr0 > cr1 {
                break;
            }
            let b_cr1 = b_cr0.saturating_add(cr_per_band - 1).min(cr1);
            let r0 = b_cr0.saturating_mul(cy).max(y0);
            let r1 = b_cr1.saturating_add(1).saturating_mul(cy).min(y1);
            bands.push((b_cr0, b_cr1, r0, r1));
        }
        let mut out = try_alloc_vec::<T>(total_elems)?;
        let mut slices: Vec<(usize, usize, usize, &mut [T])> = Vec::with_capacity(bands.len());
        let mut rest = out.as_mut_slice();
        for (b_cr0, b_cr1, r0, r1) in bands {
            let len = (r1 - r0) * sub_nx;
            let (head, tail) = rest.split_at_mut(len);
            slices.push((b_cr0, b_cr1, r0, head));
            rest = tail;
        }
        let failed = AtomicBool::new(false);
        let read_ref = &read_slice;
        let failed_ref = &failed;
        let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = slices
                .into_iter()
                .map(|(b_cr0, b_cr1, band_r0, dst)| {
                    scope.spawn(move || {
                        let mut cur_cr = b_cr0;
                        loop {
                            if failed_ref.load(Ordering::Relaxed) {
                                return Ok(());
                            }
                            let sub_cr1 = cur_cr.saturating_add(max_cr_per_call - 1).min(b_cr1);
                            let r0 = cur_cr.saturating_mul(cy).max(y0);
                            let r1 = sub_cr1.saturating_add(1).saturating_mul(cy).min(y1);
                            let band = match read_ref(r0, r1, x0, x1) {
                                Ok(band) => band,
                                Err(err) => {
                                    failed_ref.store(true, Ordering::Relaxed);
                                    return Err(err);
                                }
                            };
                            let dst_start = (r0 - band_r0) * sub_nx;
                            dst[dst_start..dst_start + band.len()].copy_from_slice(&band);
                            if sub_cr1 == b_cr1 {
                                break;
                            }
                            cur_cr = sub_cr1 + 1;
                        }
                        Ok(())
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("hdf5 band worker"))
                .collect()
        });
        for res in results {
            res?;
        }
        return Ok(out);
    }

    let single_tile_bytes = cy.min(sub_ny) * cx.min(sub_nx) * elem_size;
    let worker_min_bytes = single_tile_bytes.saturating_add(chunk_bytes);
    let max_workers = decode_budget_bytes / worker_min_bytes;
    if max_workers <= 1 {
        return read_slice(y0, y1, x0, x1);
    }
    let total_chunks = num_cr.saturating_mul(num_cc);
    let active_workers = workers.min(max_workers).min(total_chunks);
    if active_workers <= 1 {
        return read_slice(y0, y1, x0, x1);
    }
    let worker_slice_budget = (decode_budget_bytes / active_workers).saturating_sub(chunk_bytes);
    let max_cc_per_group = (worker_slice_budget / single_tile_bytes).max(1);
    let target_col_groups = (active_workers * 4).div_ceil(num_cr).min(num_cc);
    let cc_per_group = num_cc.div_ceil(target_col_groups).min(max_cc_per_group);
    let num_col_groups = num_cc.div_ceil(cc_per_group);
    let total_items = num_cr.saturating_mul(num_col_groups);
    let active_workers = active_workers.min(total_items);
    if active_workers <= 1 {
        return read_slice(y0, y1, x0, x1);
    }

    let out = Mutex::new(try_alloc_vec::<T>(total_elems)?);
    let next_item = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let out_ref = &out;
    let next_ref = &next_item;
    let failed_ref = &failed;
    let read_ref = &read_slice;
    let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..active_workers)
            .map(|_| {
                scope.spawn(move || {
                    loop {
                        if failed_ref.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                        if idx >= total_items {
                            break;
                        }
                        let cr = cr0 + idx / num_col_groups;
                        let cg = idx % num_col_groups;
                        let g_cc0 = cc0 + cg * cc_per_group;
                        let g_cc1 = g_cc0.saturating_add(cc_per_group - 1).min(cc1);
                        let r0 = cr.saturating_mul(cy).max(y0);
                        let r1 = cr.saturating_add(1).saturating_mul(cy).min(y1);
                        let c0 = g_cc0.saturating_mul(cx).max(x0);
                        let c1 = g_cc1.saturating_add(1).saturating_mul(cx).min(x1);
                        let data = match read_ref(r0, r1, c0, c1) {
                            Ok(data) => data,
                            Err(err) => {
                                failed_ref.store(true, Ordering::Relaxed);
                                return Err(err);
                            }
                        };
                        let tile_w = c1 - c0;
                        let mut dst = out_ref.lock().unwrap_or_else(|e| e.into_inner());
                        for r in 0..(r1 - r0) {
                            let dst_start = (r0 - y0 + r) * sub_nx + (c0 - x0);
                            let src_start = r * tile_w;
                            dst[dst_start..dst_start + tile_w]
                                .copy_from_slice(&data[src_start..src_start + tile_w]);
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("hdf5 tile worker"))
            .collect()
    });
    for res in results {
        res?;
    }
    Ok(out.into_inner().unwrap_or_else(|e| e.into_inner()))
}

#[allow(clippy::too_many_arguments)]
fn read_grid_samples(
    dataset: &hdf5_reader::Dataset,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    default_fill: Option<f64>,
    workers: usize,
    decode_budget_bytes: usize,
) -> Result<GridSamples, String> {
    let meta = read_sample_meta(dataset, default_fill);
    let data = match *dataset.dtype() {
        Datatype::FixedPoint {
            size: 1,
            signed: false,
            ..
        } => TypedData::U8(read_typed_region::<u8>(
            dataset,
            y0,
            y1,
            x0,
            x1,
            workers,
            decode_budget_bytes,
        )?),
        Datatype::FixedPoint {
            size: 1,
            signed: true,
            ..
        } => TypedData::I8(read_typed_region::<i8>(
            dataset,
            y0,
            y1,
            x0,
            x1,
            workers,
            decode_budget_bytes,
        )?),
        Datatype::FixedPoint {
            size: 2,
            signed: false,
            ..
        } => TypedData::U16(read_typed_region::<u16>(
            dataset,
            y0,
            y1,
            x0,
            x1,
            workers,
            decode_budget_bytes,
        )?),
        Datatype::FixedPoint {
            size: 2,
            signed: true,
            ..
        } => TypedData::I16(read_typed_region::<i16>(
            dataset,
            y0,
            y1,
            x0,
            x1,
            workers,
            decode_budget_bytes,
        )?),
        Datatype::FloatingPoint { size: 4, .. } => TypedData::F32(read_typed_region::<f32>(
            dataset,
            y0,
            y1,
            x0,
            x1,
            workers,
            decode_budget_bytes,
        )?),
        Datatype::FloatingPoint { size: 8, .. } => TypedData::F64(read_typed_region::<f64>(
            dataset,
            y0,
            y1,
            x0,
            x1,
            workers,
            decode_budget_bytes,
        )?),
        _ => return Err("GOES netCDF lacks supported imagery array dtype".into()),
    };
    Ok(GridSamples {
        data,
        unsigned_attr: meta.unsigned_attr,
        fill: meta.fill,
        scale: meta.scale,
        offset: meta.offset,
    })
}

#[inline]
fn colour_visible_grey(value: f64) -> u8 {
    let brightness = (value.clamp(0.0, 1.2) / 1.2).sqrt();
    (brightness * 255.0).round() as u8
}

#[cfg(test)]
fn colour_visible(value: f64) -> [u8; 3] {
    let grey = colour_visible_grey(value);
    [grey, grey, grey]
}

fn colour_infrared(value: f64) -> [u8; 3] {
    let norm = ((310.0 - value) / 120.0).clamp(0.0, 1.0);
    let stops: [(f64, [f64; 3]); 5] = [
        (0.0, [15.0, 20.0, 30.0]),
        (0.35, [95.0, 110.0, 175.0]),
        (0.58, [230.0, 230.0, 255.0]),
        (0.78, [250.0, 120.0, 80.0]),
        (1.0, [255.0, 255.0, 255.0]),
    ];
    let high = stops
        .partition_point(|(s, _)| *s <= norm)
        .min(stops.len() - 1);
    let low = high.saturating_sub(1);
    let (s0, c0) = stops[low];
    let (s1, c1) = stops[high];
    let frac = if s1 > s0 {
        ((norm - s0) / (s1 - s0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    [
        (c0[0] + frac * (c1[0] - c0[0])).round() as u8,
        (c0[1] + frac * (c1[1] - c0[1])).round() as u8,
        (c0[2] + frac * (c1[2] - c0[2])).round() as u8,
    ]
}

struct ProjectionGeom {
    e2: f64,
    ratio_sq: f64,
    inv_ratio_sq: f64,
    semi_minor: f64,
    r_sat: f64,
    sweep_y: bool,
}

impl ProjectionGeom {
    #[inline]
    fn row_constants(&self, lat: f64) -> (f64, f64, f64, f64) {
        let phi = lat.to_radians();
        let phi_c = (self.ratio_sq * phi.tan()).atan();
        let cos_phic = phi_c.cos();
        let sin_phic = phi_c.sin();
        let r_c = self.semi_minor / (1.0 - self.e2 * cos_phic * cos_phic).sqrt();
        let r_xy = r_c * cos_phic;
        let sz = r_c * sin_phic;
        let sz2 = sz * sz;
        let sz2_scaled = self.inv_ratio_sq * sz * sz;
        (r_xy, sz, sz2, sz2_scaled)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn project_cell(
        &self,
        r_xy: f64,
        sz: f64,
        sz2: f64,
        sz2_scaled: f64,
        sin_lam: f64,
        cos_lam: f64,
        x_lookup: &AxisLookup<'_>,
        y_lookup: &AxisLookup<'_>,
        x_cursor: &mut AxisCursor,
        y_cursor: &mut AxisCursor,
    ) -> Option<(usize, usize)> {
        let sx = self.r_sat - r_xy * cos_lam;
        let sy = -r_xy * sin_lam;
        let sy2 = sy * sy;
        if self.r_sat * (self.r_sat - sx) < sy2 + sz2_scaled {
            return None;
        }
        if self.sweep_y {
            let xi = x_lookup.lookup_ratio(-sy / sx, x_cursor)?;
            let dist = (sx * sx + sy2 + sz2).sqrt();
            let yi = y_lookup.lookup_ratio(sz / dist, y_cursor)?;
            Some((xi, yi))
        } else {
            let yi = y_lookup.lookup_ratio(sz / sx, y_cursor)?;
            let dist = (sx * sx + sy2 + sz2).sqrt();
            let xi = x_lookup.lookup_ratio(-sy / dist, x_cursor)?;
            Some((xi, yi))
        }
    }
}

fn sub_satellite_within_bounds(bounds: Bounds, lon_origin: f64) -> bool {
    if !lon_origin.is_finite() || !bounds.west.is_finite() || !bounds.east.is_finite() {
        return false;
    }
    let span = bounds.east - bounds.west;
    if span <= 0.0 {
        return false;
    }
    if span > 360.0 {
        return true;
    }
    let offset = (lon_origin - bounds.west).rem_euclid(360.0);
    offset > 0.0 && offset < span
}

#[allow(clippy::too_many_arguments)]
fn needed_source_window(
    bounds: Bounds,
    lon_origin: f64,
    width: usize,
    height_px: usize,
    ny: usize,
    nx: usize,
    longitude: &[(f64, f64)],
    x_lookup: &AxisLookup<'_>,
    y_lookup: &AxisLookup<'_>,
    geom: &ProjectionGeom,
) -> (usize, usize, usize, usize) {
    if width == 0
        || height_px == 0
        || !x_lookup.ordered
        || !y_lookup.ordered
        || !lon_origin.is_finite()
        || !(geom.semi_minor > 0.0
            && geom.e2 >= 0.0
            && geom.e2 < 1.0
            && geom.r_sat.is_finite()
            && geom.r_sat > geom.semi_minor / (1.0 - geom.e2).sqrt())
        || ny.saturating_mul(nx) < 65_536
    {
        return (0, ny, 0, nx);
    }
    let mut min_x = nx;
    let mut max_x = 0_usize;
    let mut min_y = ny;
    let mut max_y = 0_usize;
    let mut x_cursor = AxisCursor::new();
    let mut y_cursor = AxisCursor::new();

    let mut visit = |r_xy: f64, sz: f64, sz2: f64, sz2_scaled: f64, sin_lam: f64, cos_lam: f64| {
        let (xi, yi) = geom.project_cell(
            r_xy,
            sz,
            sz2,
            sz2_scaled,
            sin_lam,
            cos_lam,
            x_lookup,
            y_lookup,
            &mut x_cursor,
            &mut y_cursor,
        )?;
        min_x = min_x.min(xi);
        max_x = max_x.max(xi);
        min_y = min_y.min(yi);
        max_y = max_y.max(yi);
        Some(())
    };

    for lat in [bounds.north, bounds.south] {
        let (r_xy, sz, sz2, sz2_scaled) = geom.row_constants(lat);
        for &(sin_lam, cos_lam) in longitude {
            if visit(r_xy, sz, sz2, sz2_scaled, sin_lam, cos_lam).is_none() {
                return (0, ny, 0, nx);
            }
        }
    }
    if bounds.south < 0.0 && 0.0 < bounds.north {
        let (r_xy, sz, sz2, sz2_scaled) = geom.row_constants(0.0);
        for &(sin_lam, cos_lam) in longitude {
            if visit(r_xy, sz, sz2, sz2_scaled, sin_lam, cos_lam).is_none() {
                return (0, ny, 0, nx);
            }
        }
    }
    let sub_sat = sub_satellite_within_bounds(bounds, lon_origin);
    let left_lon = longitude[0];
    let right_lon = longitude[width - 1];
    for row in 0..height_px {
        let lat = if height_px > 1 {
            bounds.north + (bounds.south - bounds.north) * (row as f64) / ((height_px - 1) as f64)
        } else {
            bounds.north
        };
        let (r_xy, sz, sz2, sz2_scaled) = geom.row_constants(lat);
        if visit(r_xy, sz, sz2, sz2_scaled, left_lon.0, left_lon.1).is_none()
            || visit(r_xy, sz, sz2, sz2_scaled, right_lon.0, right_lon.1).is_none()
            || (sub_sat && visit(r_xy, sz, sz2, sz2_scaled, 0.0, 1.0).is_none())
        {
            return (0, ny, 0, nx);
        }
    }
    if min_x > max_x || min_y > max_y {
        return (0, ny, 0, nx);
    }
    let y0 = min_y.saturating_sub(2);
    let y1 = (max_y + 3).min(ny);
    let x0 = min_x.saturating_sub(2);
    let x1 = (max_x + 3).min(nx);
    (y0, y1, x0, x1)
}

enum DqfCheck<'a> {
    None,
    U8MaxOne(&'a [u8]),
    U8(&'a [u8], [bool; 256]),
    I8(&'a [i8], [bool; 256]),
    Slow(&'a GridSamples),
}

impl<'a> DqfCheck<'a> {
    fn from_opt(dqf: Option<&'a GridSamples>) -> Self {
        let Some(dqf) = dqf else {
            return Self::None;
        };
        if let Some(lut) = dqf.build_dqf_ok_byte_lut() {
            match &dqf.data {
                TypedData::U8(v) => {
                    if lut[0] && lut[1] && lut[2..].iter().all(|&ok| !ok) {
                        return Self::U8MaxOne(v);
                    }
                    return Self::U8(v, lut);
                }
                TypedData::I8(v) => return Self::I8(v, lut),
                _ => {}
            }
        }
        Self::Slow(dqf)
    }

    #[inline(always)]
    fn is_ok(&self, cell: usize) -> bool {
        match self {
            Self::None => true,
            Self::U8MaxOne(v) => v[cell] <= 1,
            Self::U8(v, lut) => lut[v[cell] as usize],
            Self::I8(v, lut) => lut[v[cell] as u8 as usize],
            Self::Slow(q) => {
                let flag = q.value(cell);
                flag.is_finite() && flag <= 1.0
            }
        }
    }
}

struct RenderGrid<'a> {
    width: usize,
    height_px: usize,
    bounds: Bounds,
    longitude: &'a [(f64, f64)],
    x_lookup: &'a AxisLookup<'a>,
    y_lookup: &'a AxisLookup<'a>,
    y_off: usize,
    x_off: usize,
    sub_ny: usize,
    sub_nx: usize,
    geom: &'a ProjectionGeom,
    workers: usize,
}

fn render_rows<const BPP: usize, F>(
    out: &mut [u8],
    grid: &RenderGrid<'_>,
    sample_pixel: F,
) -> Option<usize>
where
    F: Fn(usize, &mut [u8]) -> bool + Sync,
{
    let rows_per_chunk = grid.height_px.div_ceil(grid.workers).max(1);
    let row_bytes = grid.width * BPP;
    let sample_ref = &sample_pixel;
    let out_of_window = AtomicBool::new(false);
    let oow_ref = &out_of_window;
    let counts: Vec<usize> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut row_start = 0;
        for chunk in out.chunks_mut(rows_per_chunk * row_bytes) {
            let chunk_rows = chunk.len() / row_bytes;
            let first_row = row_start;
            row_start += chunk_rows;
            handles.push(scope.spawn(move || {
                let mut local_valid = 0_usize;
                for local_row in 0..chunk_rows {
                    if oow_ref.load(Ordering::Relaxed) {
                        return 0;
                    }
                    let row = first_row + local_row;
                    let lat = if grid.height_px > 1 {
                        grid.bounds.north
                            + (grid.bounds.south - grid.bounds.north) * (row as f64)
                                / ((grid.height_px - 1) as f64)
                    } else {
                        grid.bounds.north
                    };
                    let (r_xy, sz, sz2, sz2_scaled) = grid.geom.row_constants(lat);
                    let row_slice = &mut chunk[local_row * row_bytes..(local_row + 1) * row_bytes];
                    let mut x_cursor = AxisCursor::new();
                    let mut y_cursor = AxisCursor::new();
                    for (col, &(sin_lam, cos_lam)) in grid.longitude.iter().enumerate() {
                        let Some((xi, yi)) = grid.geom.project_cell(
                            r_xy,
                            sz,
                            sz2,
                            sz2_scaled,
                            sin_lam,
                            cos_lam,
                            grid.x_lookup,
                            grid.y_lookup,
                            &mut x_cursor,
                            &mut y_cursor,
                        ) else {
                            continue;
                        };
                        let (Some(local_y), Some(local_x)) =
                            (yi.checked_sub(grid.y_off), xi.checked_sub(grid.x_off))
                        else {
                            oow_ref.store(true, Ordering::Relaxed);
                            return 0;
                        };
                        if local_y >= grid.sub_ny || local_x >= grid.sub_nx {
                            oow_ref.store(true, Ordering::Relaxed);
                            return 0;
                        }
                        let cell = local_y * grid.sub_nx + local_x;
                        let px = col * BPP;
                        if sample_ref(cell, &mut row_slice[px..px + BPP]) {
                            local_valid += 1;
                        }
                    }
                }
                local_valid
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().expect("satellite worker"))
            .collect()
    });
    if out_of_window.load(Ordering::Relaxed) {
        None
    } else {
        Some(counts.into_iter().sum())
    }
}

fn render_lut_grid<const BPP: usize>(
    out: &mut [u8],
    grid: &RenderGrid<'_>,
    data: &TypedData,
    lut: &[[u8; BPP]],
    dqf: &DqfCheck<'_>,
) -> Option<usize> {
    macro_rules! run_lut {
        ($raw:expr, $conv:expr) => {
            render_rows::<BPP, _>(out, grid, |cell, dst| {
                if !dqf.is_ok(cell) {
                    return false;
                }
                let px = lut[$conv($raw[cell])];
                if px[BPP - 1] == 0 {
                    return false;
                }
                dst.copy_from_slice(&px);
                true
            })
        };
    }
    match data {
        TypedData::I16(raw) => run_lut!(raw, |v: i16| v as u16 as usize),
        TypedData::U16(raw) => run_lut!(raw, |v: u16| v as usize),
        TypedData::U8(raw) => run_lut!(raw, |v: u8| v as usize),
        TypedData::I8(raw) => run_lut!(raw, |v: i8| v as u8 as usize),
        TypedData::F32(_) | TypedData::F64(_) => unreachable!("LUT only built for integer data"),
    }
}

fn render_samples_window(
    data: &GridSamples,
    dqf: Option<&GridSamples>,
    grid: &RenderGrid<'_>,
    visible: bool,
    total_pixels: usize,
) -> Option<(Vec<u8>, png::ColorType, usize)> {
    let dqf_check = DqfCheck::from_opt(dqf);
    if visible {
        let mut ga = vec![0_u8; total_pixels * 2];
        let valid = if let Some(lut) = data.build_visible_lut(total_pixels) {
            render_lut_grid::<2>(&mut ga, grid, &data.data, &lut, &dqf_check)?
        } else {
            render_rows::<2, _>(&mut ga, grid, |cell, dst| {
                let val = data.value(cell);
                if !val.is_finite() || !dqf_check.is_ok(cell) {
                    return false;
                }
                dst[0] = colour_visible_grey(val);
                dst[1] = 255;
                true
            })?
        };
        Some((ga, png::ColorType::GrayscaleAlpha, valid))
    } else {
        let mut rgba = vec![0_u8; total_pixels * 4];
        let valid = if let Some(lut) = data.build_infrared_lut(total_pixels) {
            render_lut_grid::<4>(&mut rgba, grid, &data.data, &lut, &dqf_check)?
        } else {
            render_rows::<4, _>(&mut rgba, grid, |cell, dst| {
                let val = data.value(cell);
                if !val.is_finite() || !dqf_check.is_ok(cell) {
                    return false;
                }
                let rgb = colour_infrared(val);
                dst[0] = rgb[0];
                dst[1] = rgb[1];
                dst[2] = rgb[2];
                dst[3] = 255;
                true
            })?
        };
        Some((rgba, png::ColorType::Rgba, valid))
    }
}

fn hdf5_open_options() -> OpenOptions {
    OpenOptions {
        chunk_cache_bytes: 0,
        max_chunk_bytes: 32 * 1024 * 1024,
        max_read_bytes: MAX_READ_BYTES,
        max_object_header_bytes: 4 * 1024 * 1024,
        ..Default::default()
    }
}

fn validate_render_inputs(
    payload_len: usize,
    bounds: Bounds,
    channel: &str,
) -> Result<f64, String> {
    let (_, _, source_resolution) =
        channel_spec(channel).ok_or_else(|| format!("unsupported imagery choice {channel:?}"))?;
    if !bounds.west.is_finite()
        || !bounds.east.is_finite()
        || !bounds.south.is_finite()
        || !bounds.north.is_finite()
        || !(-180.0..=180.0).contains(&bounds.west)
        || !(-180.0..=180.0).contains(&bounds.east)
        || bounds.west >= bounds.east
        || !(-90.0..=90.0).contains(&bounds.south)
        || !(-90.0..=90.0).contains(&bounds.north)
        || bounds.south >= bounds.north
    {
        return Err("map bounds are outside ordered lon/lat limits".into());
    }
    if payload_len == 0 || payload_len > MAX_SOURCE_BYTES {
        return Err("GOES source payload is empty or too large".into());
    }
    Ok(source_resolution)
}

pub fn render_goes_frame(
    payload: &[u8],
    bounds: Bounds,
    channel: &str,
    max_output_pixels: usize,
) -> Result<(Vec<u8>, f64, f64), String> {
    let source_resolution = validate_render_inputs(payload.len(), bounds, channel)?;
    let file = Hdf5File::from_bytes_with_options(payload, hdf5_open_options())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    render_goes_frame_file(file, bounds, channel, source_resolution, max_output_pixels)
}

pub fn render_goes_frame_owned(
    payload: Vec<u8>,
    bounds: Bounds,
    channel: &str,
    max_output_pixels: usize,
) -> Result<(Vec<u8>, f64, f64), String> {
    let source_resolution = validate_render_inputs(payload.len(), bounds, channel)?;
    let file = Hdf5File::from_vec_with_options(payload, hdf5_open_options())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    render_goes_frame_file(file, bounds, channel, source_resolution, max_output_pixels)
}

fn render_goes_frame_file(
    file: Hdf5File,
    bounds: Bounds,
    channel: &str,
    source_resolution: f64,
    max_output_pixels: usize,
) -> Result<(Vec<u8>, f64, f64), String> {
    let x_ds = file
        .dataset("x")
        .map_err(|_| "GOES netCDF lacks fixed-grid imagery fields".to_owned())?;
    let y_ds = file
        .dataset("y")
        .map_err(|_| "GOES netCDF lacks fixed-grid imagery fields".to_owned())?;
    let cmi_ds = file
        .dataset("CMI")
        .map_err(|_| "GOES netCDF lacks fixed-grid imagery fields".to_owned())?;
    let proj_ds = file
        .dataset("goes_imager_projection")
        .map_err(|_| "GOES netCDF lacks fixed-grid imagery fields".to_owned())?;

    let x_shape = x_ds.shape();
    let y_shape = y_ds.shape();
    let cmi_shape = cmi_ds.shape();
    if x_shape.len() != 1
        || y_shape.len() != 1
        || x_shape[0] < 2
        || y_shape[0] < 2
        || cmi_shape != [y_shape[0], x_shape[0]]
    {
        return Err("GOES image and coordinate dimensions disagree".into());
    }
    let nx = x_shape[0] as usize;
    let ny = y_shape[0] as usize;
    let x_axis = read_axis(&x_ds, nx)?;
    let y_axis = read_axis(&y_ds, ny)?;
    if x_axis.iter().any(|v| !v.is_finite()) || y_axis.iter().any(|v| !v.is_finite()) {
        return Err("GOES fixed-grid coordinate axis is malformed".into());
    }

    let height = proj_ds
        .attribute("perspective_point_height")
        .and_then(|a| a.read_as_f64())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    let lon_origin = proj_ds
        .attribute("longitude_of_projection_origin")
        .and_then(|a| a.read_as_f64())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    let sweep = proj_ds
        .attribute("sweep_angle_axis")
        .and_then(|a| a.read_string())
        .unwrap_or_else(|_| "x".into());
    let semi_major = proj_ds
        .attribute("semi_major_axis")
        .and_then(|a| a.read_as_f64())
        .unwrap_or(6_378_137.0);
    let semi_minor = proj_ds
        .attribute("semi_minor_axis")
        .and_then(|a| a.read_as_f64())
        .unwrap_or(6_356_752.314_14);

    let (width, height_px) = render_dimensions(bounds, source_resolution, max_output_pixels);
    let total_pixels = width * height_px;
    let sweep_y = sweep.eq_ignore_ascii_case("y");
    let visible = channel == "visible";
    let geom = ProjectionGeom {
        e2: (semi_major * semi_major - semi_minor * semi_minor) / (semi_major * semi_major),
        ratio_sq: (semi_minor / semi_major).powi(2),
        inv_ratio_sq: (semi_major / semi_minor).powi(2),
        semi_minor,
        r_sat: semi_major + height,
        sweep_y,
    };
    let workers = if total_pixels >= 65_536 {
        std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 8))
            .unwrap_or(1)
    } else {
        1
    };
    let longitude: Vec<_> = (0..width)
        .map(|col| {
            let lon = if width > 1 {
                bounds.west + (bounds.east - bounds.west) * (col as f64) / ((width - 1) as f64)
            } else {
                bounds.west
            };
            let lam = (lon - lon_origin).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let x_lookup = AxisLookup::new(&x_axis, sweep_y);
    let y_lookup = AxisLookup::new(&y_axis, !sweep_y);

    let (mut y0, mut y1, mut x0, mut x1) = needed_source_window(
        bounds, lon_origin, width, height_px, ny, nx, &longitude, &x_lookup, &y_lookup, &geom,
    );
    // For contiguous datasets, a full-dataset slice takes hdf5-reader's single-copy
    // `read_contiguous` path, whereas a partial slice allocates intermediate buffers.
    // Only crop contiguous datasets when the window covers less than 25% of the grid,
    // and never expand a fitting crop past the decoded-size limit.
    if cmi_ds.chunks().is_none()
        && cmi_ds
            .raw_byte_len()
            .is_ok_and(|bytes| bytes <= MAX_READ_BYTES)
        && (y1 - y0).saturating_mul(x1 - x0).saturating_mul(4) >= ny.saturating_mul(nx)
    {
        y0 = 0;
        y1 = ny;
        x0 = 0;
        x1 = nx;
    }

    let cmi_elem_size = match *cmi_ds.dtype() {
        Datatype::FixedPoint { size: 1, .. } => 1,
        Datatype::FixedPoint { size: 2, .. } => 2,
        Datatype::FloatingPoint { size: 4, .. } => 4,
        Datatype::FloatingPoint { size: 8, .. } => 8,
        _ => return Err("GOES netCDF lacks supported imagery array dtype".into()),
    };
    let dqf_ds = match file.dataset("DQF") {
        Ok(ds) if ds.shape() == cmi_shape => Some(ds),
        _ => None,
    };
    let io_workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(1);

    let render_window = |y0: usize,
                         y1: usize,
                         x0: usize,
                         x1: usize|
     -> Result<Option<(Vec<u8>, png::ColorType, usize)>, String> {
        checked_region_elems(y0, y1, x0, x1, cmi_elem_size)?;
        let (data_res, dqf) = if let Some(ref dqf_ds) = dqf_ds {
            let (cmi_workers, dqf_workers, cmi_budget, dqf_budget) = if dqf_ds.chunks().is_some() {
                let cmi_w = (io_workers * 3 / 4).max(1);
                let dqf_w = (io_workers - cmi_w).max(1);
                let cmi_b = MAX_PARALLEL_DECODE_BYTES * 3 / 4;
                (cmi_w, dqf_w, cmi_b, MAX_PARALLEL_DECODE_BYTES - cmi_b)
            } else {
                let cmi_w = io_workers.saturating_sub(1).max(1);
                (cmi_w, 1, MAX_PARALLEL_DECODE_BYTES, 0)
            };
            std::thread::scope(|scope| {
                let dqf_handle = scope.spawn(|| {
                    read_grid_samples(dqf_ds, y0, y1, x0, x1, Some(255.0), dqf_workers, dqf_budget)
                        .ok()
                });
                let cmi_res =
                    read_grid_samples(&cmi_ds, y0, y1, x0, x1, None, cmi_workers, cmi_budget);
                let dqf_opt = dqf_handle.join().expect("dqf reader");
                (cmi_res, dqf_opt)
            })
        } else {
            (
                read_grid_samples(
                    &cmi_ds,
                    y0,
                    y1,
                    x0,
                    x1,
                    None,
                    io_workers,
                    MAX_PARALLEL_DECODE_BYTES,
                ),
                None,
            )
        };
        let data = data_res?;
        let grid = RenderGrid {
            width,
            height_px,
            bounds,
            longitude: &longitude,
            x_lookup: &x_lookup,
            y_lookup: &y_lookup,
            y_off: y0,
            x_off: x0,
            sub_ny: y1 - y0,
            sub_nx: x1 - x0,
            geom: &geom,
            workers,
        };
        Ok(render_samples_window(
            &data,
            dqf.as_ref(),
            &grid,
            visible,
            total_pixels,
        ))
    };

    let (pixels, color_type, valid_count) = match render_window(y0, y1, x0, x1)? {
        Some(rendered) => rendered,
        None if (y0, y1, x0, x1) != (0, ny, 0, nx) => render_window(0, ny, 0, nx)?
            .ok_or_else(|| "GOES projected cell fell outside coordinate grid".to_owned())?,
        None => return Err("GOES projected cell fell outside coordinate grid".into()),
    };

    let coverage = (valid_count as f64) / (total_pixels as f64);
    if coverage < 0.01 {
        return Err("the selected GOES sector does not cover this map view".into());
    }
    let mut png = Vec::with_capacity(pixels.len() / 3);
    let mut encoder = png::Encoder::new(&mut png, width as u32, height_px as u32);
    encoder.set_color(color_type);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_filter(png::Filter::Up);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok((png, coverage, source_resolution))
}

pub struct SatelliteClient {
    client: Result<Client, String>,
}

pub fn client() -> &'static SatelliteClient {
    static CLIENT: OnceLock<SatelliteClient> = OnceLock::new();
    CLIENT.get_or_init(SatelliteClient::default)
}

impl Default for SatelliteClient {
    fn default() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let timeout = std::env::var("SHARPMOD_REMOTE_TIMEOUT")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(30.0);
        Self {
            client: Client::builder()
                .user_agent("SHARPpy-Reimagined")
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs_f64(timeout))
                .build()
                .map_err(|error| error.to_string()),
        }
    }
}

impl SatelliteClient {
    pub async fn fetch(
        &self,
        when: OffsetDateTime,
        bounds: Bounds,
        channel: &str,
        now: OffsetDateTime,
    ) -> Result<SatelliteFrame, String> {
        let (_, channel_title, _) = channel_spec(channel)
            .ok_or_else(|| format!("unsupported imagery choice {channel:?}"))?;
        let satellite = choose_satellite(bounds);
        let base_url = bucket_url(satellite).expect("known satellite");
        let requested = when.to_offset(UtcOffset::UTC);
        let base_hour = requested
            .replace_minute(0)
            .and_then(|t| t.replace_second(0))
            .and_then(|t| t.replace_nanosecond(0))
            .expect("hour start");
        let client = self.client.as_ref().map_err(Clone::clone)?;
        let fetch_hour = |offset: i64| async move {
            let hour = base_hour + time::Duration::hours(offset);
            let prefix = format!(
                "ABI-L2-CMIPC/{:04}/{:03}/{:02}/OR_ABI-L2-CMIPC-M",
                hour.year(),
                hour.ordinal(),
                hour.hour()
            );
            let mut url = reqwest::Url::parse(&format!("{base_url}/")).expect("static GOES URL");
            url.query_pairs_mut()
                .extend_pairs([("list-type", "2"), ("prefix", &prefix)]);
            let resp = client
                .get(url)
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .map_err(|e| format!("GOES request failed: {e}"))?
                .error_for_status()
                .map_err(|e| format!("GOES request failed: {e}"))?;
            let bytes = crate::http::body(resp, MAX_LISTING_BYTES).await?;
            parse_listing(&bytes, satellite, channel)
        };
        let (prev, curr, next) = tokio::try_join!(fetch_hour(-1), fetch_hour(0), fetch_hour(1))?;
        let mut found: HashMap<String, SatelliteCandidate> = HashMap::new();
        for candidate in prev.into_iter().chain(curr).chain(next) {
            found.insert(candidate.key.clone(), candidate);
        }
        let winner = found
            .into_values()
            .min_by_key(|item| {
                let dt = item.scan_dt.expect("parsed scan_dt");
                ((dt - requested).abs(), dt)
            })
            .ok_or_else(|| "no GOES frame was published near this time".to_owned())?;
        let selected = winner.scan_dt.expect("parsed scan_dt");
        let delta = (selected - requested).abs();
        if delta > DEFAULT_TIME_TOLERANCE {
            return Err(format!(
                "nearest GOES frame is {:.0} minutes away; the allowed mismatch is {:.0} minutes",
                delta.as_seconds_f64() / 60.0,
                DEFAULT_TIME_TOLERANCE.as_seconds_f64() / 60.0
            ));
        }
        if winner.size_bytes.is_some_and(|s| s > MAX_SOURCE_BYTES) {
            return Err("GOES source object exceeds the safety limit".into());
        }
        let resp = client
            .get(&winner.url)
            .send()
            .await
            .map_err(|e| format!("GOES request failed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("GOES request failed: {e}"))?;
        let payload = crate::http::body(resp, MAX_SOURCE_BYTES).await?;
        let channel_owned = channel.to_owned();
        let (png_bytes, coverage_fraction, native_resolution_km) =
            tokio::task::spawn_blocking(move || {
                render_goes_frame_owned(payload, bounds, &channel_owned, MAX_OUTPUT_PIXELS)
            })
            .await
            .map_err(|e| e.to_string())??;
        Ok(SatelliteFrame {
            product: channel.to_owned(),
            satellite: winner.satellite,
            label: format!("{satellite} {channel_title}"),
            bounds,
            requested_time: format_rfc3339_utc(requested),
            retrieved_at: format_rfc3339_utc(now),
            valid_time: format_rfc3339_utc(selected),
            update_interval_s: 300.0,
            coverage_fraction,
            native_resolution_km,
            attribution: ATTRIBUTION.to_owned(),
            source_url: winner.url,
            png_bytes,
        })
    }
}

#[cfg(test)]
mod tests;
