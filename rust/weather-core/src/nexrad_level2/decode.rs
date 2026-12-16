//! Native US NEXRAD Level II (Archive II) BZip2 + Message 5/31 decoder.

use crate::polar_radar::{Radial, Sweep};
use crate::radar_sites::RadarSite;
use bzip2::bufread::BzDecoder;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;
use time::{format_description::well_known::Rfc3339, Duration, OffsetDateTime};

pub(super) const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_DECOMPRESSED_BYTES: usize = 256 * 1024 * 1024;
const MIN_BATCH_BYTES: usize = 64 * 1024;
const MAX_BATCH_BLOCKS: usize = 128;
const MAX_RECORDS: usize = 100_000;
const MAX_CUTS: usize = 64;
const MAX_RADIALS_PER_SWEEP: usize = 1440;
const MAX_GATES: usize = 2400;

pub(super) const TILTS: [(&str, f64, f64); 7] = [
    ("z", 0.25, 0.45),
    ("0", 0.45, 0.85),
    ("a", 0.85, 1.15),
    ("1", 1.15, 1.65),
    ("b", 1.65, 2.15),
    ("2", 2.15, 2.75),
    ("3", 2.75, 3.75),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum MomentKind {
    Reflectivity,
    CorrelationCoefficient,
}

impl MomentKind {
    pub(super) fn from_product(product: &str) -> Option<Self> {
        match product {
            "reflectivity" => Some(Self::Reflectivity),
            "correlation-coefficient" => Some(Self::CorrelationCoefficient),
            _ => None,
        }
    }
}

#[derive(PartialEq)]
struct MomentGeometry {
    num_gates: usize,
    first_gate_m: f64,
    gate_spacing_m: f64,
    scale: f32,
    offset: f32,
}

struct MomentRay<'a> {
    azimuth: f64,
    width: f64,
    angle: f64,
    day: u16,
    millis: u32,
    lat: f64,
    lon: f64,
    geometry: MomentGeometry,
    codes: &'a [u8],
}

struct ParsedRadial<'a> {
    elevation: u8,
    angle: f64,
    day: u16,
    millis: u32,
    status: u8,
    lat: Option<f64>,
    lon: Option<f64>,
    azimuth: f64,
    width: f64,
    ref_moment: Option<(MomentGeometry, &'a [u8])>,
    rho_moment: Option<(MomentGeometry, &'a [u8])>,
}

pub(super) struct DecodedCut {
    pub(super) sweep: Sweep,
    pub(super) when: OffsetDateTime,
}

pub(super) struct DecodedVolume {
    pub(super) cuts: HashMap<(MomentKind, &'static str), Arc<DecodedCut>>,
}

pub(super) fn decode_volume(
    bytes: &[u8],
    site: &RadarSite,
    expected: Option<OffsetDateTime>,
) -> Result<DecodedVolume, String> {
    if !(24..=MAX_FILE_BYTES).contains(&bytes.len()) || !bytes.starts_with(b"AR2V") {
        return Err("not a Level II archive volume".into());
    }
    let vol_site = std::str::from_utf8(&bytes[20..24])
        .map_err(|_| "invalid Level II volume site identifier".to_owned())?;
    let vol_time = scan_time(u32_at(bytes, 12)?, u32_at(bytes, 16)?)?;
    if !vol_site.eq_ignore_ascii_case(&site.id)
        || expected.is_some_and(|exp| (vol_time - exp).abs() > Duration::seconds(1))
    {
        return Err("volume site or time does not match the requested scan".into());
    }
    let records = unpack(&bytes[24..], MAX_DECOMPRESSED_BYTES)?;
    let mut offset = 0;
    let mut record_count = 0;
    let mut vcp_angles: Vec<f64> = Vec::new();
    let mut sweeps: Vec<Vec<ParsedRadial<'_>>> = Vec::new();
    let mut current_el: Option<u8> = None;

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
        } else if kind == 5 {
            if let Some(angles) = parse_vcp(&message[28..])? {
                vcp_angles = angles;
            }
        } else if kind == 31 {
            if halfwords != u16::MAX && (u16_at(header, 12)? != 1 || u16_at(header, 14)? != 1) {
                return Err("segmented Archive II radials are unsupported".into());
            }
            let radial = read_ray(&message[28..], site.id.as_bytes())?;
            let started = matches!(radial.status, 0 | 3 | 5);
            if sweeps.is_empty() || started || current_el != Some(radial.elevation) {
                if sweeps.len() >= MAX_CUTS {
                    return Err("too many Archive II elevations".into());
                }
                current_el = Some(radial.elevation);
                sweeps.push(Vec::new());
            }
            sweeps.last_mut().expect("sweep created above").push(radial);
        }
        offset += length;
    }

    struct PendingCut<'a> {
        angle: f64,
        when: OffsetDateTime,
        geometry: MomentGeometry,
        rays: Vec<MomentRay<'a>>,
    }
    let mut selected: HashMap<(MomentKind, &'static str), PendingCut<'_>> = HashMap::new();
    for moment_kind in [MomentKind::Reflectivity, MomentKind::CorrelationCoefficient] {
        for (sweep_index, sweep_rays) in sweeps.iter_mut().enumerate() {
            let mut rays: Vec<MomentRay<'_>> = Vec::new();
            for ray in sweep_rays {
                let chosen = match moment_kind {
                    MomentKind::Reflectivity => ray.ref_moment.take(),
                    MomentKind::CorrelationCoefficient => ray.rho_moment.take(),
                };
                let Some((geometry, codes)) = chosen else {
                    continue;
                };
                let (Some(lat), Some(lon)) = (ray.lat, ray.lon) else {
                    return Err("unsupported Level II moment geometry".into());
                };
                rays.push(MomentRay {
                    azimuth: ray.azimuth,
                    width: ray.width,
                    angle: ray.angle,
                    day: ray.day,
                    millis: ray.millis,
                    lat,
                    lon,
                    geometry,
                    codes,
                });
            }
            if rays.is_empty() {
                continue;
            }
            if rays.len() > MAX_RADIALS_PER_SWEEP {
                return Err("unsupported Level II moment geometry".into());
            }
            let angle = vcp_angles
                .get(sweep_index)
                .copied()
                .unwrap_or_else(|| median_angle(&rays));
            let Some(tilt) = tilt_for_angle(angle) else {
                continue;
            };
            let first = &rays[0];
            if !first.lat.is_finite()
                || !first.lon.is_finite()
                || (first.lat - site.lat).abs() > 1.0
                || (first.lon - site.lon).abs() > 1.0
            {
                return Err("unsupported Level II moment geometry".into());
            }
            let geometry = &first.geometry;
            if !valid_geometry(geometry) {
                return Err("unsupported Level II moment geometry".into());
            }
            for ray in &rays[1..] {
                if ray.geometry != *geometry || ray.codes.len() != geometry.num_gates {
                    return Err("inconsistent Level II moment gates".into());
                }
            }
            let sweep_time = scan_time(u32::from(first.day), first.millis)?;
            if expected
                .is_some_and(|exp| sweep_time < exp || sweep_time > exp + Duration::minutes(15))
            {
                return Err("invalid Level II sweep time".into());
            }
            let num_gates = geometry.num_gates;
            let replace = match selected.get(&(moment_kind, tilt)) {
                None => true,
                Some(prev) => (num_gates, sweep_time) > (prev.geometry.num_gates, prev.when),
            };
            if replace {
                let geom = MomentGeometry {
                    num_gates: geometry.num_gates,
                    first_gate_m: geometry.first_gate_m,
                    gate_spacing_m: geometry.gate_spacing_m,
                    scale: geometry.scale,
                    offset: geometry.offset,
                };
                selected.insert(
                    (moment_kind, tilt),
                    PendingCut {
                        angle,
                        when: sweep_time,
                        geometry: geom,
                        rays,
                    },
                );
            }
        }
    }
    if selected.is_empty() {
        return Err("volume contains no usable radar cuts".into());
    }
    let build_cut =
        |moment_kind: MomentKind, pending: PendingCut<'_>| -> Result<Arc<DecodedCut>, String> {
            let is_ref = moment_kind == MomentKind::Reflectivity;
            let first_gate_m = pending.geometry.first_gate_m;
            let gate_spacing_m = pending.geometry.gate_spacing_m;
            let scale = pending.geometry.scale;
            let offset = pending.geometry.offset;
            let lut = calibration_lut(scale, offset, is_ref);
            let radials = pending
                .rays
                .into_iter()
                .map(|ray| {
                    let values = match lut {
                        Some(ref table) => ray
                            .codes
                            .iter()
                            .map(|&raw| table[usize::from(raw)])
                            .collect(),
                        None => calibrate_gates_scalar(ray.codes, scale, offset, is_ref),
                    };
                    Radial {
                        azimuth: ray.azimuth,
                        width: ray.width,
                        elevation_angle: None,
                        first_gate_m,
                        gate_spacing_m,
                        values,
                    }
                })
                .collect::<Vec<_>>();
            Ok(Arc::new(DecodedCut {
                sweep: Sweep {
                    site_id: site.id.clone(),
                    valid_time: pending.when.format(&Rfc3339).map_err(|e| e.to_string())?,
                    elevation_angle: pending.angle,
                    radials,
                },
                when: pending.when,
            }))
        };
    let mut cuts: HashMap<_, Arc<DecodedCut>> = HashMap::with_capacity(selected.len());
    let total_selected_gates: usize = selected
        .values()
        .map(|p| p.rays.len() * p.geometry.num_gates)
        .sum();
    let workers = if selected.len() > 1 && total_selected_gates >= 250_000 {
        std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 8).min(selected.len()))
            .unwrap_or(1)
    } else {
        1
    };
    if workers <= 1 {
        for ((moment_kind, tilt), pending) in selected {
            cuts.insert((moment_kind, tilt), build_cut(moment_kind, pending)?);
        }
    } else {
        let mut items: Vec<_> = selected.into_iter().collect();
        let per_worker = items.len().div_ceil(workers);
        let mut batches = Vec::with_capacity(workers);
        while !items.is_empty() {
            let split = items.len().saturating_sub(per_worker);
            batches.push(items.split_off(split));
        }
        let built: Vec<Result<Vec<((MomentKind, &'static str), Arc<DecodedCut>)>, String>> =
            std::thread::scope(|scope| {
                let handles: Vec<_> = batches
                    .into_iter()
                    .map(|batch| {
                        scope.spawn(move || {
                            batch
                                .into_iter()
                                .map(|((kind, tilt), pending)| {
                                    Ok(((kind, tilt), build_cut(kind, pending)?))
                                })
                                .collect()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("nexrad cut calibration worker"))
                    .collect()
            });
        for batch in built {
            for (key, cut) in batch? {
                cuts.insert(key, cut);
            }
        }
    }
    Ok(DecodedVolume { cuts })
}

fn tilt_for_angle(angle: f64) -> Option<&'static str> {
    TILTS
        .iter()
        .find(|(_, low, high)| *low <= angle && angle < *high)
        .map(|(tilt, _, _)| *tilt)
}

fn median_angle(rays: &[MomentRay<'_>]) -> f64 {
    let mut angles = rays.iter().map(|r| r.angle).collect::<Vec<_>>();
    angles.sort_unstable_by(f64::total_cmp);
    let mid = angles.len() / 2;
    if angles.len().is_multiple_of(2) {
        (angles[mid - 1] + angles[mid]) * 0.5
    } else {
        angles[mid]
    }
}

fn valid_geometry(geometry: &MomentGeometry) -> bool {
    (1..=MAX_GATES).contains(&geometry.num_gates)
        && geometry.gate_spacing_m > 0.0
        && geometry.gate_spacing_m <= 1000.0
        && geometry.first_gate_m >= 0.0
        && geometry.first_gate_m <= 10_000.0
        && geometry.first_gate_m + (geometry.num_gates as f64) * geometry.gate_spacing_m
            <= 500_000.0
        && geometry.scale.is_finite()
        && geometry.scale > 0.0
        && geometry.offset.is_finite()
}

fn parse_vcp(bytes: &[u8]) -> Result<Option<Vec<f64>>, String> {
    if bytes.len() < 22 {
        return Ok(None);
    }
    let size_hw = u16_at(bytes, 0)?;
    if size_hw == 0 {
        return Ok(None);
    }
    let num_cuts = usize::from(u16_at(bytes, 6)?);
    if num_cuts > MAX_CUTS || 22 + num_cuts * 46 > bytes.len() {
        return Ok(None);
    }
    let mut angles = Vec::with_capacity(num_cuts);
    for index in 0..num_cuts {
        let raw = u16_at(bytes, 22 + index * 46)?;
        angles.push(f64::from(raw) * 360.0 / 65_536.0);
    }
    Ok(Some(angles))
}

fn unpack(bytes: &[u8], limit: usize) -> Result<Cow<'_, [u8]>, String> {
    if bytes.get(4..7) != Some(b"BZh") {
        return if bytes.len() <= limit {
            Ok(Cow::Borrowed(bytes))
        } else {
            Err("Archive II decompressed byte limit exceeded".into())
        };
    }
    let workers = if bytes.len() >= MIN_BATCH_BYTES {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
    } else {
        1
    };
    let mut input = bytes;
    let mut output = Vec::new();
    while workers > 1 && input.len() >= MIN_BATCH_BYTES {
        let Some((rest, parts)) = expand_batch(input, workers, limit - output.len()) else {
            break;
        };
        output.reserve(parts.iter().map(Vec::len).sum());
        for part in parts {
            output.extend_from_slice(&part);
        }
        input = rest;
    }
    while !input.is_empty() {
        inflate_block(next_block(&mut input)?, &mut output, limit)?;
    }
    Ok(Cow::Owned(output))
}

fn next_block<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], String> {
    let control = i32::from_be_bytes(field(input, 0)?);
    let length = control.unsigned_abs() as usize;
    if length == 0 || length > MAX_FILE_BYTES || (control < 0 && 4 + length != input.len()) {
        return Err("invalid Archive II compression block length".into());
    }
    let block = input
        .get(4..4 + length)
        .ok_or("truncated Archive II compression block")?;
    *input = &input[4 + length..];
    Ok(block)
}

fn inflate_block(block: &[u8], output: &mut Vec<u8>, limit: usize) -> Result<(), String> {
    let mut decoder = BzDecoder::new(block);
    decoder
        .by_ref()
        .take((limit - output.len() + 1) as u64)
        .read_to_end(output)
        .map_err(|e| format!("invalid Archive II BZip2 block: {e}"))?;
    if output.len() > limit {
        return Err("Archive II decompressed byte limit exceeded".into());
    }
    if decoder.total_in() != block.len() as u64 {
        return Err("trailing bytes in Archive II compression block".into());
    }
    Ok(())
}

// Keep the caller's input and output untouched until a whole batch succeeds.
// A skewed batch, invalid block or unavailable worker falls back to serial
// decoding with the original byte budget and first-error order.
fn expand_batch(
    mut input: &[u8],
    workers: usize,
    remaining: usize,
) -> Option<(&[u8], Vec<Vec<u8>>)> {
    let before = input.len();
    let mut blocks = Vec::with_capacity(MAX_BATCH_BLOCKS);
    while !input.is_empty() && blocks.len() < MAX_BATCH_BLOCKS {
        blocks.push(next_block(&mut input).ok()?);
    }
    if blocks.len() < workers || before - input.len() < MIN_BATCH_BYTES {
        return None;
    }
    // Include the byte used to detect overflow in each worker's share.
    let limit = (remaining / workers).min(8 * 1024 * 1024).checked_sub(1)?;
    let expand = |group: &[&[u8]]| {
        let mut bytes = Vec::new();
        for block in group {
            inflate_block(block, &mut bytes, limit).ok()?;
        }
        Some(bytes)
    };
    std::thread::scope(|scope| {
        let split = |index: usize| (index * blocks.len()).div_ceil(workers);
        let mut handles = Vec::with_capacity(workers - 1);
        for index in 1..workers {
            let group = &blocks[split(index)..split(index + 1)];
            handles.push(
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || expand(group))
                    .ok()?,
            );
        }
        let mut parts = Vec::with_capacity(workers);
        parts.push(expand(&blocks[..split(1)])?);
        for handle in handles {
            parts.push(
                handle
                    .join()
                    .expect("Archive II decompression worker panicked")?,
            );
        }
        Some((input, parts))
    })
}

fn read_ray<'a>(bytes: &'a [u8], site: &[u8]) -> Result<ParsedRadial<'a>, String> {
    if bytes.len() < 32 || !bytes[..4].eq_ignore_ascii_case(site) {
        return Err("truncated Archive II radial or mismatched site".into());
    }
    let day = u16_at(bytes, 8)?;
    let millis = u32_at(bytes, 4)?;
    if day == 0 || millis >= 86_400_000 {
        return Err("invalid Archive II acquisition time".into());
    }
    let azimuth = f64::from(f32_at(bytes, 12)?);
    let angle = f64::from(f32_at(bytes, 24)?);
    let elevation = bytes[22];
    let status = bytes[21] & 0x0f;
    if !azimuth.is_finite()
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
    if !(1..=10).contains(&count) || radial_length < table_end || radial_length > bytes.len() {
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
    let mut lat = None;
    let mut lon = None;
    let mut ref_moment = None;
    let mut rho_moment = None;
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
                if &block[1..4] == b"VOL" && block.len() >= 16 {
                    lat = Some(f64::from(f32_at(block, 8)?));
                    lon = Some(f64::from(f32_at(block, 12)?));
                }
            }
            b'D' => {
                if block.len() < 28 {
                    return Err("truncated Archive II moment header".into());
                }
                let name = &block[1..4];
                let is_ref = name == b"REF";
                let is_rho = name == b"RHO";
                if !is_ref && !is_rho {
                    continue;
                }
                let gates = usize::from(u16_at(block, 8)?);
                if block[19] != 8 {
                    return Err("unsupported Archive II moment word size".into());
                }
                if gates > MAX_GATES || 28 + gates > block.len() {
                    return Err("truncated or oversized Archive II gate data".into());
                }
                let scale = f32_at(block, 20)?;
                let offset = f32_at(block, 24)?;
                let geometry = MomentGeometry {
                    num_gates: gates,
                    first_gate_m: f64::from(u16_at(block, 10)?),
                    gate_spacing_m: f64::from(u16_at(block, 12)?),
                    scale,
                    offset,
                };
                if !valid_geometry(&geometry) {
                    return Err("unsupported Level II moment geometry".into());
                }
                let codes = &block[28..28 + gates];
                validate_gate_calibration(codes, scale, offset)?;
                if is_ref {
                    if ref_moment.is_some() {
                        return Err("duplicate REF moment in radial".into());
                    }
                    ref_moment = Some((geometry, codes));
                } else {
                    if rho_moment.is_some() {
                        return Err("duplicate RHO moment in radial".into());
                    }
                    rho_moment = Some((geometry, codes));
                }
            }
            _ => return Err("unknown Archive II radial data block".into()),
        }
    }
    Ok(ParsedRadial {
        elevation,
        angle,
        day,
        millis,
        status,
        lat,
        lon,
        azimuth,
        width,
        ref_moment,
        rho_moment,
    })
}

fn validate_gate_calibration(codes: &[u8], scale: f32, offset: f32) -> Result<(), String> {
    let calibrate = |raw: u8| (f32::from(raw) - offset) / scale;
    // Positive scale makes calibration monotone: checking endpoints validates all codes in O(1).
    if calibrate(2).is_finite() && calibrate(u8::MAX).is_finite() {
        return Ok(());
    }
    for &raw in codes {
        if raw >= 2 && !calibrate(raw).is_finite() {
            return Err("non-finite calibrated Archive II moment".into());
        }
    }
    Ok(())
}

fn calibration_lut(scale: f32, offset: f32, is_ref: bool) -> Option<[f32; 256]> {
    let calibrate = |raw: u8| (f32::from(raw) - offset) / scale;
    if !calibrate(2).is_finite() || !calibrate(u8::MAX).is_finite() {
        return None;
    }
    let mut levels = [f32::NAN; 256];
    levels[1] = if is_ref { f32::INFINITY } else { f32::NAN };
    for (raw, level) in levels.iter_mut().enumerate().skip(2) {
        *level = calibrate(raw as u8);
    }
    Some(levels)
}

fn calibrate_gates_scalar(codes: &[u8], scale: f32, offset: f32, is_ref: bool) -> Vec<f32> {
    let folded = if is_ref { f32::INFINITY } else { f32::NAN };
    codes
        .iter()
        .map(|&raw| match raw {
            0 => f32::NAN,
            1 => folded,
            _ => (f32::from(raw) - offset) / scale,
        })
        .collect()
}

#[cfg(test)]
fn calibrate_gates(
    codes: &[u8],
    scale: f32,
    offset: f32,
    is_ref: bool,
) -> Result<Vec<f32>, String> {
    validate_gate_calibration(codes, scale, offset)?;
    if let Some(table) = calibration_lut(scale, offset, is_ref) {
        return Ok(codes.iter().map(|&raw| table[usize::from(raw)]).collect());
    }
    Ok(calibrate_gates_scalar(codes, scale, offset, is_ref))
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
mod calibration_tests {
    use super::calibrate_gates;

    #[test]
    fn all_codes_match_scalar_calibration_on_both_sides_of_the_cutoff() {
        for length in [255, 256, 257, 1840] {
            let codes: Vec<_> = (0..length).map(|i| i as u8).collect();
            for (scale, offset, is_ref) in [(2.0, 66.0, true), (300.0, -60.5, false)] {
                let values = calibrate_gates(&codes, scale, offset, is_ref).unwrap();
                assert_eq!(values.len(), length);
                for (&raw, value) in codes.iter().zip(values) {
                    let expected = match raw {
                        0 => f32::NAN,
                        1 if is_ref => f32::INFINITY,
                        1 => f32::NAN,
                        _ => (f32::from(raw) - offset) / scale,
                    };
                    assert_eq!(value.to_bits(), expected.to_bits());
                }
            }
        }
    }

    #[test]
    fn overflow_only_matters_for_codes_present_in_the_ray() {
        let mut codes = [2; 256];
        let scale = f32::MIN_POSITIVE;
        assert_eq!(
            calibrate_gates(&codes, scale, 2.0, true).unwrap(),
            [0.0; 256]
        );
        codes[255] = 255;
        assert_eq!(
            calibrate_gates(&codes, scale, 2.0, true).unwrap_err(),
            "non-finite calibrated Archive II moment"
        );
    }
}

#[cfg(test)]
mod compression_tests {
    use super::*;
    use bzip2::{write::BzEncoder, Compression};
    use std::io::Write;

    #[test]
    fn ordered_streams_preserve_the_shared_byte_limit_and_reject_corruption() {
        let bytes = include_bytes!("../../resources/mrrl_mf94_20261111_100933.ar2v");
        let mut input = &bytes[24..];
        let mut blocks = Vec::new();
        while !input.is_empty() {
            let len = i32::from_be_bytes(input[..4].try_into().unwrap()).unsigned_abs() as usize;
            blocks.push(&input[4..4 + len]);
            input = &input[4 + len..];
        }
        let mut expected = Vec::new();
        for block in &blocks {
            inflate_block(block, &mut expected, MAX_DECOMPRESSED_BYTES).unwrap();
        }
        for workers in [2, 3, 4] {
            let (rest, parts) =
                expand_batch(&bytes[24..], workers, MAX_DECOMPRESSED_BYTES).unwrap();
            assert!(rest.is_empty());
            assert_eq!(parts.concat(), expected);
        }
        // The largest group exceeds its equal share, but the full volume fits.
        assert!(expand_batch(&bytes[24..], 4, expected.len()).is_none());
        assert_eq!(
            unpack(&bytes[24..], expected.len()).unwrap().as_ref(),
            expected
        );
        assert_eq!(
            unpack(&bytes[24..], expected.len() - 1).unwrap_err(),
            "Archive II decompressed byte limit exceeded"
        );

        let mut bad = bytes[24..].to_vec();
        let last = bad.len() - blocks.last().unwrap().len();
        bad[last] = 0;
        assert!(unpack(&bad, MAX_DECOMPRESSED_BYTES)
            .unwrap_err()
            .starts_with("invalid Archive II BZip2 block"));
        bad[last] = b'B';
        let longer = -((bad.len() - last + 1) as i32);
        bad[last - 4..last].copy_from_slice(&longer.to_be_bytes());
        bad.push(0);
        assert_eq!(
            unpack(&bad, MAX_DECOMPRESSED_BYTES).unwrap_err(),
            "trailing bytes in Archive II compression block"
        );
    }

    #[test]
    fn small_streams_share_one_volume_budget() {
        let mut encoder = BzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(b"X").unwrap();
        let stream = encoder.finish().unwrap();
        let mut block = (stream.len() as i32).to_be_bytes().to_vec();
        block.extend(stream);
        let bytes = block.repeat(1025);
        assert_eq!(unpack(&bytes, 1025).unwrap().as_ref(), vec![b'X'; 1025]);
        assert!(unpack(&bytes, 1024).is_err());
    }

    #[test]
    fn ordered_batches_keep_the_serial_tail_and_exact_volume_limit() {
        // Unequal, incompressible groups force the serial fallback at the exact limit.
        let mut seed = 1_u32;
        let mut compressed = Vec::new();
        let mut expected = Vec::new();
        for index in 0..=MAX_BATCH_BLOCKS {
            let bytes = if index == 0 {
                31_000
            } else if index % 32 == 0 {
                14_000
            } else {
                8
            };
            let start = expected.len();
            for _ in 0..bytes {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                expected.push((seed >> 24) as u8);
            }
            let mut encoder = BzEncoder::new(Vec::new(), Compression::fast());
            encoder.write_all(&expected[start..]).unwrap();
            let block = encoder.finish().unwrap();
            let sign = if index == MAX_BATCH_BLOCKS { -1 } else { 1 };
            compressed.extend_from_slice(&(sign * block.len() as i32).to_be_bytes());
            compressed.extend_from_slice(&block);
        }
        let (tail, parts) = expand_batch(&compressed, 4, MAX_DECOMPRESSED_BYTES).unwrap();
        assert_eq!(parts.len(), 4);
        let mut combined = parts.concat();
        assert!(!tail.is_empty());
        combined.extend_from_slice(&unpack(tail, expected.len()).unwrap());
        assert_eq!(combined, expected);
        assert_eq!(unpack(&compressed, expected.len()).unwrap(), expected);
        assert_eq!(
            unpack(&compressed, expected.len() - 1).unwrap_err(),
            "Archive II decompressed byte limit exceeded"
        );
    }

    #[test]
    fn an_earlier_block_error_takes_priority_over_a_later_boundary_error() {
        let mut input =
            include_bytes!("../../resources/mrrl_mf94_20261111_100933.ar2v")[24..].to_vec();
        // Include one extra byte in the first stream and truncate the last one.
        let length = u32_at(&input, 0).unwrap() as usize;
        input[..4].copy_from_slice(&((length + 1) as u32).to_be_bytes());
        input.insert(4 + length, 0);
        input.pop();
        assert_eq!(
            unpack(&input, MAX_DECOMPRESSED_BYTES).unwrap_err(),
            "trailing bytes in Archive II compression block"
        );
    }

    #[test]
    fn calibration_lut_and_validation_match_scalar_and_reject_present_overflow() {
        let codes: Vec<u8> = (0..=255).collect();
        for is_ref in [true, false] {
            let lut = calibration_lut(2.0, 66.0, is_ref).unwrap();
            let scalar = calibrate_gates_scalar(&codes, 2.0, 66.0, is_ref);
            for (raw, (a, b)) in lut.iter().zip(scalar.iter()).enumerate() {
                assert_eq!(a.to_bits(), b.to_bits(), "raw={raw} is_ref={is_ref}");
            }
        }
        // An overflowing upper endpoint does not reject rays that only use missing/folded/safe codes,
        // but rejects any ray containing a code that overflows to infinity.
        assert!(validate_gate_calibration(&[0, 1, 2], f32::MIN_POSITIVE, 2.0).is_ok());
        assert!(validate_gate_calibration(&[0, 1, 255], f32::MIN_POSITIVE, 2.0).is_err());
    }
}
