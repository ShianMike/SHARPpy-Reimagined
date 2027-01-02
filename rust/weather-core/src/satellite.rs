//! GOES ABI-L2-CMIPC and CMIPF S3 discovery, NetCDF4/HDF5 decoding, and fixed-grid PNG rendering.

mod catalog;
mod decode;
mod hdf5_inspect;
mod scan_cache;

pub use catalog::{map_bounds, map_channels};

use crate::format_rfc3339_utc;
use crate::polar_radar::Bounds;
pub use decode::DQF_ADMISSION_REFUSED_PREFIX;
use decode::*;
use hdf5_reader::{ByteOrder, Hdf5File, OpenOptions};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

pub const FRAME_BOUNDS: Bounds = Bounds {
    west: -134.5,
    east: -60.5,
    south: 20.5,
    north: 53.0,
};
pub const MAX_OUTPUT_PIXELS: usize = 4_000_000;
/// Enough for a full 4 MP RGBA buffer, scanline filters and PNG framing.
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// Only the browser bridge's live cache carries the image as base64.
pub const MAX_RESPONSE_BYTES: usize = 24 * 1024 * 1024;
pub const MAX_SOURCE_BYTES: usize = 96 * 1024 * 1024;
const MAX_READ_BYTES: usize = 160 * 1024 * 1024;
const MAX_CHUNK_BYTES: usize = 32 * 1024 * 1024;
const MAX_PARALLEL_DECODE_BYTES: usize = 128 * 1024 * 1024;
const MAX_PARALLEL_SCRATCH_BYTES: usize = 32 * 1024 * 1024;
const MAX_SINGLE_READ_PEAK_BYTES: usize = MAX_READ_BYTES + MAX_CHUNK_BYTES;
const MAX_LISTING_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_TIME_TOLERANCE: time::Duration = time::Duration::minutes(20);
const MAX_DQF_REFUSAL_CANDIDATE_ATTEMPTS: usize = 3;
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

#[derive(Clone)]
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
                return Some((bytes[j + 1] - b'0') * 10 + (bytes[j + 2] - b'0'));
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
    parse_listing_with_base_url(payload, satellite, base, channel)
}

fn parse_listing_with_base_url(
    payload: &[u8],
    satellite: &str,
    base: &str,
    channel: &str,
) -> Result<Vec<SatelliteCandidate>, String> {
    let (region, band) = catalog::resolve(channel).ok_or("unknown GOES satellite or channel")?;
    if channel.contains(':') && region.satellite != satellite {
        return Err("GOES region belongs to a different satellite".into());
    }
    let prefix = format!("ABI-L2-{}/", region.sector);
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
        if !key.starts_with(&prefix) || !key.ends_with(".nc") || !key.contains(&marker) {
            continue;
        }
        if parse_abi_channel(key) != Some(band.number) {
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
    /// Cap derived `tan`/`sin` midpoint tables at 65,536 elements (512 KiB per axis)
    /// so adversarial or oversized axes fall back to non-table exact lookups instead
    /// of multiplying axis memory. Real GOES grids peak at 21,696 (0.5 km Full Disk).
    const MAX_EDGE_TABLE_LEN: usize = 65_536;

    fn new_without_table(axis: &'a [f64], use_tan: bool) -> Self {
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
        Self {
            axis,
            first,
            min_v,
            max_v,
            ascending,
            ordered,
            scale,
            edges: Vec::new(),
            inv_edge_span: 0.0,
            use_tan,
        }
    }

    fn prepare_ratio_table(&mut self) {
        if !self.edges.is_empty() {
            return;
        }
        let n = self.axis.len();
        if !self.ordered
            || n > Self::MAX_EDGE_TABLE_LEN
            || self.min_v < -Self::SAFE_ANGLE_LIMIT
            || self.max_v > Self::SAFE_ANGLE_LIMIT
        {
            return;
        }
        let cap = n + 1;
        let mut edges = Vec::new();
        if edges.try_reserve_exact(cap).is_err() {
            return;
        }
        let transform = |v: f64| if self.use_tan { v.tan() } else { v.sin() };
        if self.ascending {
            edges.push(transform(self.axis[0]));
            for w in self.axis.windows(2) {
                edges.push(transform(0.5 * (w[0] + w[1])));
            }
            edges.push(transform(self.axis[n - 1]));
        } else {
            edges.push(transform(self.axis[n - 1]));
            for i in (1..n).rev() {
                edges.push(transform(0.5 * (self.axis[i - 1] + self.axis[i])));
            }
            edges.push(transform(self.axis[0]));
        }
        let span = edges[n] - edges[0];
        if span > 0.0 && span.is_finite() {
            self.edges = edges;
            self.inv_edge_span = (n as f64) / span;
        }
    }

    #[cfg(test)]
    fn new(axis: &'a [f64], use_tan: bool) -> Self {
        let mut lookup = Self::new_without_table(axis, use_tan);
        lookup.prepare_ratio_table();
        lookup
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
        if sx * (self.r_sat - sx) < sy2 + sz2_scaled {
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
    Bitmask(&'a DqfBitmask),
    U8MaxOne(&'a [u8]),
    U8(&'a [u8], [bool; 256]),
    I8(&'a [i8], [bool; 256]),
    Slow(&'a GridSamples),
    FullGrid {
        inner: Box<DqfCheck<'a>>,
        y_off: usize,
        x_off: usize,
        sub_nx: usize,
        full_nx: usize,
    },
}

impl<'a> DqfCheck<'a> {
    fn from_opt(dqf: Option<&'a GridSamples>) -> Self {
        let Some(dqf) = dqf else {
            return Self::None;
        };
        if let Some(lut) = dqf.build_dqf_ok_byte_lut() {
            match &dqf.data {
                TypedData::U8(v)
                | TypedData::Raw {
                    bytes: v,
                    kind: SampleKind::U8,
                } => {
                    if lut[0] && lut[1] && lut[2..].iter().all(|&ok| !ok) {
                        return Self::U8MaxOne(v);
                    }
                    return Self::U8(v, lut);
                }
                TypedData::I8(v) => return Self::I8(v, lut),
                TypedData::Raw {
                    bytes: v,
                    kind: SampleKind::I8,
                } => return Self::U8(v, lut),
                _ => {}
            }
        }
        Self::Slow(dqf)
    }

    fn wrap_stride(inner: Self, dqf_full_nx: Option<usize>, grid: &RenderGrid<'_>) -> Self {
        match (inner, dqf_full_nx) {
            (Self::None, _) => Self::None,
            (inner, None) => inner,
            (inner, Some(full_nx))
                if grid.y_off == 0 && grid.x_off == 0 && grid.sub_nx == full_nx =>
            {
                inner
            }
            (inner, Some(full_nx)) => Self::FullGrid {
                inner: Box::new(inner),
                y_off: grid.y_off,
                x_off: grid.x_off,
                sub_nx: grid.sub_nx,
                full_nx,
            },
        }
    }

    #[cfg(test)]
    fn from_opt_with_stride(
        dqf: Option<&'a GridSamples>,
        dqf_full_nx: Option<usize>,
        grid: &RenderGrid<'_>,
    ) -> Self {
        Self::wrap_stride(Self::from_opt(dqf), dqf_full_nx, grid)
    }

    fn from_source_with_stride(
        dqf: Option<&'a DqfSource>,
        dqf_full_nx: Option<usize>,
        grid: &RenderGrid<'_>,
    ) -> Self {
        let inner = match dqf {
            None => Self::None,
            Some(DqfSource::Grid(samples)) => Self::from_opt(Some(samples)),
            Some(DqfSource::Bitmask(mask)) => Self::Bitmask(mask),
        };
        Self::wrap_stride(inner, dqf_full_nx, grid)
    }

    #[inline(always)]
    fn is_ok(&self, cell: usize) -> bool {
        match self {
            Self::None => true,
            Self::Bitmask(mask) => mask.is_ok(cell),
            Self::U8MaxOne(v) => v[cell] <= 1,
            Self::U8(v, lut) => lut[v[cell] as usize],
            Self::I8(v, lut) => lut[v[cell] as u8 as usize],
            Self::Slow(q) => {
                let flag = q.value(cell);
                flag.is_finite() && flag <= 1.0
            }
            Self::FullGrid {
                inner,
                y_off,
                x_off,
                sub_nx,
                full_nx,
            } => {
                let yi = y_off + cell / sub_nx;
                let xi = x_off + cell % sub_nx;
                inner.is_ok(yi * full_nx + xi)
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

fn render_rows_impl<const BPP: usize, const TILED: bool, F>(
    out: &mut [u8],
    grid: &RenderGrid<'_>,
    tile: SourceWindow,
    dest_rect: StreamTileDestRect,
    sample_pixel: F,
) -> Option<usize>
where
    F: Fn(usize, usize, &mut [u8]) -> bool + Sync,
{
    if dest_rect.is_empty() {
        return Some(0);
    }
    let row_start_abs = dest_rect.row_start;
    let row_end_abs = dest_rect.row_end.min(grid.height_px);
    let col_start = dest_rect.col_start;
    let col_end = dest_rect.col_end.min(grid.width);
    if row_start_abs >= row_end_abs || col_start >= col_end {
        return Some(0);
    }
    let active_rows = row_end_abs - row_start_abs;
    let (ty0, ty1, tx0, tx1) = tile;
    let tile_ny = ty1.saturating_sub(ty0);
    let tile_nx = tx1.saturating_sub(tx0);
    let row_bytes = grid.width * BPP;
    let out_sub = &mut out[row_start_abs * row_bytes..row_end_abs * row_bytes];
    let sample_ref = &sample_pixel;
    let out_of_window = AtomicBool::new(false);
    let oow_ref = &out_of_window;
    let render_chunk = move |first_row: usize, chunk: &mut [u8]| -> usize {
        let chunk_rows = chunk.len() / row_bytes;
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
            for col in col_start..col_end {
                let (sin_lam, cos_lam) = grid.longitude[col];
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
                };
                let window_cell = local_y * grid.sub_nx + local_x;
                let tile_cell = if TILED {
                    let (Some(ty), Some(tx)) = (yi.checked_sub(ty0), xi.checked_sub(tx0)) else {
                        continue;
                    };
                    if ty >= tile_ny || tx >= tile_nx {
                        continue;
                    }
                    ty * tile_nx + tx
                } else {
                    window_cell
                };
                let px = col * BPP;
                if sample_ref(tile_cell, window_cell, &mut row_slice[px..px + BPP]) {
                    local_valid += 1;
                }
            }
        }
        local_valid
    };

    if grid.workers <= 1 || active_rows <= 1 {
        let valid = render_chunk(row_start_abs, out_sub);
        return if out_of_window.load(Ordering::Relaxed) {
            None
        } else {
            Some(valid)
        };
    }

    let rows_per_chunk = active_rows.div_ceil(grid.workers).max(1);
    let mut row_start = row_start_abs;
    let chunks: Vec<(usize, &mut [u8])> = out_sub
        .chunks_mut(rows_per_chunk * row_bytes)
        .map(|chunk| {
            let chunk_rows = chunk.len() / row_bytes;
            let first_row = row_start;
            row_start += chunk_rows;
            (first_row, chunk)
        })
        .collect();
    if chunks.len() <= 1 {
        let valid = chunks
            .into_iter()
            .next()
            .map_or(0, |(first_row, chunk)| render_chunk(first_row, chunk));
        return if out_of_window.load(Ordering::Relaxed) {
            None
        } else {
            Some(valid)
        };
    }
    let extra_workers = chunks.len() - 1;
    let queue = std::sync::Mutex::new(chunks);
    let queue_ref = &queue;
    let run_worker = move || {
        let mut local_valid = 0_usize;
        loop {
            let next = queue_ref.lock().unwrap_or_else(|e| e.into_inner()).pop();
            let Some((first_row, chunk)) = next else {
                break;
            };
            local_valid += render_chunk(first_row, chunk);
        }
        local_valid
    };
    let total_valid: usize = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(extra_workers);
        for _ in 0..extra_workers {
            match spawn_scoped_worker(scope, run_worker) {
                Ok(handle) => handles.push(handle),
                Err(_) => break,
            }
        }
        let mut total = run_worker();
        for handle in handles {
            total += handle.join().expect("satellite worker");
        }
        total
    });
    if out_of_window.load(Ordering::Relaxed) {
        None
    } else {
        Some(total_valid)
    }
}

fn compute_stream_tile_dest_rects(
    grid: &RenderGrid<'_>,
    tile_grid: StreamTileGrid,
) -> Result<Option<Vec<StreamTileDestRect>>, String> {
    let num_tiles = tile_grid.num_tiles();
    let mut rects = try_alloc_dest_rects(num_tiles)?;
    if num_tiles == 0 || grid.width == 0 || grid.height_px == 0 {
        return Ok(Some(rects));
    }
    let out_of_window = AtomicBool::new(false);
    let oow_ref = &out_of_window;
    let scan_rows = |row_start: usize, row_end: usize, dst: &mut [StreamTileDestRect]| {
        for row in row_start..row_end {
            if oow_ref.load(Ordering::Relaxed) {
                return;
            }
            let lat = if grid.height_px > 1 {
                grid.bounds.north
                    + (grid.bounds.south - grid.bounds.north) * (row as f64)
                        / ((grid.height_px - 1) as f64)
            } else {
                grid.bounds.north
            };
            let (r_xy, sz, sz2, sz2_scaled) = grid.geom.row_constants(lat);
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
                    return;
                };
                if local_y >= grid.sub_ny || local_x >= grid.sub_nx {
                    oow_ref.store(true, Ordering::Relaxed);
                    return;
                }
                dst[tile_grid.tile_index(yi, xi)].record(row, col);
            }
        }
    };

    if grid.workers <= 1 || grid.height_px <= 1 {
        scan_rows(0, grid.height_px, &mut rects);
        return Ok((!out_of_window.load(Ordering::Relaxed)).then_some(rects));
    }

    let rows_per_chunk = grid.height_px.div_ceil(grid.workers).max(1);
    let mut ranges = Vec::new();
    let mut r0 = 0_usize;
    while r0 < grid.height_px {
        let r1 = r0.saturating_add(rows_per_chunk).min(grid.height_px);
        ranges.push((r0, r1));
        r0 = r1;
    }
    let extra_workers = ranges.len() - 1;
    let mut worker_slots = Vec::with_capacity(extra_workers);
    for _ in 0..extra_workers {
        worker_slots.push(try_alloc_dest_rects(num_tiles)?);
    }
    let queue = std::sync::Mutex::new(ranges);
    let queue_ref = &queue;
    let drain_into = |local_rects: &mut [StreamTileDestRect]| loop {
        if oow_ref.load(Ordering::Relaxed) {
            return;
        }
        let next = queue_ref.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let Some((start, end)) = next else {
            break;
        };
        scan_rows(start, end, local_rects);
    };
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(extra_workers);
        for slot in &mut worker_slots {
            match spawn_scoped_worker(scope, || drain_into(slot)) {
                Ok(handle) => handles.push(handle),
                Err(_) => break,
            }
        }
        drain_into(&mut rects);
        for handle in handles {
            handle.join().expect("satellite prepass worker");
        }
    });
    if out_of_window.load(Ordering::Relaxed) {
        return Ok(None);
    }
    for local in &worker_slots {
        for (dst, &src) in rects.iter_mut().zip(local.iter()) {
            dst.merge_from(src);
        }
    }
    Ok(Some(rects))
}

#[cfg(test)]
fn render_rows<const BPP: usize, F>(
    out: &mut [u8],
    grid: &RenderGrid<'_>,
    sample_pixel: F,
) -> Option<usize>
where
    F: Fn(usize, &mut [u8]) -> bool + Sync,
{
    render_rows_impl::<BPP, false, _>(
        out,
        grid,
        (0, 0, 0, 0),
        StreamTileDestRect::full(grid.width, grid.height_px),
        |cell, _, dst| sample_pixel(cell, dst),
    )
}

fn render_lut_grid<const BPP: usize, const TILED: bool>(
    out: &mut [u8],
    grid: &RenderGrid<'_>,
    tile: SourceWindow,
    dest_rect: StreamTileDestRect,
    data: &TypedData,
    lut: &[[u8; BPP]],
    dqf: &DqfCheck<'_>,
) -> Option<usize> {
    macro_rules! run_lut {
        ($raw:expr, $conv:expr) => {
            render_rows_impl::<BPP, TILED, _>(
                out,
                grid,
                tile,
                dest_rect,
                |tile_cell, window_cell, dst| {
                    if !dqf.is_ok(window_cell) {
                        return false;
                    }
                    let px = lut[$conv($raw[tile_cell])];
                    if px[BPP - 1] == 0 {
                        return false;
                    }
                    dst.copy_from_slice(&px);
                    true
                },
            )
        };
    }
    match data {
        TypedData::I16(raw) => run_lut!(raw, |v: i16| v as u16 as usize),
        TypedData::U16(raw) => run_lut!(raw, |v: u16| v as usize),
        TypedData::U8(raw) => run_lut!(raw, |v: u8| v as usize),
        TypedData::I8(raw) => run_lut!(raw, |v: i8| v as u8 as usize),
        TypedData::Raw { bytes, kind } => match kind {
            SampleKind::U8 | SampleKind::I8 => run_lut!(bytes, |v: u8| v as usize),
            SampleKind::U16(ByteOrder::LittleEndian) | SampleKind::I16(ByteOrder::LittleEndian) => {
                let pairs = bytes.as_chunks::<2>().0;
                run_lut!(pairs, |b: [u8; 2]| u16::from_le_bytes(b) as usize)
            }
            SampleKind::U16(ByteOrder::BigEndian) | SampleKind::I16(ByteOrder::BigEndian) => {
                let pairs = bytes.as_chunks::<2>().0;
                run_lut!(pairs, |b: [u8; 2]| u16::from_be_bytes(b) as usize)
            }
            SampleKind::F32(_) | SampleKind::F64(_) => {
                unreachable!("LUT only built for integer data")
            }
        },
        TypedData::F32(_) | TypedData::F64(_) => unreachable!("LUT only built for integer data"),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_samples_into_rect<const TILED: bool>(
    out: &mut [u8],
    data: &GridSamples,
    dqf_check: &DqfCheck<'_>,
    grid: &RenderGrid<'_>,
    tile: SourceWindow,
    dest_rect: StreamTileDestRect,
    visible: bool,
    total_pixels: usize,
) -> Option<usize> {
    if visible {
        if let Some(lut) = data.build_visible_lut(total_pixels) {
            render_lut_grid::<2, TILED>(out, grid, tile, dest_rect, &data.data, &lut, dqf_check)
        } else {
            render_rows_impl::<2, TILED, _>(
                out,
                grid,
                tile,
                dest_rect,
                |tile_cell, window_cell, dst| {
                    let val = data.value(tile_cell);
                    if !val.is_finite() || !dqf_check.is_ok(window_cell) {
                        return false;
                    }
                    dst[0] = colour_visible_grey(val);
                    dst[1] = 255;
                    true
                },
            )
        }
    } else if let Some(lut) = data.build_infrared_lut(total_pixels) {
        render_lut_grid::<4, TILED>(out, grid, tile, dest_rect, &data.data, &lut, dqf_check)
    } else {
        render_rows_impl::<4, TILED, _>(
            out,
            grid,
            tile,
            dest_rect,
            |tile_cell, window_cell, dst| {
                let val = data.value(tile_cell);
                if !val.is_finite() || !dqf_check.is_ok(window_cell) {
                    return false;
                }
                let rgb = colour_infrared(val);
                dst[0] = rgb[0];
                dst[1] = rgb[1];
                dst[2] = rgb[2];
                dst[3] = 255;
                true
            },
        )
    }
}

fn render_samples_into<const TILED: bool>(
    out: &mut [u8],
    data: &GridSamples,
    dqf_check: &DqfCheck<'_>,
    grid: &RenderGrid<'_>,
    tile: SourceWindow,
    visible: bool,
    total_pixels: usize,
) -> Option<usize> {
    render_samples_into_rect::<TILED>(
        out,
        data,
        dqf_check,
        grid,
        tile,
        StreamTileDestRect::full(grid.width, grid.height_px),
        visible,
        total_pixels,
    )
}

#[cfg(test)]
fn render_samples_window(
    data: &GridSamples,
    dqf: Option<&GridSamples>,
    dqf_full_nx: Option<usize>,
    grid: &RenderGrid<'_>,
    visible: bool,
    total_pixels: usize,
) -> Option<(Vec<u8>, png::ColorType, usize)> {
    let dqf_check = DqfCheck::from_opt_with_stride(dqf, dqf_full_nx, grid);
    let (bpp, color_type) = if visible {
        (2, png::ColorType::GrayscaleAlpha)
    } else {
        (4, png::ColorType::Rgba)
    };
    let mut pixels = vec![0_u8; total_pixels * bpp];
    let valid = render_samples_into::<false>(
        &mut pixels,
        data,
        &dqf_check,
        grid,
        (0, 0, 0, 0),
        visible,
        total_pixels,
    )?;
    Some((pixels, color_type, valid))
}

fn hdf5_open_options() -> OpenOptions {
    OpenOptions {
        chunk_cache_bytes: 0,
        max_chunk_bytes: MAX_CHUNK_BYTES,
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
    let (_, band) = catalog::resolve(channel)
        .ok_or_else(|| format!("unsupported imagery choice {channel:?}"))?;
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
    Ok(band.km)
}

/// Decode a GOES ABI-L2-CMIPC or CMIPF NetCDF4/HDF5 payload and render the requested lon/lat bounds as PNG.
///
/// Safety and decode memory limits:
/// - Source payload size: up to [`MAX_SOURCE_BYTES`] (`96 MiB`).
/// - Per-dataset decoded region (`CMI` or `DQF`): up to `160 MiB`, with individual HDF5 chunks up
///   to `32 MiB` and bounded filter pipelines (`Shuffle`, `DEFLATE`, `Fletcher32`, `NBit`,
///   `ScaleOffset`, and `SZIP`, including `[SZIP, DEFLATE]` and `[SZIP, Fletcher32]` when verified
///   stored chunk sizes keep intermediate scratch within budget).
/// - Combined `CMI` + `DQF` decode peak (including HDF5 chunk-index working sets, retained slice
///   index caches, compact 1-bit `DQF` bitmasks, and streamed `CMI` tile buffers): capped at
///   `192 MiB`.
/// - Stored-chunk filter/size verification limits: up to `1,048,576` chunks on direct-indexed
///   layouts (`FixedArray` / `ExtensibleArray`) and up to `16,384` B-tree nodes / `262,144` chunk
///   records (`<= 4 MiB` per node) on B-tree layouts (`BTreeV1` / `BTreeV2`). Pipelines whose
///   safety depends on per-chunk `filter_mask` bits (including declared optional/unsupported filters
///   skipped on every intersecting chunk) or stored chunk sizes (`Shuffle`, `Fletcher32`,
///   `[SZIP, DEFLATE]`, `[SZIP, Fletcher32]`) are admitted only when all intersecting chunk
///   records are verified within these caps; layouts exceeding them are refused as unbounded.
/// - Quality-mask (`DQF`) fail-closed policy: a present, shape-matched `DQF` dataset is omitted
///   only when `hdf5-reader` cannot decode its dtype or active filter (`ReaderUnsupported`). If a
///   present `DQF` mask cannot be verified or admitted within the bounded decode budget, exceeds
///   the per-dataset read limit, or fails compact bitmask allocation, rendering fails closed with
///   a [`DQF_ADMISSION_REFUSED_PREFIX`] (`"GOES DQF quality mask admission refused: ..."`) error
///   rather than emitting unscreened pixels. Once `DQF` is admitted, read/checksum failures
///   likewise fail closed across ordinary, compact, and streamed schedules. Fetch callers that rank
///   eligible scans within their time tolerance can match [`DQF_ADMISSION_REFUSED_PREFIX`] to try
///   another in-tolerance scan while labeling `valid_time` and `source_url` from the rendered scan.
pub fn render_goes_frame(
    payload: &[u8],
    bounds: Bounds,
    channel: &str,
    max_output_pixels: usize,
) -> Result<(Vec<u8>, f64, f64), String> {
    let source_resolution = validate_render_inputs(payload.len(), bounds, channel)?;
    let file = Hdf5File::from_bytes_with_options(payload, hdf5_open_options())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    render_goes_frame_file(
        file,
        bounds,
        channel,
        source_resolution,
        max_output_pixels,
        ReadBudget::default_goes(),
    )
}

/// Owned-buffer counterpart to [`render_goes_frame`] enforcing the same per-dataset (`160 MiB`),
/// per-chunk (`32 MiB`), `192 MiB` combined peak, stored-chunk verification (`1,048,576`
/// direct-indexed chunks; `16,384` B-tree nodes / `262,144` records), and fail-closed `DQF`
/// quality-mask admission and post-admission read-error limits.
pub fn render_goes_frame_owned(
    payload: Vec<u8>,
    bounds: Bounds,
    channel: &str,
    max_output_pixels: usize,
) -> Result<(Vec<u8>, f64, f64), String> {
    let source_resolution = validate_render_inputs(payload.len(), bounds, channel)?;
    let file = Hdf5File::from_vec_with_options(payload, hdf5_open_options())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    render_goes_frame_file(
        file,
        bounds,
        channel,
        source_resolution,
        max_output_pixels,
        ReadBudget::default_goes(),
    )
}

#[cfg(test)]
fn render_goes_frame_with_budget(
    payload: &[u8],
    bounds: Bounds,
    channel: &str,
    max_output_pixels: usize,
    budget: ReadBudget,
) -> Result<(Vec<u8>, f64, f64), String> {
    let source_resolution = validate_render_inputs(payload.len(), bounds, channel)?;
    let file = Hdf5File::from_bytes_with_options(payload, hdf5_open_options())
        .map_err(|e| format!("GOES netCDF could not be opened: {e}"))?;
    render_goes_frame_file(
        file,
        bounds,
        channel,
        source_resolution,
        max_output_pixels,
        budget,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_streamed_cmi_tiles(
    cmi_ds: &hdf5_reader::Dataset,
    base_cmi_spec: RegionPlanSpec<'_>,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    step_y: usize,
    step_x: usize,
    cmi_tile_budget: ReadBudget,
    dqf_check: &DqfCheck<'_>,
    grid: &RenderGrid<'_>,
    output_pixels_bytes: usize,
    visible: bool,
    total_pixels: usize,
) -> Result<Option<(Vec<u8>, usize, usize)>, String> {
    let tile_grid = StreamTileGrid::new(y0, y1, x0, x1, base_cmi_spec.chunks, step_y, step_x);
    let Some(tile_rects) = compute_stream_tile_dest_rects(grid, tile_grid)? else {
        return Ok(None);
    };
    let mut pixels = try_alloc_output_bytes(output_pixels_bytes)?;
    let tile_spec = RegionPlanSpec {
        is_full_dataset: false,
        ..base_cmi_spec
    };
    let mut total_valid = 0_usize;
    let mut tiles_read = 0_usize;
    for (tile_idx, tile @ (ty0, ty1, tx0, tx1)) in
        iter_stream_tiles(y0, y1, x0, x1, base_cmi_spec.chunks, step_y, step_x).enumerate()
    {
        let rect = tile_rects[tile_idx];
        if rect.is_empty() {
            continue;
        }
        tiles_read += 1;
        let tp = plan_region_read(tile_spec, ty0, ty1, tx0, tx1, 1, cmi_tile_budget)?;
        let tile_samples = read_grid_samples_with_plan(cmi_ds, &tp, ty0, ty1, tx0, tx1, None)?;
        let Some(tile_valid) = render_samples_into_rect::<true>(
            &mut pixels,
            &tile_samples,
            dqf_check,
            grid,
            tile,
            rect,
            visible,
            total_pixels,
        ) else {
            return Ok(None);
        };
        total_valid += tile_valid;
    }
    Ok(Some((pixels, total_valid, tiles_read)))
}

fn render_goes_frame_file(
    file: Hdf5File,
    bounds: Bounds,
    channel: &str,
    source_resolution: f64,
    max_output_pixels: usize,
    budget: ReadBudget,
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
    let nx = usize::try_from(x_shape[0])
        .map_err(|_| "GOES image and coordinate dimensions disagree".to_owned())?;
    let ny = usize::try_from(y_shape[0])
        .map_err(|_| "GOES image and coordinate dimensions disagree".to_owned())?;
    let x_axis = read_axis(&file, &x_ds, nx)?;
    let y_axis = read_axis(&file, &y_ds, ny)?;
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
    // ABI bands 1–6 are reflectance factors. The other bands are brightness temperatures.
    let visible = catalog::resolve(channel).expect("validated band").1.number <= 6;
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
            let lon =
                bounds.west + (bounds.east - bounds.west) * (col as f64) / ((width - 1) as f64);
            let lam = (lon - lon_origin).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let cmi_elem_size = dtype_elem_size(cmi_ds.dtype())
        .ok_or_else(|| "GOES netCDF lacks supported imagery array dtype".to_owned())?;
    let dqf_ds = match file.dataset("DQF") {
        Ok(ds) if ds.shape() == cmi_shape => Some(ds),
        _ => None,
    };
    let dqf_elem_size = dqf_ds.as_ref().and_then(|ds| dtype_elem_size(ds.dtype()));

    let mut x_lookup = AxisLookup::new_without_table(&x_axis, sweep_y);
    let mut y_lookup = AxisLookup::new_without_table(&y_axis, !sweep_y);

    let (crop_y0, crop_y1, crop_x0, crop_x1) = needed_source_window(
        bounds, lon_origin, width, height_px, ny, nx, &longitude, &x_lookup, &y_lookup, &geom,
    );
    let io_workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(1);
    let crop_is_full = (crop_y0, crop_y1, crop_x0, crop_x1) == (0, ny, 0, nx);
    let cmi_chunks = cmi_ds.chunks();
    let mut cmi_chunk_index = dataset_chunk_index_profile(&file, &cmi_ds);
    let mut cmi_crop_inspection = inspect_dataset_region_with_tile_fallback(
        &file,
        &cmi_ds,
        cmi_elem_size,
        crop_y0,
        crop_y1,
        crop_x0,
        crop_x1,
    );
    let mut cmi_full_inspection = if crop_is_full {
        cmi_crop_inspection
    } else {
        inspect_dataset_region_with_tile_fallback(&file, &cmi_ds, cmi_elem_size, 0, ny, 0, nx)
    };
    if cmi_crop_inspection == RegionFilterInspection::InspectionCapExceeded
        || cmi_full_inspection == RegionFilterInspection::InspectionCapExceeded
    {
        if let Some((verified_crop, verified_full, verified_profile)) =
            verify_btree_dataset_regions_for_render(
                &file,
                &cmi_ds,
                cmi_elem_size,
                crop_y0,
                crop_y1,
                crop_x0,
                crop_x1,
                ny,
                nx,
            )
        {
            if cmi_crop_inspection == RegionFilterInspection::InspectionCapExceeded {
                cmi_crop_inspection = verified_crop;
            }
            if cmi_full_inspection == RegionFilterInspection::InspectionCapExceeded {
                cmi_full_inspection = verified_full;
            }
            if let Some(profile) = verified_profile {
                cmi_chunk_index = profile;
            }
        }
    }
    let cmi_crop_scratch = cmi_crop_inspection.into_scratch_or_unbounded();
    let cmi_full_scratch = cmi_full_inspection.into_scratch_or_unbounded();
    let cmi_crop_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        chunk_index: cmi_chunk_index,
        chunk_filter_scratch: cmi_crop_scratch,
        elem_size: cmi_elem_size,
        is_full_dataset: crop_is_full,
    };
    let cmi_full_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        chunk_index: cmi_chunk_index,
        chunk_filter_scratch: cmi_full_scratch,
        elem_size: cmi_elem_size,
        is_full_dataset: true,
    };
    let dqf_chunks = dqf_ds.as_ref().and_then(|ds| ds.chunks());
    let dqf_chunk_index = dqf_ds
        .as_ref()
        .map(|ds| dataset_chunk_index_profile(&file, ds));
    // Omit a present shape-matched `DQF` dataset ONLY when inspection proves `hdf5-reader` 0.13.0
    // itself fails decoding (`ReaderUnsupported`, or an unsupported `DQF` element dtype), matching
    // `origin/main`'s `.ok()` fallback. When `DQF` hits an unverified inspection cap or an active
    // reader-decodable unbounded pipeline, keep `Some(RegionPlanSpec { Unbounded })` so the
    // planner refuses unscreened `CmiOnly` fallbacks instead of silently rendering `DQF > 1` cells.
    let (dqf_crop_spec, dqf_full_spec) = match dqf_ds
        .as_ref()
        .zip(dqf_elem_size)
        .zip(dqf_chunk_index)
    {
        None => (None, None),
        Some(((ds, elem_size), mut chunk_index)) => {
            let mut crop_inspection = inspect_dataset_region_with_tile_fallback(
                &file, ds, elem_size, crop_y0, crop_y1, crop_x0, crop_x1,
            );
            let mut full_inspection =
                if crop_is_full || crop_inspection == RegionFilterInspection::ReaderUnsupported {
                    crop_inspection
                } else {
                    inspect_dataset_region_with_tile_fallback(&file, ds, elem_size, 0, ny, 0, nx)
                };
            if crop_inspection == RegionFilterInspection::InspectionCapExceeded
                || full_inspection == RegionFilterInspection::InspectionCapExceeded
            {
                if let Some((verified_crop, verified_full, verified_profile)) =
                    verify_btree_dataset_regions_for_render(
                        &file, ds, elem_size, crop_y0, crop_y1, crop_x0, crop_x1, ny, nx,
                    )
                {
                    if crop_inspection == RegionFilterInspection::InspectionCapExceeded {
                        crop_inspection = verified_crop;
                    }
                    if full_inspection == RegionFilterInspection::InspectionCapExceeded {
                        full_inspection = verified_full;
                    }
                    if let Some(profile) = verified_profile {
                        chunk_index = profile;
                    }
                }
            }
            let to_spec = |inspection: RegionFilterInspection, is_full_dataset: bool| {
                (inspection != RegionFilterInspection::ReaderUnsupported).then(|| RegionPlanSpec {
                    chunks: dqf_chunks.as_deref(),
                    chunk_index,
                    chunk_filter_scratch: inspection.into_scratch_or_unbounded(),
                    elem_size,
                    is_full_dataset,
                })
            };
            (
                to_spec(crop_inspection, crop_is_full),
                to_spec(full_inspection, true),
            )
        }
    };

    let (bpp, color_type) = if visible {
        (2, png::ColorType::GrayscaleAlpha)
    } else {
        (4, png::ColorType::Rgba)
    };
    let output_pixels_bytes = total_pixels
        .checked_mul(bpp)
        .ok_or_else(|| "GOES decoded grid exceeds safety limit".to_owned())?;

    let render_window = |win: SourceWindow,
                         sched: &PairReadSchedule,
                         x_lookup: &mut AxisLookup<'_>,
                         y_lookup: &mut AxisLookup<'_>|
     -> Result<Option<(Vec<u8>, usize)>, String> {
        let (y0, y1, x0, x1) = win;
        let active_dqf_spec = match sched {
            PairReadSchedule::Sequential {
                dqf_window: DqfReadWindow::FullGrid,
                ..
            }
            | PairReadSchedule::CompactDqf {
                dqf_window: DqfReadWindow::FullGrid,
                ..
            } => dqf_full_spec,
            _ if win == (0, ny, 0, nx) => dqf_full_spec,
            _ => dqf_crop_spec,
        };
        let (data, dqf, dqf_window) = execute_cmi_dqf_reads(
            &cmi_ds,
            dqf_ds.as_ref(),
            active_dqf_spec,
            ny,
            nx,
            y0,
            y1,
            x0,
            x1,
            sched,
        )?;
        x_lookup.prepare_ratio_table();
        y_lookup.prepare_ratio_table();
        let grid = RenderGrid {
            width,
            height_px,
            bounds,
            longitude: &longitude,
            x_lookup,
            y_lookup,
            y_off: y0,
            x_off: x0,
            sub_ny: y1 - y0,
            sub_nx: x1 - x0,
            geom: &geom,
            workers,
        };
        let dqf_full_nx = (dqf_window == DqfReadWindow::FullGrid).then_some(nx);
        let dqf_check = DqfCheck::from_source_with_stride(dqf.as_ref(), dqf_full_nx, &grid);
        let mut pixels = try_alloc_output_bytes(output_pixels_bytes)?;
        let Some(valid) = render_samples_into::<false>(
            &mut pixels,
            &data,
            &dqf_check,
            &grid,
            win,
            visible,
            total_pixels,
        ) else {
            return Ok(None);
        };
        Ok(Some((pixels, valid)))
    };

    let render_streamed_window = |win: SourceWindow,
                                  stream_plan: &StreamedCmiRenderPlan,
                                  x_lookup: &mut AxisLookup<'_>,
                                  y_lookup: &mut AxisLookup<'_>|
     -> Result<Option<(Vec<u8>, usize)>, String> {
        let (y0, y1, x0, x1) = win;
        let win_is_full = win == (0, ny, 0, nx);
        let active_dqf_spec = match stream_plan.dqf_window {
            DqfReadWindow::FullGrid => dqf_full_spec,
            DqfReadWindow::SameAsCmi if win_is_full => dqf_full_spec,
            DqfReadWindow::SameAsCmi => dqf_crop_spec,
        };
        let dqf_source = match dqf_ds.as_ref().zip(active_dqf_spec) {
            Some((ds, spec)) => {
                let (dy0, dy1, dx0, dx1) = match stream_plan.dqf_window {
                    DqfReadWindow::SameAsCmi => (y0, y1, x0, x1),
                    DqfReadWindow::FullGrid => (0, ny, 0, nx),
                };
                let dqf_win_spec = RegionPlanSpec {
                    is_full_dataset: (dy0, dy1, dx0, dx1) == (0, ny, 0, nx),
                    ..spec
                };
                Some(DqfSource::Bitmask(read_dqf_bitmask(
                    ds,
                    dqf_win_spec,
                    dy0,
                    dy1,
                    dx0,
                    dx1,
                    &stream_plan.dqf,
                )?))
            }
            None => None,
        };
        x_lookup.prepare_ratio_table();
        y_lookup.prepare_ratio_table();
        let grid = RenderGrid {
            width,
            height_px,
            bounds,
            longitude: &longitude,
            x_lookup,
            y_lookup,
            y_off: y0,
            x_off: x0,
            sub_ny: y1 - y0,
            sub_nx: x1 - x0,
            geom: &geom,
            workers,
        };
        let base_cmi_spec = if win_is_full {
            cmi_full_spec
        } else {
            cmi_crop_spec
        };
        let dqf_full_nx = (stream_plan.dqf_window == DqfReadWindow::FullGrid).then_some(nx);
        let dqf_check = DqfCheck::from_source_with_stride(dqf_source.as_ref(), dqf_full_nx, &grid);
        Ok(render_streamed_cmi_tiles(
            &cmi_ds,
            base_cmi_spec,
            y0,
            y1,
            x0,
            x1,
            stream_plan.cmi_step_y,
            stream_plan.cmi_step_x,
            stream_plan.cmi_tile_budget,
            &dqf_check,
            &grid,
            output_pixels_bytes,
            visible,
            total_pixels,
        )?
        .map(|(pixels, total_valid, _)| (pixels, total_valid)))
    };

    // Plan the source window up front: expand large contiguous crops when the full window fits,
    // fall back to full-grid DQF, full-window `RawFull`, compact 1-bit DQF bitmask, or streamed
    // CMI tiles when a pair exceeds simultaneous retention limits.
    let (pixels, valid_count) = match plan_goes_render_window_with_full_specs(
        cmi_crop_spec,
        cmi_full_spec,
        dqf_crop_spec,
        dqf_full_spec,
        cmi_chunks.is_none(),
        ny,
        nx,
        crop_y0,
        crop_y1,
        crop_x0,
        crop_x1,
        io_workers,
        budget,
    ) {
        Ok((window, schedule)) => {
            match render_window(window, &schedule, &mut x_lookup, &mut y_lookup)? {
                Some(rendered) => rendered,
                None if window != (0, ny, 0, nx) => {
                    let (cy0, cy1, cx0, cx1) = window;
                    let cmi_crop_bytes = (cy1 - cy0)
                        .saturating_mul(cx1 - cx0)
                        .saturating_mul(cmi_elem_size);
                    let dqf_win_bytes = dqf_elem_size.map(|es| match schedule {
                        PairReadSchedule::Sequential {
                            dqf_window: DqfReadWindow::FullGrid,
                            ..
                        }
                        | PairReadSchedule::CompactDqf {
                            dqf_window: DqfReadWindow::FullGrid,
                            ..
                        } => ny.saturating_mul(nx).saturating_mul(es),
                        _ => (cy1 - cy0).saturating_mul(cx1 - cx0).saturating_mul(es),
                    });
                    let retry_budget = budget_after_retained(
                        budget,
                        schedule.hdf5_cached_bytes(cmi_crop_bytes, dqf_win_bytes),
                    );
                    match plan_cmi_dqf_for_window_with_full_specs(
                        cmi_full_spec,
                        cmi_full_spec,
                        dqf_full_spec,
                        dqf_full_spec,
                        ny,
                        nx,
                        0,
                        ny,
                        0,
                        nx,
                        io_workers,
                        retry_budget,
                    ) {
                        Ok((full_window, full_schedule)) => render_window(
                            full_window,
                            &full_schedule,
                            &mut x_lookup,
                            &mut y_lookup,
                        )?
                        .ok_or_else(|| {
                            "GOES projected cell fell outside coordinate grid".to_owned()
                        })?,
                        Err(full_err) if dqf_full_spec.is_some() => {
                            let (full_win, full_stream) = plan_streamed_cmi_render_with_full_specs(
                                cmi_full_spec,
                                cmi_full_spec,
                                dqf_full_spec,
                                dqf_full_spec,
                                ny,
                                nx,
                                0,
                                ny,
                                0,
                                nx,
                                output_pixels_bytes,
                                io_workers,
                                retry_budget,
                            )
                            .map_err(|stream_err| {
                                if full_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX) {
                                    full_err
                                } else if stream_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX) {
                                    stream_err
                                } else {
                                    full_err
                                }
                            })?;
                            render_streamed_window(
                                full_win,
                                &full_stream,
                                &mut x_lookup,
                                &mut y_lookup,
                            )?
                            .ok_or_else(|| {
                                "GOES projected cell fell outside coordinate grid".to_owned()
                            })?
                        }
                        Err(full_err) => return Err(full_err),
                    }
                }
                None => return Err("GOES projected cell fell outside coordinate grid".into()),
            }
        }
        Err(primary_err) if dqf_crop_spec.is_some() || dqf_full_spec.is_some() => {
            let (stream_win, stream_plan) = plan_streamed_cmi_render_with_full_specs(
                cmi_crop_spec,
                cmi_full_spec,
                dqf_crop_spec,
                dqf_full_spec,
                ny,
                nx,
                crop_y0,
                crop_y1,
                crop_x0,
                crop_x1,
                output_pixels_bytes,
                io_workers,
                budget,
            )
            .map_err(|stream_err| {
                if primary_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX) {
                    primary_err
                } else if stream_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX) {
                    stream_err
                } else {
                    primary_err
                }
            })?;
            match render_streamed_window(stream_win, &stream_plan, &mut x_lookup, &mut y_lookup)? {
                Some(rendered) => rendered,
                None if stream_win != (0, ny, 0, nx) => {
                    let retry_budget =
                        budget_after_retained(budget, stream_plan.hdf5_cached_bytes());
                    if dqf_full_spec.is_some() {
                        let (full_win, full_stream) = plan_streamed_cmi_render_with_full_specs(
                            cmi_full_spec,
                            cmi_full_spec,
                            dqf_full_spec,
                            dqf_full_spec,
                            ny,
                            nx,
                            0,
                            ny,
                            0,
                            nx,
                            output_pixels_bytes,
                            io_workers,
                            retry_budget,
                        )?;
                        render_streamed_window(
                            full_win,
                            &full_stream,
                            &mut x_lookup,
                            &mut y_lookup,
                        )?
                        .ok_or_else(|| {
                            "GOES projected cell fell outside coordinate grid".to_owned()
                        })?
                    } else {
                        let (full_win, full_sched) = plan_cmi_dqf_for_window_with_full_specs(
                            cmi_full_spec,
                            cmi_full_spec,
                            None,
                            None,
                            ny,
                            nx,
                            0,
                            ny,
                            0,
                            nx,
                            io_workers,
                            retry_budget,
                        )?;
                        render_window(full_win, &full_sched, &mut x_lookup, &mut y_lookup)?
                            .ok_or_else(|| {
                                "GOES projected cell fell outside coordinate grid".to_owned()
                            })?
                    }
                }
                None => return Err("GOES projected cell fell outside coordinate grid".into()),
            }
        }
        Err(primary_err) => return Err(primary_err),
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
        let timeout = crate::http::remote_timeout(Duration::from_secs(30));
        Self {
            client: Client::builder()
                .user_agent("SHARPpy-Reimagined")
                .connect_timeout(Duration::from_secs(8))
                .timeout(timeout)
                .build()
                .map_err(|error| error.to_string()),
        }
    }
}

impl SatelliteClient {
    /// Discover and render the GOES imagery frame nearest `when`, enforcing
    /// [`render_goes_frame_owned`]'s bounded decode memory and fail-closed `DQF` quality-mask
    /// admission limits.
    ///
    /// If the nearest candidate fails with [`DQF_ADMISSION_REFUSED_PREFIX`], at most
    /// [`MAX_DQF_REFUSAL_CANDIDATE_ATTEMPTS`] (`3`) scans strictly within [`DEFAULT_TIME_TOLERANCE`]
    /// (`20` minutes) are tried in nearest-time order, labeling `valid_time` and `source_url` from
    /// the scan actually rendered (or returning the first [`DQF_ADMISSION_REFUSED_PREFIX`] error if
    /// no eligible scan succeeds). Custom fetch callers using [`parse_listing`] +
    /// [`render_goes_frame`] should apply the same in-tolerance replacement rule.
    pub async fn fetch(
        &self,
        when: OffsetDateTime,
        bounds: Bounds,
        channel: &str,
        now: OffsetDateTime,
    ) -> Result<SatelliteFrame, String> {
        let (region, _) = catalog::resolve(channel)
            .ok_or_else(|| format!("unsupported imagery choice {channel:?}"))?;
        // Preserve automatic selection for callers rendering custom, unqualified bounds.
        let satellite = if channel.contains(':') {
            &region.satellite
        } else {
            choose_satellite(bounds)
        };
        let base_url = bucket_url(satellite).expect("known satellite");
        self.fetch_with_base_url(when, bounds, satellite, base_url, channel, now)
            .await
    }

    async fn fetch_with_base_url(
        &self,
        when: OffsetDateTime,
        bounds: Bounds,
        satellite: &str,
        base_url: &str,
        channel: &str,
        now: OffsetDateTime,
    ) -> Result<SatelliteFrame, String> {
        let (region, band) = catalog::resolve(channel)
            .ok_or_else(|| format!("unsupported imagery choice {channel:?}"))?;
        let sector = &region.sector;
        let requested = when.to_offset(UtcOffset::UTC);
        let base_hour = requested
            .replace_minute(0)
            .and_then(|t| t.replace_second(0))
            .and_then(|t| t.replace_nanosecond(0))
            .expect("hour start");
        let client = self.client.as_ref().map_err(Clone::clone)?;
        let fetch_hour = |offset: i64| async move {
            let hour = base_hour + time::Duration::hours(offset);
            if hour > requested + DEFAULT_TIME_TOLERANCE
                || hour + time::Duration::hours(1) <= requested - DEFAULT_TIME_TOLERANCE
                || hour > now
            {
                return Ok(Vec::new());
            }
            let prefix = format!(
                "ABI-L2-{sector}/{:04}/{:03}/{:02}/OR_ABI-L2-{sector}-M",
                hour.year(),
                hour.ordinal(),
                hour.hour()
            );
            let mut url = reqwest::Url::parse(&format!("{base_url}/"))
                .map_err(|e| format!("GOES request failed: {e}"))?;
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
            parse_listing_with_base_url(&bytes, satellite, base_url, channel)
        };
        let (prev, curr, next) = tokio::join!(fetch_hour(-1), fetch_hour(0), fetch_hour(1));
        let mut found: HashMap<String, SatelliteCandidate> = HashMap::new();
        let mut listing_error = None;
        for result in [prev, curr, next] {
            match result {
                Ok(items) => {
                    for candidate in items {
                        found.insert(candidate.key.clone(), candidate);
                    }
                }
                Err(error) => listing_error = Some(error),
            }
        }
        let mut candidates: Vec<SatelliteCandidate> = found.into_values().collect();
        if candidates.is_empty() {
            return Err(listing_error
                .unwrap_or_else(|| "no GOES frame was published near this time".to_owned()));
        }
        candidates.sort_by_key(|item| {
            let dt = item.scan_dt.expect("parsed scan_dt");
            ((dt - requested).abs(), dt)
        });
        let nearest_delta = (candidates[0].scan_dt.expect("parsed scan_dt") - requested).abs();
        if nearest_delta > DEFAULT_TIME_TOLERANCE {
            if let Some(error) = listing_error {
                return Err(error);
            }
            return Err(format!(
                "nearest GOES frame is {:.0} minutes away; the allowed mismatch is {:.0} minutes",
                nearest_delta.as_seconds_f64() / 60.0,
                DEFAULT_TIME_TOLERANCE.as_seconds_f64() / 60.0
            ));
        }

        let mut first_dqf_refusal: Option<String> = None;
        let mut attempts = 0_usize;
        for candidate in candidates {
            let selected = candidate.scan_dt.expect("parsed scan_dt");
            if (selected - requested).abs() > DEFAULT_TIME_TOLERANCE {
                break;
            }
            if candidate.size_bytes.is_some_and(|s| s > MAX_SOURCE_BYTES) {
                if first_dqf_refusal.is_some() {
                    continue;
                }
                return Err("GOES source object exceeds the safety limit".into());
            }
            if let Some(mut frame) = scan_cache::find(&candidate.url, bounds, channel) {
                frame.requested_time = format_rfc3339_utc(requested);
                return Ok(frame);
            }
            attempts += 1;
            let payload = match async {
                let resp = client
                    .get(&candidate.url)
                    .send()
                    .await
                    .map_err(|e| format!("GOES request failed: {e}"))?
                    .error_for_status()
                    .map_err(|e| format!("GOES request failed: {e}"))?;
                crate::http::body(resp, MAX_SOURCE_BYTES).await
            }
            .await
            {
                Ok(bytes) => bytes,
                Err(http_err) => return Err(first_dqf_refusal.unwrap_or(http_err)),
            };
            let channel_owned = channel.to_owned();
            let render_result = tokio::task::spawn_blocking(move || {
                render_goes_frame_owned(payload, bounds, &channel_owned, MAX_OUTPUT_PIXELS)
            })
            .await
            .map_err(|e| e.to_string())?;
            match render_result {
                Ok((png_bytes, coverage_fraction, native_resolution_km)) => {
                    let frame = SatelliteFrame {
                        product: channel.to_owned(),
                        satellite: candidate.satellite,
                        label: format!(
                            "{satellite} {} ({} µm) · {}",
                            band.name, band.microns, region.name
                        ),
                        bounds,
                        requested_time: format_rfc3339_utc(requested),
                        retrieved_at: format_rfc3339_utc(now),
                        valid_time: format_rfc3339_utc(selected),
                        update_interval_s: if sector == "CMIPC" { 300.0 } else { 600.0 },
                        coverage_fraction,
                        native_resolution_km,
                        attribution: ATTRIBUTION.to_owned(),
                        source_url: candidate.url,
                        png_bytes,
                    };
                    scan_cache::remember(&frame);
                    return Ok(frame);
                }
                Err(err)
                    if err.starts_with(DQF_ADMISSION_REFUSED_PREFIX)
                        && attempts < MAX_DQF_REFUSAL_CANDIDATE_ATTEMPTS =>
                {
                    if first_dqf_refusal.is_none() {
                        first_dqf_refusal = Some(err);
                    }
                }
                Err(err) => return Err(first_dqf_refusal.unwrap_or(err)),
            }
        }
        Err(first_dqf_refusal.expect("at least one in-tolerance GOES candidate attempted"))
    }
}

#[cfg(test)]
mod tests;
