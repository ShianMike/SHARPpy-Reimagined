//! HDF5 dataset decoding, memory-bounded parallel read planning, and fallible worker spawning
//! for GOES fixed-grid imagery.

use hdf5_reader::{ByteOrder, Datatype, H5Type, SliceInfo, SliceInfoElem};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub(super) use super::hdf5_inspect::*;
use super::{
    colour_infrared, colour_visible_grey, MAX_PARALLEL_DECODE_BYTES, MAX_PARALLEL_SCRATCH_BYTES,
    MAX_READ_BYTES, MAX_SINGLE_READ_PEAK_BYTES,
};

/// `hdf5-reader` 0.13.0 retains both a raw slice buffer and a typed output buffer during
/// byte-order conversion or sparse fill materialization, and does not guarantee full chunk
/// coverage before a chunked slice read starts.
pub(super) const SLICE_BUFFER_MULTIPLIER: usize = 2;

/// `hdf5-reader` 0.13.0 caches a clone of full chunked raw reads up to 32 MiB inside
/// `Dataset::full_dataset_bytes`; above this threshold, `read_raw_bytes()` retains only the
/// returned buffer plus one decompressed chunk.
pub(super) const HDF5_HOT_FULL_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Target byte size per chunk-aligned sub-window when streaming `DQF` into a 1-bit mask or
/// streaming `CMI` tiles directly into output pixels.
const TARGET_STREAM_TILE_BYTES: usize = 16 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    static TEST_SPAWN_LIMIT: std::cell::RefCell<Option<std::sync::Arc<AtomicUsize>>> =
        const { std::cell::RefCell::new(None) };
    static TEST_FAIL_DQF_BITMASK_ALLOC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
struct TestBitmaskAllocFailGuard(bool);

#[cfg(test)]
impl Drop for TestBitmaskAllocFailGuard {
    fn drop(&mut self) {
        TEST_FAIL_DQF_BITMASK_ALLOC.with(|flag| flag.set(self.0));
    }
}

#[cfg(test)]
pub(super) fn with_test_dqf_bitmask_alloc_failure<R>(f: impl FnOnce() -> R) -> R {
    let prev = TEST_FAIL_DQF_BITMASK_ALLOC.with(|flag| flag.replace(true));
    let _guard = TestBitmaskAllocFailGuard(prev);
    f()
}

/// Error prefix returned when a present, shape-matched GOES `DQF` quality mask cannot be
/// verified, admitted, or allocated within the bounded decode limits.
///
/// Fetch callers that rank multiple eligible scans within their allowed time tolerance may
/// match `err.starts_with(DQF_ADMISSION_REFUSED_PREFIX)` to try another in-tolerance scan
/// (labeling `valid_time` and `source_url` from the scan actually rendered) instead of
/// rendering unscreened imagery.
pub const DQF_ADMISSION_REFUSED_PREFIX: &str = "GOES DQF quality mask admission refused";

pub(super) fn format_dqf_admission_refusal(detail: impl std::fmt::Display) -> String {
    let text = detail.to_string();
    if text.starts_with(DQF_ADMISSION_REFUSED_PREFIX) {
        text
    } else {
        format!("{DQF_ADMISSION_REFUSED_PREFIX}: {text}")
    }
}

#[cfg(test)]
struct TestSpawnLimitGuard(Option<std::sync::Arc<AtomicUsize>>);

#[cfg(test)]
impl Drop for TestSpawnLimitGuard {
    fn drop(&mut self) {
        TEST_SPAWN_LIMIT.with(|cell| {
            *cell.borrow_mut() = self.0.take();
        });
    }
}

#[cfg(test)]
pub(super) fn with_test_spawn_limit<R>(limit: usize, f: impl FnOnce() -> R) -> R {
    let shared = std::sync::Arc::new(AtomicUsize::new(limit));
    let prev = TEST_SPAWN_LIMIT.with(|cell| cell.borrow_mut().replace(shared));
    let _guard = TestSpawnLimitGuard(prev);
    f()
}

pub(super) fn spawn_scoped_worker<'scope, 'env, F, T>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    f: F,
) -> std::io::Result<std::thread::ScopedJoinHandle<'scope, T>>
where
    F: FnOnce() -> T + Send + 'scope,
    T: Send + 'scope,
{
    #[cfg(test)]
    {
        let shared = TEST_SPAWN_LIMIT.with(|cell| cell.borrow().clone());
        if let Some(limit) = shared {
            let mut rem = limit.load(Ordering::SeqCst);
            let acquired = loop {
                let Some(next) = rem.checked_sub(1) else {
                    break false;
                };
                match limit.compare_exchange_weak(rem, next, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => break true,
                    Err(actual) => rem = actual,
                }
            };
            if !acquired {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WouldBlock,
                    "simulated thread spawn limit reached",
                ));
            }
            return std::thread::Builder::new().spawn_scoped(scope, move || {
                let prev = TEST_SPAWN_LIMIT.with(|cell| cell.borrow_mut().replace(limit));
                let _guard = TestSpawnLimitGuard(prev);
                f()
            });
        }
    }
    std::thread::Builder::new().spawn_scoped(scope, f)
}

// Keep axis samples packed when reading 1-D coordinate datasets or single-buffer raw grids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SampleKind {
    U8,
    I8,
    U16(ByteOrder),
    I16(ByteOrder),
    F32(ByteOrder),
    F64(ByteOrder),
}

#[inline]
fn decode_raw_sample(
    raw: &[u8],
    kind: SampleKind,
    index: usize,
    fill: Option<f64>,
    scale: f64,
    offset: f64,
) -> f64 {
    let scale_float = |value: f64, tolerance: f64| {
        if !value.is_finite()
            || fill.is_some_and(|f| (value - f).abs() <= tolerance * f.abs().max(1.0))
        {
            f64::NAN
        } else {
            value * scale + offset
        }
    };
    let value = match kind {
        SampleKind::U8 => f64::from(raw[index]),
        SampleKind::I8 => f64::from(raw[index] as i8),
        SampleKind::U16(order) => {
            let bytes = raw.as_chunks::<2>().0[index];
            f64::from(match order {
                ByteOrder::LittleEndian => u16::from_le_bytes(bytes),
                ByteOrder::BigEndian => u16::from_be_bytes(bytes),
            })
        }
        SampleKind::I16(order) => {
            let bytes = raw.as_chunks::<2>().0[index];
            f64::from(match order {
                ByteOrder::LittleEndian => i16::from_le_bytes(bytes),
                ByteOrder::BigEndian => i16::from_be_bytes(bytes),
            })
        }
        SampleKind::F32(order) => {
            let bytes = raw.as_chunks::<4>().0[index];
            let v = f64::from(match order {
                ByteOrder::LittleEndian => f32::from_le_bytes(bytes),
                ByteOrder::BigEndian => f32::from_be_bytes(bytes),
            });
            return scale_float(v, 1e-6);
        }
        SampleKind::F64(order) => {
            let bytes = raw.as_chunks::<8>().0[index];
            let v = match order {
                ByteOrder::LittleEndian => f64::from_le_bytes(bytes),
                ByteOrder::BigEndian => f64::from_be_bytes(bytes),
            };
            return scale_float(v, 1e-12);
        }
    };
    if fill == Some(value) {
        f64::NAN
    } else {
        value * scale + offset
    }
}

pub(super) struct Samples {
    pub(super) raw: Vec<u8>,
    pub(super) kind: SampleKind,
    pub(super) fill: Option<f64>,
    pub(super) scale: f64,
    pub(super) offset: f64,
}

impl Samples {
    pub(super) fn value(&self, index: usize) -> f64 {
        decode_raw_sample(
            &self.raw,
            self.kind,
            index,
            self.fill,
            self.scale,
            self.offset,
        )
    }
}

fn read_samples(
    dataset: &hdf5_reader::Dataset,
    expected_len: usize,
    default_fill: Option<f64>,
) -> Result<Samples, String> {
    let raw = dataset.read_raw_bytes().map_err(|e| e.to_string())?;
    let meta = read_sample_meta(dataset, default_fill);
    let kind = match *dataset.dtype() {
        Datatype::FixedPoint {
            size: 1, signed, ..
        } if raw.len() == expected_len => {
            if signed && !meta.unsigned_attr {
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
            if signed && !meta.unsigned_attr {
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
        scale: meta.scale,
        offset: meta.offset,
        fill: meta.fill,
    })
}

pub(super) const MAX_AXIS_LEN: usize = 262_144;

pub(super) fn read_axis(
    file: &hdf5_reader::Hdf5File,
    dataset: &hdf5_reader::Dataset,
    len: usize,
    raw_file_len: usize,
) -> Result<Vec<f64>, String> {
    if len > MAX_AXIS_LEN {
        return Err("GOES fixed-grid coordinate axis exceeds safety limit".into());
    }
    let elem_size = dtype_elem_size(dataset.dtype())
        .ok_or_else(|| "GOES netCDF lacks supported imagery array dtype".to_owned())?;
    verify_1d_axis_filters(file, dataset, elem_size, raw_file_len)?;
    let samples = read_samples(dataset, len, None)?;
    let mut out = try_alloc_vec::<f64>(len)?;
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = samples.value(i);
    }
    Ok(out)
}

pub(super) fn dtype_elem_size(dtype: &Datatype) -> Option<usize> {
    match *dtype {
        Datatype::FixedPoint { size: 1, .. } => Some(1),
        Datatype::FixedPoint { size: 2, .. } => Some(2),
        Datatype::FloatingPoint { size: 4, .. } => Some(4),
        Datatype::FloatingPoint { size: 8, .. } => Some(8),
        _ => None,
    }
}

struct SampleMeta {
    fill: Option<f64>,
    scale: f64,
    offset: f64,
    unsigned_attr: bool,
}

fn read_sample_meta(dataset: &hdf5_reader::Dataset, default_fill: Option<f64>) -> SampleMeta {
    let unsigned_attr = dataset
        .attribute("_Unsigned")
        .ok()
        .and_then(|a| a.read_string().ok())
        .is_some_and(|s| s.eq_ignore_ascii_case("true"));
    let fill = dataset
        .attribute("_FillValue")
        .ok()
        .and_then(|a| match (&a.datatype, unsigned_attr) {
            (
                Datatype::FixedPoint {
                    size: 1,
                    signed: true,
                    ..
                },
                true,
            ) => a.read_scalar::<i8>().ok().map(|v| f64::from(v as u8)),
            (
                Datatype::FixedPoint {
                    size: 2,
                    signed: true,
                    ..
                },
                true,
            ) => a.read_scalar::<i16>().ok().map(|v| f64::from(v as u16)),
            _ => a.read_as_f64().ok(),
        })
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
    SampleMeta {
        fill,
        scale,
        offset,
        unsigned_attr,
    }
}

pub(super) enum TypedData {
    U8(Vec<u8>),
    I8(Vec<i8>),
    U16(Vec<u16>),
    I16(Vec<i16>),
    F32(Vec<f32>),
    F64(Vec<f64>),
    Raw { bytes: Vec<u8>, kind: SampleKind },
}

pub(super) struct GridSamples {
    pub(super) data: TypedData,
    pub(super) unsigned_attr: bool,
    pub(super) fill: Option<f64>,
    pub(super) scale: f64,
    pub(super) offset: f64,
}

impl GridSamples {
    #[inline]
    pub(super) fn value(&self, index: usize) -> f64 {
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
            TypedData::Raw { bytes, kind } => {
                return decode_raw_sample(bytes, *kind, index, self.fill, self.scale, self.offset);
            }
        };
        if self.fill == Some(value) {
            f64::NAN
        } else {
            value * self.scale + self.offset
        }
    }

    pub(super) fn build_dqf_ok_byte_lut(&self) -> Option<[bool; 256]> {
        let signed = match &self.data {
            TypedData::U8(_)
            | TypedData::Raw {
                kind: SampleKind::U8,
                ..
            } => false,
            TypedData::I8(_) => !self.unsigned_attr,
            TypedData::Raw {
                kind: SampleKind::I8,
                ..
            } => true,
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

    pub(super) fn populate_dqf_bitmask_tile(
        &self,
        tile_h: usize,
        tile_w: usize,
        row_off: usize,
        col_off: usize,
        mask_nx: usize,
        mask: &mut DqfBitmask,
    ) {
        if let Some(lut) = self.build_dqf_ok_byte_lut() {
            match &self.data {
                TypedData::U8(v)
                | TypedData::Raw {
                    bytes: v,
                    kind: SampleKind::U8 | SampleKind::I8,
                } => {
                    for r in 0..tile_h {
                        let src_row = r * tile_w;
                        let dst_row = (row_off + r) * mask_nx + col_off;
                        for c in 0..tile_w {
                            if lut[v[src_row + c] as usize] {
                                mask.set_ok(dst_row + c);
                            }
                        }
                    }
                    return;
                }
                TypedData::I8(v) => {
                    for r in 0..tile_h {
                        let src_row = r * tile_w;
                        let dst_row = (row_off + r) * mask_nx + col_off;
                        for c in 0..tile_w {
                            if lut[v[src_row + c] as u8 as usize] {
                                mask.set_ok(dst_row + c);
                            }
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        for r in 0..tile_h {
            let src_row = r * tile_w;
            let dst_row = (row_off + r) * mask_nx + col_off;
            for c in 0..tile_w {
                let flag = self.value(src_row + c);
                if flag.is_finite() && flag <= 1.0 {
                    mask.set_ok(dst_row + c);
                }
            }
        }
    }

    pub(super) fn build_visible_lut(&self, total_pixels: usize) -> Option<Vec<[u8; 2]>> {
        let (len, signed) = match &self.data {
            TypedData::U8(_)
            | TypedData::Raw {
                kind: SampleKind::U8,
                ..
            } => (256, false),
            TypedData::I8(_) => (256, !self.unsigned_attr),
            TypedData::Raw {
                kind: SampleKind::I8,
                ..
            } => (256, true),
            TypedData::U16(_)
            | TypedData::Raw {
                kind: SampleKind::U16(_),
                ..
            } if total_pixels >= 65_536 => (65_536, false),
            TypedData::I16(_) if total_pixels >= 65_536 => (65_536, !self.unsigned_attr),
            TypedData::Raw {
                kind: SampleKind::I16(_),
                ..
            } if total_pixels >= 65_536 => (65_536, true),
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

    pub(super) fn build_infrared_lut(&self, total_pixels: usize) -> Option<Vec<[u8; 4]>> {
        let (len, signed) = match &self.data {
            TypedData::U8(_)
            | TypedData::Raw {
                kind: SampleKind::U8,
                ..
            } => (256, false),
            TypedData::I8(_) => (256, !self.unsigned_attr),
            TypedData::Raw {
                kind: SampleKind::I8,
                ..
            } => (256, true),
            TypedData::U16(_)
            | TypedData::Raw {
                kind: SampleKind::U16(_),
                ..
            } if total_pixels >= 65_536 => (65_536, false),
            TypedData::I16(_) if total_pixels >= 65_536 => (65_536, !self.unsigned_attr),
            TypedData::Raw {
                kind: SampleKind::I16(_),
                ..
            } if total_pixels >= 65_536 => (65_536, true),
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

pub(super) fn checked_region_elems(
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    elem_size: usize,
) -> Result<(usize, usize, usize, usize), String> {
    if elem_size == 0 {
        return Err("GOES netCDF lacks supported imagery array dtype".into());
    }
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

#[allow(clippy::too_many_arguments)]
pub(super) fn should_expand_contiguous_crop(
    cmi_is_contiguous: bool,
    cmi_elem_size: usize,
    dqf_elem_size: Option<usize>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> bool {
    if !cmi_is_contiguous {
        return false;
    }
    let Ok((_, _, _, full_cmi_bytes)) = checked_region_elems(0, ny, 0, nx, cmi_elem_size) else {
        return false;
    };
    if let Some(dqf_size) = dqf_elem_size.filter(|&s| s > 0) {
        let Ok((_, _, _, full_dqf_bytes)) = checked_region_elems(0, ny, 0, nx, dqf_size) else {
            return false;
        };
        if full_cmi_bytes.saturating_add(full_dqf_bytes) > MAX_SINGLE_READ_PEAK_BYTES {
            return false;
        }
    }
    (y1 - y0).saturating_mul(x1 - x0).saturating_mul(4) >= ny.saturating_mul(nx)
}

pub(super) struct DqfBitmask {
    words: Vec<u64>,
}

pub(super) const fn dqf_bitmask_bytes(total_elems: usize) -> usize {
    total_elems
        .div_ceil(64)
        .saturating_mul(std::mem::size_of::<u64>())
}

impl DqfBitmask {
    pub(super) fn try_new_zeroed(total_elems: usize) -> Result<Self, String> {
        #[cfg(test)]
        if TEST_FAIL_DQF_BITMASK_ALLOC.with(|flag| flag.get()) {
            return Err(format_dqf_admission_refusal(
                "GOES decoded grid exceeded available memory",
            ));
        }
        Ok(Self {
            words: try_alloc_vec::<u64>(total_elems.div_ceil(64))
                .map_err(format_dqf_admission_refusal)?,
        })
    }

    #[inline(always)]
    pub(super) fn set_ok(&mut self, index: usize) {
        self.words[index >> 6] |= 1_u64 << (index & 63);
    }

    #[inline(always)]
    pub(super) fn is_ok(&self, index: usize) -> bool {
        (self.words[index >> 6] >> (index & 63)) & 1 != 0
    }
}

pub(super) enum DqfSource {
    Grid(GridSamples),
    Bitmask(DqfBitmask),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ReadBudget {
    /// Maximum total live bytes (destinations + active worker buffers) allowed for parallel plans.
    pub(super) parallel_total_bytes: usize,
    /// Maximum transient scratch bytes above live destinations for parallel or streamed plans.
    pub(super) parallel_scratch_bytes: usize,
    /// Maximum peak bytes allowed for a single whole-window typed `read_slice`.
    pub(super) serial_slice_peak_bytes: usize,
    /// Hard peak memory ceiling for any single-dataset plan (including `RawFull` and 1-worker
    /// streamed plans).
    pub(super) max_peak_bytes: usize,
}

impl ReadBudget {
    pub(super) const fn default_goes() -> Self {
        Self {
            parallel_total_bytes: MAX_PARALLEL_DECODE_BYTES,
            parallel_scratch_bytes: MAX_PARALLEL_SCRATCH_BYTES,
            serial_slice_peak_bytes: MAX_READ_BYTES,
            max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
        }
    }

    #[cfg(test)]
    pub(super) const fn with_parallel_total(parallel_total_bytes: usize) -> Self {
        Self {
            parallel_total_bytes,
            parallel_scratch_bytes: MAX_PARALLEL_SCRATCH_BYTES,
            serial_slice_peak_bytes: MAX_READ_BYTES,
            max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ReadPlan {
    Serial {
        total_elems: usize,
        peak_bytes: usize,
        retained_index_bytes: usize,
    },
    RawFull {
        total_elems: usize,
        peak_bytes: usize,
        retained_bytes: usize,
    },
    Bands {
        total_elems: usize,
        cy: usize,
        cr0: usize,
        cr1: usize,
        bands_count: usize,
        cr_per_band: usize,
        max_cr_per_call: usize,
        peak_bytes: usize,
        retained_index_bytes: usize,
    },
    Tiles {
        total_elems: usize,
        cy: usize,
        cx: usize,
        cr0: usize,
        cc0: usize,
        cc1: usize,
        active_workers: usize,
        cc_per_group: usize,
        num_col_groups: usize,
        total_items: usize,
        peak_bytes: usize,
        retained_index_bytes: usize,
    },
}

impl ReadPlan {
    pub(super) fn peak_bytes(&self) -> usize {
        match *self {
            Self::Serial { peak_bytes, .. }
            | Self::RawFull { peak_bytes, .. }
            | Self::Bands { peak_bytes, .. }
            | Self::Tiles { peak_bytes, .. } => peak_bytes,
        }
    }

    pub(super) fn retained_bytes(&self, dest_bytes: usize) -> usize {
        match *self {
            Self::RawFull { retained_bytes, .. } => retained_bytes,
            Self::Serial {
                retained_index_bytes,
                ..
            }
            | Self::Bands {
                retained_index_bytes,
                ..
            }
            | Self::Tiles {
                retained_index_bytes,
                ..
            } => dest_bytes.saturating_add(retained_index_bytes),
        }
    }

    pub(super) fn hdf5_cached_bytes(&self, dest_bytes: usize) -> usize {
        self.retained_bytes(dest_bytes).saturating_sub(dest_bytes)
    }

    pub(super) fn slice_calls(&self) -> usize {
        match *self {
            Self::Serial { .. } | Self::RawFull { .. } => 1,
            Self::Bands {
                cr0,
                cr1,
                bands_count,
                cr_per_band,
                max_cr_per_call,
                ..
            } => {
                let step = max_cr_per_call.max(1);
                if bands_count <= 1 {
                    (cr1 - cr0 + 1).div_ceil(step)
                } else {
                    let mut calls = 0_usize;
                    for b in 0..bands_count {
                        let b_cr0 = cr0 + b * cr_per_band;
                        if b_cr0 > cr1 {
                            break;
                        }
                        let b_cr1 = b_cr0.saturating_add(cr_per_band - 1).min(cr1);
                        calls = calls.saturating_add((b_cr1 - b_cr0 + 1).div_ceil(step));
                    }
                    calls
                }
            }
            Self::Tiles { total_items, .. } => total_items,
        }
    }

    /// Return an equivalent plan that executes on the calling thread without spawning workers,
    /// preserving the admitted sub-band or tile memory bounds.
    pub(super) fn as_single_worker(&self) -> Self {
        match *self {
            Self::Serial { .. } | Self::RawFull { .. } => self.clone(),
            Self::Bands {
                total_elems,
                cy,
                cr0,
                cr1,
                max_cr_per_call,
                peak_bytes,
                retained_index_bytes,
                ..
            } => Self::Bands {
                total_elems,
                cy,
                cr0,
                cr1,
                bands_count: 1,
                cr_per_band: cr1 - cr0 + 1,
                max_cr_per_call,
                peak_bytes,
                retained_index_bytes,
            },
            Self::Tiles {
                total_elems,
                cy,
                cx,
                cr0,
                cc0,
                cc1,
                cc_per_group,
                num_col_groups,
                total_items,
                peak_bytes,
                retained_index_bytes,
                ..
            } => Self::Tiles {
                total_elems,
                cy,
                cx,
                cr0,
                cc0,
                cc1,
                active_workers: 1,
                cc_per_group,
                num_col_groups,
                total_items,
                peak_bytes,
                retained_index_bytes,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RegionPlanSpec<'a> {
    pub(super) chunks: Option<&'a [u32]>,
    pub(super) chunk_index: ChunkIndexProfile,
    pub(super) chunk_filter_scratch: ChunkFilterScratch,
    pub(super) elem_size: usize,
    pub(super) is_full_dataset: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan_region_read(
    spec: RegionPlanSpec<'_>,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    workers: usize,
    budget: ReadBudget,
) -> Result<ReadPlan, String> {
    let (sub_ny, sub_nx, total_elems, total_bytes) =
        checked_region_elems(y0, y1, x0, x1, spec.elem_size)?;

    if spec.chunks.is_some() && spec.chunk_filter_scratch == ChunkFilterScratch::Unbounded {
        return Err("GOES chunk filter pipeline has unbounded decode scratch".into());
    }

    let chunk_geo = match spec.chunks.filter(|c| c.len() == 2) {
        Some(chunks) => {
            let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX).max(1);
            let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX).max(1);
            let chunk_bytes = cy.saturating_mul(cx).saturating_mul(spec.elem_size);
            let chunk_scratch = match spec.chunk_filter_scratch {
                ChunkFilterScratch::SingleBuffer => chunk_bytes,
                ChunkFilterScratch::BoundedBytes(bytes) => bytes.max(chunk_bytes),
                ChunkFilterScratch::Unbounded => {
                    return Err("GOES chunk filter pipeline has unbounded decode scratch".into());
                }
            };
            let allow_parallel_chunks = spec.chunk_index.allow_parallel(spec.chunks);
            let cr0 = y0 / cy;
            let cr1 = (y1 - 1) / cy;
            let cc0 = x0 / cx;
            let cc1 = (x1 - 1) / cx;
            let num_cr = cr1 - cr0 + 1;
            let num_cc = cc1 - cc0 + 1;
            Some((
                cy,
                cx,
                chunk_scratch,
                allow_parallel_chunks,
                cr0,
                cr1,
                cc0,
                cc1,
                num_cr,
                num_cc,
            ))
        }
        None => None,
    };

    let row_bytes = sub_nx.saturating_mul(spec.elem_size);
    let (serial_peak_bytes, serial_retained_index) = match chunk_geo {
        Some((_, _, chunk_scratch, _, _, _, _, _, num_cr, num_cc)) => {
            let region_chunks = num_cr.saturating_mul(num_cc);
            let retained_idx = spec
                .chunk_index
                .retained_slice_cache_bytes(region_chunks, region_chunks);
            let worker_peak = spec.chunk_index.slice_call_worker_peak(
                region_chunks,
                region_chunks,
                total_bytes,
                chunk_scratch,
            );
            (retained_idx.saturating_add(worker_peak), retained_idx)
        }
        None => (
            total_bytes
                .saturating_mul(SLICE_BUFFER_MULTIPLIER)
                .saturating_add(row_bytes),
            0,
        ),
    };

    let max_calls = chunk_geo.and_then(|(_, _, _, _, _, _, _, _, num_cr, num_cc)| {
        spec.chunk_index
            .max_slice_calls(num_cr.saturating_mul(num_cc))
    });

    // Try multi-worker chunk-aligned band or tile plans when the live destination, retained
    // slice-index cache, and active worker buffers fit within both parallel budgets.
    let parallel_scratch_budget = budget
        .parallel_total_bytes
        .saturating_sub(total_bytes)
        .min(budget.parallel_scratch_bytes)
        .min(budget.max_peak_bytes.saturating_sub(total_bytes));

    if let Some((
        cy,
        cx,
        chunk_scratch,
        allow_parallel_chunks,
        cr0,
        cr1,
        cc0,
        cc1,
        num_cr,
        num_cc,
    )) = chunk_geo
    {
        let region_chunks = num_cr.saturating_mul(num_cc);
        if workers > 1
            && allow_parallel_chunks
            && parallel_scratch_budget > 0
            && !max_calls.is_some_and(|limit| limit <= 1)
            && region_chunks > 1
        {
            if num_cr >= workers || num_cc == 1 {
                let strip_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(sub_nx)
                    .saturating_mul(spec.elem_size);
                let worker_cap = workers.min(num_cr).min(max_calls.unwrap_or(usize::MAX));
                if worker_cap > 1 {
                    let cr_per_band = num_cr.div_ceil(worker_cap);
                    let actual_bands = num_cr.div_ceil(cr_per_band);
                    if actual_bands > 1 {
                        let max_call_chunks = cr_per_band.saturating_mul(num_cc);
                        let retained_index_bytes = spec
                            .chunk_index
                            .retained_slice_cache_bytes(region_chunks, max_call_chunks);
                        let mut workers_sum = 0_usize;
                        for b in 0..actual_bands {
                            let b_cr0 = cr0 + b * cr_per_band;
                            let b_cr1 = b_cr0.saturating_add(cr_per_band - 1).min(cr1);
                            let r0 = b_cr0.saturating_mul(cy).max(y0);
                            let r1 = b_cr1.saturating_add(1).saturating_mul(cy).min(y1);
                            let band_bytes = (r1 - r0)
                                .saturating_mul(sub_nx)
                                .saturating_mul(spec.elem_size);
                            let band_chunks = (b_cr1 - b_cr0 + 1).saturating_mul(num_cc);
                            workers_sum = workers_sum.saturating_add(
                                spec.chunk_index.slice_call_worker_peak(
                                    region_chunks,
                                    band_chunks,
                                    band_bytes,
                                    chunk_scratch,
                                ),
                            );
                        }
                        let worker_scratch = retained_index_bytes.saturating_add(workers_sum);
                        if worker_scratch <= parallel_scratch_budget {
                            return Ok(ReadPlan::Bands {
                                total_elems,
                                cy,
                                cr0,
                                cr1,
                                bands_count: actual_bands,
                                cr_per_band,
                                max_cr_per_call: cr_per_band,
                                peak_bytes: total_bytes.saturating_add(worker_scratch),
                                retained_index_bytes,
                            });
                        }
                    }

                    for candidate_bands in (2..=worker_cap).rev() {
                        let cr_per_band = num_cr.div_ceil(candidate_bands);
                        let actual_bands = num_cr.div_ceil(cr_per_band);
                        if actual_bands <= 1 {
                            continue;
                        }
                        let scratch_for_cr = |eff_k: usize| -> (usize, usize, usize) {
                            let call_chunks = eff_k.saturating_mul(num_cc);
                            let call_bytes = eff_k.saturating_mul(strip_bytes).min(total_bytes);
                            let per_worker = spec.chunk_index.slice_call_worker_peak(
                                region_chunks,
                                call_chunks,
                                call_bytes,
                                chunk_scratch,
                            );
                            let mut planned_calls = 0_usize;
                            for b in 0..actual_bands {
                                let b_cr0 = cr0 + b * cr_per_band;
                                let b_cr1 = b_cr0.saturating_add(cr_per_band - 1).min(cr1);
                                planned_calls = planned_calls
                                    .saturating_add((b_cr1 - b_cr0 + 1).div_ceil(eff_k));
                            }
                            let retained = spec
                                .chunk_index
                                .retained_slice_cache_bytes(region_chunks, call_chunks);
                            (
                                retained.saturating_add(actual_bands.saturating_mul(per_worker)),
                                planned_calls,
                                retained,
                            )
                        };
                        if scratch_for_cr(1).0 > parallel_scratch_budget {
                            continue;
                        }
                        let mut lo = 1_usize;
                        let mut hi = cr_per_band;
                        while lo < hi {
                            let mid = lo + (hi - lo).div_ceil(2);
                            if scratch_for_cr(mid).0 <= parallel_scratch_budget {
                                lo = mid;
                            } else {
                                hi = mid - 1;
                            }
                        }
                        let (worker_scratch, planned_calls, retained_index_bytes) =
                            scratch_for_cr(lo);
                        if max_calls.is_some_and(|limit| planned_calls > limit) {
                            continue;
                        }
                        return Ok(ReadPlan::Bands {
                            total_elems,
                            cy,
                            cr0,
                            cr1,
                            bands_count: actual_bands,
                            cr_per_band,
                            max_cr_per_call: lo,
                            peak_bytes: total_bytes.saturating_add(worker_scratch),
                            retained_index_bytes,
                        });
                    }
                }
            }

            if num_cc > 1 {
                let single_tile_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(cx.min(sub_nx))
                    .saturating_mul(spec.elem_size);
                let max_active = workers.min(region_chunks);
                let max_group_cols = if num_cr == 1 {
                    num_cc.saturating_sub(1).max(1)
                } else {
                    num_cc
                };
                for candidate_workers in (2..=max_active).rev() {
                    let worker_cost = |cc: usize, active: usize| -> (usize, usize) {
                        let call_bytes = cc.saturating_mul(single_tile_bytes);
                        let per_worker = spec.chunk_index.slice_call_worker_peak(
                            region_chunks,
                            cc,
                            call_bytes,
                            chunk_scratch,
                        );
                        let retained = spec
                            .chunk_index
                            .retained_slice_cache_bytes(region_chunks, cc);
                        (
                            retained.saturating_add(active.saturating_mul(per_worker)),
                            retained,
                        )
                    };
                    if worker_cost(1, candidate_workers).0 > parallel_scratch_budget {
                        continue;
                    }
                    let mut lo = 1_usize;
                    let mut hi = max_group_cols;
                    while lo < hi {
                        let mid = lo + (hi - lo).div_ceil(2);
                        if worker_cost(mid, candidate_workers).0 <= parallel_scratch_budget {
                            lo = mid;
                        } else {
                            hi = mid - 1;
                        }
                    }
                    let max_cc_per_group = lo;
                    let mut target_col_groups =
                        (candidate_workers * 4).div_ceil(num_cr).min(num_cc);
                    if let Some(limit) = max_calls {
                        let max_col_groups = limit / num_cr;
                        if max_col_groups == 0 {
                            break;
                        }
                        target_col_groups = target_col_groups.min(max_col_groups);
                    }
                    let cc_per_group = num_cc.div_ceil(target_col_groups).min(max_cc_per_group);
                    let num_col_groups = num_cc.div_ceil(cc_per_group);
                    let total_items = num_cr.saturating_mul(num_col_groups);
                    let effective_workers = candidate_workers.min(total_items);
                    if effective_workers <= 1 {
                        continue;
                    }
                    if max_calls.is_some_and(|limit| total_items > limit) {
                        continue;
                    }
                    let (worker_scratch, retained_index_bytes) =
                        worker_cost(cc_per_group, effective_workers);
                    if worker_scratch > parallel_scratch_budget {
                        continue;
                    }
                    return Ok(ReadPlan::Tiles {
                        total_elems,
                        cy,
                        cx,
                        cr0,
                        cc0,
                        cc1,
                        active_workers: effective_workers,
                        cc_per_group,
                        num_col_groups,
                        total_items,
                        peak_bytes: total_bytes.saturating_add(worker_scratch),
                        retained_index_bytes,
                    });
                }
            }
        }
    }

    // Single-threaded fallback with explicit peak-memory enforcement:
    // 1. Direct whole-window typed `read_slice` when its worst-case 2x peak fits `slice_limit`.
    let slice_limit = budget.serial_slice_peak_bytes.min(budget.max_peak_bytes);
    if serial_peak_bytes <= slice_limit {
        return Ok(ReadPlan::Serial {
            total_elems,
            peak_bytes: serial_peak_bytes,
            retained_index_bytes: serial_retained_index,
        });
    }

    // 2. Single-buffer `read_raw_bytes()` for full-dataset reads whenever `hdf5-reader` will not
    //    duplicate the buffer in its 32 MiB hot full-dataset cache.
    if spec.is_full_dataset {
        let raw_full = match chunk_geo {
            None => Some((total_bytes, total_bytes)),
            Some((_, _, chunk_scratch, _, _, _, _, _, num_cr, num_cc))
                if total_bytes > HDF5_HOT_FULL_CACHE_MAX_BYTES =>
            {
                let region_chunks = num_cr.saturating_mul(num_cc);
                let (extra_peak, retained_idx, _) = spec
                    .chunk_index
                    .raw_full_index_bytes(region_chunks, chunk_scratch);
                Some((
                    total_bytes.saturating_add(extra_peak),
                    total_bytes.saturating_add(retained_idx),
                ))
            }
            Some(_) => None,
        };
        if let Some((raw_peak, retained_bytes)) = raw_full {
            if raw_peak <= budget.max_peak_bytes {
                return Ok(ReadPlan::RawFull {
                    total_elems,
                    peak_bytes: raw_peak,
                    retained_bytes,
                });
            }
        }
    }

    // 3. Single-worker streamed bands or tiles into one destination buffer so large partial crops
    //    and constrained serial reads never allocate two full-window buffers simultaneously.
    let try_plan_streamed = |scratch_cap: usize| -> Option<ReadPlan> {
        if scratch_cap == 0 {
            return None;
        }
        if let Some((cy, cx, chunk_scratch, _, cr0, cr1, cc0, cc1, num_cr, num_cc)) = chunk_geo {
            let region_chunks = num_cr.saturating_mul(num_cc);
            if num_cr > 1 {
                let strip_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(sub_nx)
                    .saturating_mul(spec.elem_size);
                let max_cr = num_cr.saturating_sub(1).max(1);
                let cost_1w = |k: usize| -> (usize, usize) {
                    let call_chunks = k.saturating_mul(num_cc);
                    let call_bytes = k.saturating_mul(strip_bytes).min(total_bytes);
                    let per_worker = spec.chunk_index.slice_call_worker_peak(
                        region_chunks,
                        call_chunks,
                        call_bytes,
                        chunk_scratch,
                    );
                    let retained = spec
                        .chunk_index
                        .retained_slice_cache_bytes(region_chunks, call_chunks);
                    (retained.saturating_add(per_worker), retained)
                };
                if cost_1w(1).0 <= scratch_cap {
                    let mut lo = 1_usize;
                    let mut hi = max_cr;
                    while lo < hi {
                        let mid = lo + (hi - lo).div_ceil(2);
                        if cost_1w(mid).0 <= scratch_cap {
                            lo = mid;
                        } else {
                            hi = mid - 1;
                        }
                    }
                    let (worker_scratch, retained_index_bytes) = cost_1w(lo);
                    let planned_calls = num_cr.div_ceil(lo);
                    let peak_bytes = total_bytes.saturating_add(worker_scratch);
                    if max_calls.is_none_or(|limit| planned_calls <= limit)
                        && peak_bytes < serial_peak_bytes
                        && peak_bytes <= budget.max_peak_bytes
                    {
                        return Some(ReadPlan::Bands {
                            total_elems,
                            cy,
                            cr0,
                            cr1,
                            bands_count: 1,
                            cr_per_band: num_cr,
                            max_cr_per_call: lo,
                            peak_bytes,
                            retained_index_bytes,
                        });
                    }
                }
            }
            if num_cc > 1 {
                let single_tile_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(cx.min(sub_nx))
                    .saturating_mul(spec.elem_size);
                let max_cols = if num_cr == 1 {
                    num_cc.saturating_sub(1).max(1)
                } else {
                    num_cc
                };
                let cost_1w = |cc: usize| -> (usize, usize) {
                    let call_bytes = cc.saturating_mul(single_tile_bytes);
                    let per_worker = spec.chunk_index.slice_call_worker_peak(
                        region_chunks,
                        cc,
                        call_bytes,
                        chunk_scratch,
                    );
                    let retained = spec
                        .chunk_index
                        .retained_slice_cache_bytes(region_chunks, cc);
                    (retained.saturating_add(per_worker), retained)
                };
                if cost_1w(1).0 <= scratch_cap {
                    let mut lo = 1_usize;
                    let mut hi = max_cols;
                    while lo < hi {
                        let mid = lo + (hi - lo).div_ceil(2);
                        if cost_1w(mid).0 <= scratch_cap {
                            lo = mid;
                        } else {
                            hi = mid - 1;
                        }
                    }
                    let (worker_scratch, retained_index_bytes) = cost_1w(lo);
                    let num_col_groups = num_cc.div_ceil(lo);
                    let total_items = num_cr.saturating_mul(num_col_groups);
                    let peak_bytes = total_bytes.saturating_add(worker_scratch);
                    if total_items > 1
                        && max_calls.is_none_or(|limit| total_items <= limit)
                        && peak_bytes < serial_peak_bytes
                        && peak_bytes <= budget.max_peak_bytes
                    {
                        return Some(ReadPlan::Tiles {
                            total_elems,
                            cy,
                            cx,
                            cr0,
                            cc0,
                            cc1,
                            active_workers: 1,
                            cc_per_group: lo,
                            num_col_groups,
                            total_items,
                            peak_bytes,
                            retained_index_bytes,
                        });
                    }
                }
            }
        } else if sub_ny > 1 {
            let row_call_unit = row_bytes.saturating_mul(SLICE_BUFFER_MULTIPLIER);
            if row_call_unit.saturating_add(row_bytes) <= scratch_cap {
                let max_rows_per_call =
                    (scratch_cap.saturating_sub(row_bytes) / row_call_unit).clamp(1, sub_ny - 1);
                let worker_scratch = max_rows_per_call
                    .saturating_mul(row_call_unit)
                    .saturating_add(row_bytes)
                    .min(serial_peak_bytes);
                let peak_bytes = total_bytes.saturating_add(worker_scratch);
                if peak_bytes < serial_peak_bytes && peak_bytes <= budget.max_peak_bytes {
                    return Some(ReadPlan::Bands {
                        total_elems,
                        cy: 1,
                        cr0: y0,
                        cr1: y1 - 1,
                        bands_count: 1,
                        cr_per_band: sub_ny,
                        max_cr_per_call: max_rows_per_call,
                        peak_bytes,
                        retained_index_bytes: 0,
                    });
                }
            }
        }
        None
    };

    let tight_scratch = slice_limit
        .saturating_sub(total_bytes)
        .min(budget.parallel_scratch_bytes);
    if let Some(plan) = try_plan_streamed(tight_scratch) {
        return Ok(plan);
    }
    let wide_scratch = budget
        .max_peak_bytes
        .saturating_sub(total_bytes)
        .min(budget.parallel_scratch_bytes);
    if wide_scratch > tight_scratch {
        if let Some(plan) = try_plan_streamed(wide_scratch) {
            return Ok(plan);
        }
    }
    let hard_scratch = budget.max_peak_bytes.saturating_sub(total_bytes);
    if hard_scratch > wide_scratch {
        if let Some(plan) = try_plan_streamed(hard_scratch) {
            return Ok(plan);
        }
    }

    // 3b. For chunked full datasets <= 32 MiB that could not stream (e.g. a single large chunk),
    //     `read_raw_bytes()` clones the buffer into `Dataset::full_dataset_bytes` after copying
    //     chunks while both the cached chunk index and the working chunk index remain live.
    if spec.is_full_dataset {
        if let Some((_, _, chunk_scratch, _, _, _, _, _, num_cr, num_cc)) = chunk_geo {
            if total_bytes <= HDF5_HOT_FULL_CACHE_MAX_BYTES {
                let region_chunks = num_cr.saturating_mul(num_cc);
                let (extra_peak, retained_idx, working_idx) = spec
                    .chunk_index
                    .raw_full_index_bytes(region_chunks, chunk_scratch);
                let retained_bytes = total_bytes.saturating_mul(2).saturating_add(retained_idx);
                let clone_peak = retained_bytes.saturating_add(working_idx);
                let raw_peak = total_bytes.saturating_add(extra_peak).max(clone_peak);
                if raw_peak <= budget.max_peak_bytes {
                    return Ok(ReadPlan::RawFull {
                        total_elems,
                        peak_bytes: raw_peak,
                        retained_bytes,
                    });
                }
            }
        }
    }

    // 4. Only fall back to whole-window `Serial` if it still stays within `max_peak_bytes`.
    if serial_peak_bytes <= budget.max_peak_bytes {
        return Ok(ReadPlan::Serial {
            total_elems,
            peak_bytes: serial_peak_bytes,
            retained_index_bytes: serial_retained_index,
        });
    }

    Err(format!(
        "GOES decoded grid peak memory ({serial_peak_bytes} bytes) exceeds safety limit ({} bytes)",
        budget.max_peak_bytes
    ))
}

pub(super) type SourceWindow = (usize, usize, usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DqfReadWindow {
    /// DQF covers the same `(y0, y1, x0, x1)` window as CMI.
    SameAsCmi,
    /// CMI covers a partial crop while DQF uses a full-grid `(0, ny, 0, nx)` read.
    FullGrid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DqfMaskPlan {
    Whole {
        plan: ReadPlan,
        bitmask_bytes: usize,
        peak_bytes: usize,
        retained_after_drop_bytes: usize,
    },
    Tiled {
        step_y: usize,
        step_x: usize,
        tile_budget: ReadBudget,
        bitmask_bytes: usize,
        peak_bytes: usize,
        retained_after_drop_bytes: usize,
    },
}

impl DqfMaskPlan {
    pub(super) fn bitmask_bytes(&self) -> usize {
        match *self {
            Self::Whole { bitmask_bytes, .. } | Self::Tiled { bitmask_bytes, .. } => bitmask_bytes,
        }
    }

    pub(super) fn peak_bytes(&self) -> usize {
        match *self {
            Self::Whole { peak_bytes, .. } | Self::Tiled { peak_bytes, .. } => peak_bytes,
        }
    }

    pub(super) fn retained_after_drop_bytes(&self) -> usize {
        match *self {
            Self::Whole {
                retained_after_drop_bytes,
                ..
            }
            | Self::Tiled {
                retained_after_drop_bytes,
                ..
            } => retained_after_drop_bytes,
        }
    }

    pub(super) fn hdf5_cached_bytes(&self) -> usize {
        self.retained_after_drop_bytes()
            .saturating_sub(self.bitmask_bytes())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PairReadSchedule {
    CmiOnly(ReadPlan),
    Concurrent {
        cmi: ReadPlan,
        dqf: ReadPlan,
    },
    Sequential {
        cmi: ReadPlan,
        dqf: ReadPlan,
        dqf_first: bool,
        dqf_window: DqfReadWindow,
    },
    /// Bounded path that reduces `DQF` into a 1-bit-per-cell `DqfBitmask` and drops the `DQF`
    /// grid before reading `CMI`, so two large grids (e.g. two 128 MiB full-sector grids) never
    /// have to be held together in memory.
    CompactDqf {
        cmi: ReadPlan,
        dqf: DqfMaskPlan,
        dqf_window: DqfReadWindow,
    },
}

impl PairReadSchedule {
    pub(super) fn hdf5_cached_bytes(
        &self,
        cmi_dest_bytes: usize,
        dqf_dest_bytes: Option<usize>,
    ) -> usize {
        match self {
            Self::CmiOnly(cmi) => cmi.hdf5_cached_bytes(cmi_dest_bytes),
            Self::Concurrent { cmi, dqf } | Self::Sequential { cmi, dqf, .. } => cmi
                .hdf5_cached_bytes(cmi_dest_bytes)
                .saturating_add(dqf.hdf5_cached_bytes(dqf_dest_bytes.unwrap_or(0))),
            Self::CompactDqf { cmi, dqf, .. } => cmi
                .hdf5_cached_bytes(cmi_dest_bytes)
                .saturating_add(dqf.hdf5_cached_bytes()),
        }
    }
}

pub(super) fn budget_after_retained(budget: ReadBudget, retained_bytes: usize) -> ReadBudget {
    ReadBudget {
        parallel_total_bytes: budget.parallel_total_bytes.saturating_sub(retained_bytes),
        parallel_scratch_bytes: budget.parallel_scratch_bytes,
        serial_slice_peak_bytes: budget
            .serial_slice_peak_bytes
            .saturating_sub(retained_bytes),
        max_peak_bytes: budget.max_peak_bytes.saturating_sub(retained_bytes),
    }
}

fn region_chunk_count(chunks: Option<&[u32]>, y0: usize, y1: usize, x0: usize, x1: usize) -> usize {
    let Some(c) = chunks.filter(|c| c.len() == 2) else {
        return 0;
    };
    if y0 >= y1 || x0 >= x1 {
        return 0;
    }
    let cy = usize::try_from(c[0]).unwrap_or(usize::MAX).max(1);
    let cx = usize::try_from(c[1]).unwrap_or(usize::MAX).max(1);
    ((y1 - 1) / cy - y0 / cy + 1).saturating_mul((x1 - 1) / cx - x0 / cx + 1)
}

fn stream_tile_steps_with_target(
    chunks: Option<&[u32]>,
    sub_ny: usize,
    sub_nx: usize,
    elem_size: usize,
    target_bytes: usize,
) -> (usize, usize) {
    let target = target_bytes.max(1);
    if let Some(c) = chunks.filter(|c| c.len() == 2) {
        let cy = usize::try_from(c[0]).unwrap_or(usize::MAX).max(1);
        let cx = usize::try_from(c[1]).unwrap_or(usize::MAX).max(1);
        let strip_bytes = cy
            .min(sub_ny)
            .saturating_mul(sub_nx)
            .saturating_mul(elem_size);
        if strip_bytes <= target {
            let cr_mult = (target / strip_bytes.max(1)).max(1);
            (cy.saturating_mul(cr_mult).min(sub_ny).max(1), sub_nx)
        } else {
            let one_tile_bytes = cy
                .min(sub_ny)
                .saturating_mul(cx.min(sub_nx))
                .saturating_mul(elem_size);
            let cc_mult = (target / one_tile_bytes.max(1)).max(1);
            (
                cy.min(sub_ny).max(1),
                cx.saturating_mul(cc_mult).min(sub_nx).max(1),
            )
        }
    } else {
        let row_bytes = sub_nx.saturating_mul(elem_size).max(1);
        let step_y = (target / row_bytes).clamp(1, sub_ny.max(1));
        (step_y, sub_nx)
    }
}

fn stream_step_candidates(
    chunks: Option<&[u32]>,
    sub_ny: usize,
    sub_nx: usize,
    elem_size: usize,
    headroom_bytes: usize,
) -> [(usize, usize); 3] {
    let target = TARGET_STREAM_TILE_BYTES
        .min(headroom_bytes / (SLICE_BUFFER_MULTIPLIER + 1))
        .max(1);
    let primary = stream_tile_steps_with_target(chunks, sub_ny, sub_nx, elem_size, target);
    let (balanced_step, min_step) = if let Some(c) = chunks.filter(|c| c.len() == 2) {
        let cy = usize::try_from(c[0]).unwrap_or(usize::MAX).max(1);
        let cx = usize::try_from(c[1]).unwrap_or(usize::MAX).max(1);
        let min_s = (cy.min(sub_ny).max(1), cx.min(sub_nx).max(1));
        let num_cr = sub_ny.div_ceil(cy).max(1);
        let num_cc = sub_nx.div_ceil(cx).max(1);
        let total_chunks = num_cr.saturating_mul(num_cc);
        // Balance the 32-slot retained HDF5 slice-index cache (`32 * tile_chunks * 64` B) against
        // per-tile `StreamTileDestRect` metadata (`(total_chunks / tile_chunks) * 32` B) on
        // fine-chunked grids (`sqrt(total_chunks) / 8` chunks per tile).
        let target_tile_chunks =
            ((total_chunks as f64).sqrt() as usize / 8).clamp(1, total_chunks.max(1));
        let balanced = if target_tile_chunks >= num_cc {
            let cr_mult = (target_tile_chunks / num_cc).max(1);
            (cy.saturating_mul(cr_mult).min(sub_ny).max(1), sub_nx.max(1))
        } else {
            (
                cy.min(sub_ny).max(1),
                cx.saturating_mul(target_tile_chunks).min(sub_nx).max(1),
            )
        };
        (balanced, min_s)
    } else {
        let min_s = (1, sub_nx.max(1));
        (min_s, min_s)
    };
    [primary, balanced_step, min_step]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StreamTileDestRect {
    pub(super) row_start: usize,
    pub(super) row_end: usize,
    pub(super) col_start: usize,
    pub(super) col_end: usize,
}

impl Default for StreamTileDestRect {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl StreamTileDestRect {
    pub(super) const EMPTY: Self = Self {
        row_start: usize::MAX,
        row_end: 0,
        col_start: usize::MAX,
        col_end: 0,
    };

    pub(super) const fn full(width: usize, height_px: usize) -> Self {
        Self {
            row_start: 0,
            row_end: height_px,
            col_start: 0,
            col_end: width,
        }
    }

    #[inline(always)]
    pub(super) const fn is_empty(self) -> bool {
        self.row_start >= self.row_end || self.col_start >= self.col_end
    }

    #[inline(always)]
    pub(super) fn record(&mut self, row: usize, col: usize) {
        if row < self.row_start {
            self.row_start = row;
        }
        if row + 1 > self.row_end {
            self.row_end = row + 1;
        }
        if col < self.col_start {
            self.col_start = col;
        }
        if col + 1 > self.col_end {
            self.col_end = col + 1;
        }
    }

    #[inline]
    pub(super) fn merge_from(&mut self, other: Self) {
        if other.is_empty() {
            return;
        }
        if other.row_start < self.row_start {
            self.row_start = other.row_start;
        }
        if other.row_end > self.row_end {
            self.row_end = other.row_end;
        }
        if other.col_start < self.col_start {
            self.col_start = other.col_start;
        }
        if other.col_end > self.col_end {
            self.col_end = other.col_end;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StreamTileGrid {
    y0: usize,
    x0: usize,
    chunk_2d: Option<(usize, usize, usize, usize, usize, usize)>,
    step_y: usize,
    step_x: usize,
    num_rows: usize,
    num_cols: usize,
}

impl StreamTileGrid {
    pub(super) fn new(
        y0: usize,
        y1: usize,
        x0: usize,
        x1: usize,
        chunks: Option<&[u32]>,
        step_y: usize,
        step_x: usize,
    ) -> Self {
        if y0 >= y1 || x0 >= x1 {
            return Self {
                y0,
                x0,
                chunk_2d: None,
                step_y: step_y.max(1),
                step_x: step_x.max(1),
                num_rows: 0,
                num_cols: 0,
            };
        }
        if let Some(c) = chunks.filter(|c| c.len() == 2) {
            let cy = usize::try_from(c[0]).unwrap_or(usize::MAX).max(1);
            let cx = usize::try_from(c[1]).unwrap_or(usize::MAX).max(1);
            let cr0 = y0 / cy;
            let cr1 = (y1 - 1) / cy;
            let cc0 = x0 / cx;
            let cc1 = (x1 - 1) / cx;
            let blocks_y = (step_y / cy).max(1);
            let blocks_x = (step_x / cx).max(1);
            Self {
                y0,
                x0,
                chunk_2d: Some((cy, cx, cr0, cc0, blocks_y, blocks_x)),
                step_y: step_y.max(1),
                step_x: step_x.max(1),
                num_rows: (cr1 - cr0 + 1).div_ceil(blocks_y),
                num_cols: (cc1 - cc0 + 1).div_ceil(blocks_x),
            }
        } else {
            let sy = step_y.max(1);
            let sx = step_x.max(1);
            Self {
                y0,
                x0,
                chunk_2d: None,
                step_y: sy,
                step_x: sx,
                num_rows: (y1 - y0).div_ceil(sy),
                num_cols: (x1 - x0).div_ceil(sx),
            }
        }
    }

    pub(super) fn num_tiles(&self) -> usize {
        self.num_rows.saturating_mul(self.num_cols)
    }

    #[inline(always)]
    pub(super) fn tile_index(&self, yi: usize, xi: usize) -> usize {
        if let Some((cy, cx, cr0, cc0, blocks_y, blocks_x)) = self.chunk_2d {
            let tr = ((yi / cy) - cr0) / blocks_y;
            let tc = ((xi / cx) - cc0) / blocks_x;
            tr * self.num_cols + tc
        } else {
            let tr = (yi - self.y0) / self.step_y;
            let tc = (xi - self.x0) / self.step_x;
            tr * self.num_cols + tc
        }
    }
}

pub(super) fn try_alloc_dest_rects(num_tiles: usize) -> Result<Vec<StreamTileDestRect>, String> {
    try_alloc_vec::<StreamTileDestRect>(num_tiles)
}

pub(super) fn iter_stream_tiles(
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    chunks: Option<&[u32]>,
    step_y: usize,
    step_x: usize,
) -> impl Iterator<Item = SourceWindow> {
    let chunk_2d = chunks.filter(|c| c.len() == 2).map(|c| {
        (
            usize::try_from(c[0]).unwrap_or(usize::MAX).max(1),
            usize::try_from(c[1]).unwrap_or(usize::MAX).max(1),
        )
    });
    let next_end = move |pos: usize, limit: usize, step: usize, chunk_dim: Option<usize>| {
        if let Some(cd) = chunk_dim {
            let blocks = (step / cd).max(1);
            (pos / cd)
                .saturating_add(blocks)
                .saturating_mul(cd)
                .min(limit)
                .max(pos.saturating_add(1).min(limit))
        } else {
            pos.saturating_add(step.max(1)).min(limit)
        }
    };
    let mut ty0 = y0;
    let mut tx0 = x0;
    std::iter::from_fn(move || {
        if ty0 >= y1 || y0 >= y1 || x0 >= x1 {
            return None;
        }
        let ty1 = next_end(ty0, y1, step_y, chunk_2d.map(|(cy, _)| cy));
        let tx1 = next_end(tx0, x1, step_x, chunk_2d.map(|(_, cx)| cx));
        let item = (ty0, ty1, tx0, tx1);
        if tx1 < x1 {
            tx0 = tx1;
        } else {
            tx0 = x0;
            ty0 = ty1;
        }
        Some(item)
    })
}

fn tiled_stream_retained_index_bytes(
    spec: RegionPlanSpec<'_>,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    step_y: usize,
    step_x: usize,
) -> usize {
    let Some(c) = spec.chunks.filter(|c| c.len() == 2) else {
        return 0;
    };
    let cy = usize::try_from(c[0]).unwrap_or(usize::MAX).max(1);
    let cx = usize::try_from(c[1]).unwrap_or(usize::MAX).max(1);
    let region_chunks = ((y1 - 1) / cy - y0 / cy + 1).saturating_mul((x1 - 1) / cx - x0 / cx + 1);
    let blocks_y = (step_y / cy).max(1);
    let blocks_x = (step_x / cx).max(1);
    let max_tile_cy = blocks_y.min((y1 - 1) / cy - y0 / cy + 1);
    let max_tile_cx = blocks_x.min((x1 - 1) / cx - x0 / cx + 1);
    let max_tile_chunks = max_tile_cy.saturating_mul(max_tile_cx);
    spec.chunk_index
        .retained_slice_cache_bytes(region_chunks, max_tile_chunks)
}

pub(super) fn plan_dqf_bitmask(
    dqf: RegionPlanSpec<'_>,
    dy0: usize,
    dy1: usize,
    dx0: usize,
    dx1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<DqfMaskPlan, String> {
    if dqf.chunks.is_some() && dqf.chunk_filter_scratch == ChunkFilterScratch::Unbounded {
        return Err(format_dqf_admission_refusal(
            "chunk filter pipeline has unbounded or unverified decode scratch",
        ));
    }
    let (d_ny, d_nx, total_elems, dqf_dest_bytes) =
        checked_region_elems(dy0, dy1, dx0, dx1, dqf.elem_size)
            .map_err(format_dqf_admission_refusal)?;
    let bitmask_bytes = dqf_bitmask_bytes(total_elems);
    if bitmask_bytes >= budget.max_peak_bytes {
        return Err(format_dqf_admission_refusal(format!(
            "GOES DQF bitmask ({bitmask_bytes} bytes) exceeds safety limit ({} bytes)",
            budget.max_peak_bytes
        )));
    }
    let dqf_region_chunks = region_chunk_count(dqf.chunks, dy0, dy1, dx0, dx1);
    let inner_budget = budget_after_retained(budget, bitmask_bytes);
    if let Ok(plan) = plan_region_read(dqf, dy0, dy1, dx0, dx1, io_workers, inner_budget) {
        if dqf
            .chunk_index
            .multi_call_walk_records(dqf_region_chunks, plan.slice_calls())
            .is_ok()
        {
            let peak_bytes = bitmask_bytes.saturating_add(plan.peak_bytes());
            if peak_bytes <= budget.max_peak_bytes {
                let retained_after_drop_bytes =
                    bitmask_bytes.saturating_add(plan.hdf5_cached_bytes(dqf_dest_bytes));
                return Ok(DqfMaskPlan::Whole {
                    plan,
                    bitmask_bytes,
                    peak_bytes,
                    retained_after_drop_bytes,
                });
            }
        }
    }

    let candidates = stream_step_candidates(
        dqf.chunks,
        d_ny,
        d_nx,
        dqf.elem_size,
        budget.max_peak_bytes.saturating_sub(bitmask_bytes),
    );
    let mut last_err = String::new();
    for (idx, (step_y, step_x)) in candidates.into_iter().enumerate() {
        if candidates[..idx].contains(&(step_y, step_x)) {
            continue;
        }
        let total_retained_idx =
            tiled_stream_retained_index_bytes(dqf, dy0, dy1, dx0, dx1, step_y, step_x);
        let retained_after_drop_bytes = bitmask_bytes.saturating_add(total_retained_idx);
        if retained_after_drop_bytes >= budget.max_peak_bytes {
            last_err = format!(
                "GOES DQF bitmask + index cache ({retained_after_drop_bytes} bytes) exceeds safety limit ({} bytes)",
                budget.max_peak_bytes
            );
            continue;
        }
        let tile_grid = StreamTileGrid::new(dy0, dy1, dx0, dx1, dqf.chunks, step_y, step_x);
        dqf.chunk_index
            .multi_call_walk_records(dqf_region_chunks, tile_grid.num_tiles())
            .map_err(format_dqf_admission_refusal)?;
        let tile_budget = budget_after_retained(budget, retained_after_drop_bytes);
        let tile_spec = RegionPlanSpec {
            is_full_dataset: false,
            ..dqf
        };
        let mut max_peak = retained_after_drop_bytes;
        let mut total_calls = 0_usize;
        let mut tile_err = None;
        for (ty0, ty1, tx0, tx1) in
            iter_stream_tiles(dy0, dy1, dx0, dx1, dqf.chunks, step_y, step_x)
        {
            let tile_plan = match plan_region_read(tile_spec, ty0, ty1, tx0, tx1, 1, tile_budget) {
                Ok(tp) => tp,
                Err(err) => {
                    tile_err = Some(err);
                    break;
                }
            };
            total_calls = total_calls.saturating_add(tile_plan.slice_calls());
            dqf.chunk_index
                .multi_call_walk_records(dqf_region_chunks, total_calls)
                .map_err(format_dqf_admission_refusal)?;
            max_peak =
                max_peak.max(retained_after_drop_bytes.saturating_add(tile_plan.peak_bytes()));
        }
        if let Some(err) = tile_err {
            last_err = err;
            continue;
        }
        if max_peak <= budget.max_peak_bytes {
            return Ok(DqfMaskPlan::Tiled {
                step_y,
                step_x,
                tile_budget,
                bitmask_bytes,
                peak_bytes: max_peak,
                retained_after_drop_bytes,
            });
        }
        last_err = format!(
            "GOES streamed DQF bitmask peak ({max_peak} bytes) exceeds safety limit ({} bytes)",
            budget.max_peak_bytes
        );
    }
    Err(format_dqf_admission_refusal(last_err))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StreamedCmiRenderPlan {
    pub(super) cmi_step_y: usize,
    pub(super) cmi_step_x: usize,
    pub(super) cmi_tile_budget: ReadBudget,
    pub(super) cmi_retained_index_bytes: usize,
    pub(super) dqf: DqfMaskPlan,
    pub(super) dqf_window: DqfReadWindow,
    pub(super) peak_bytes: usize,
}

impl StreamedCmiRenderPlan {
    pub(super) fn hdf5_cached_bytes(&self) -> usize {
        self.cmi_retained_index_bytes
            .saturating_add(self.dqf.hdf5_cached_bytes())
    }
}

fn streamed_lut_reserve_bytes(elem_size: usize, output_pixels_bytes: usize) -> usize {
    match elem_size {
        1 => 256 * 4,
        2 if output_pixels_bytes >= 65_536 * 4 => 65_536 * 4,
        2 if output_pixels_bytes >= 65_536 * 2 => 65_536 * 2,
        _ => 0,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan_streamed_cmi_render_with_full_specs(
    cmi_crop: RegionPlanSpec<'_>,
    cmi_full: RegionPlanSpec<'_>,
    dqf_crop: Option<RegionPlanSpec<'_>>,
    dqf_full: Option<RegionPlanSpec<'_>>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    output_pixels_bytes: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(SourceWindow, StreamedCmiRenderPlan), String> {
    let is_full = (y0, y1, x0, x1) == (0, ny, 0, nx);
    let cmi_primary = if is_full { cmi_full } else { cmi_crop };
    let dqf_primary = if is_full { dqf_full } else { dqf_crop };
    if cmi_primary.chunks.is_some()
        && cmi_primary.chunk_filter_scratch == ChunkFilterScratch::Unbounded
    {
        return Err("GOES chunk filter pipeline has unbounded decode scratch".into());
    }
    let Some(dqf_primary_spec) = dqf_primary.filter(|spec| spec.elem_size > 0) else {
        return Err("GOES streamed CMI+DQF fallback requires a DQF dataset".into());
    };
    checked_region_elems(y0, y1, x0, x1, cmi_primary.elem_size)?;
    checked_region_elems(y0, y1, x0, x1, dqf_primary_spec.elem_size)
        .map_err(format_dqf_admission_refusal)?;
    let lut_reserve = streamed_lut_reserve_bytes(cmi_primary.elem_size, output_pixels_bytes);
    let output_reserved = output_pixels_bytes.saturating_add(lut_reserve);
    let max_render_extra_workers = if output_pixels_bytes >= 65_536 * 2 {
        7_usize
    } else {
        0_usize
    };

    let try_window = |wy0: usize,
                      wy1: usize,
                      wx0: usize,
                      wx1: usize,
                      cmi_spec: RegionPlanSpec<'_>,
                      dqf_spec: Option<RegionPlanSpec<'_>>,
                      dqf_window: DqfReadWindow|
     -> Result<StreamedCmiRenderPlan, String> {
        if cmi_spec.chunks.is_some()
            && cmi_spec.chunk_filter_scratch == ChunkFilterScratch::Unbounded
        {
            return Err("GOES chunk filter pipeline has unbounded decode scratch".into());
        }
        let Some(dqf_spec) = dqf_spec else {
            return Err("GOES streamed CMI+DQF fallback requires a DQF dataset".into());
        };
        let (sub_ny, sub_nx, _, _) = checked_region_elems(wy0, wy1, wx0, wx1, cmi_spec.elem_size)?;
        let (dy0, dy1, dx0, dx1) = match dqf_window {
            DqfReadWindow::SameAsCmi => (wy0, wy1, wx0, wx1),
            DqfReadWindow::FullGrid => (0, ny, 0, nx),
        };
        let dqf_win_spec = RegionPlanSpec {
            is_full_dataset: (dy0, dy1, dx0, dx1) == (0, ny, 0, nx),
            ..dqf_spec
        };
        let dqf_mask = plan_dqf_bitmask(dqf_win_spec, dy0, dy1, dx0, dx1, io_workers, budget)?;
        let cmi_region_chunks = region_chunk_count(cmi_spec.chunks, wy0, wy1, wx0, wx1);
        let approx_cmi_headroom = budget.max_peak_bytes.saturating_sub(
            dqf_mask
                .retained_after_drop_bytes()
                .saturating_add(output_reserved),
        );
        let candidates = stream_step_candidates(
            cmi_spec.chunks,
            sub_ny,
            sub_nx,
            cmi_spec.elem_size,
            approx_cmi_headroom,
        );
        let mut last_err = String::new();
        for (idx, (cmi_step_y, cmi_step_x)) in candidates.into_iter().enumerate() {
            if candidates[..idx].contains(&(cmi_step_y, cmi_step_x)) {
                continue;
            }
            let tile_grid =
                StreamTileGrid::new(wy0, wy1, wx0, wx1, cmi_spec.chunks, cmi_step_y, cmi_step_x);
            let num_tiles = tile_grid.num_tiles();
            cmi_spec
                .chunk_index
                .multi_call_walk_records(cmi_region_chunks, num_tiles)?;
            let rects_retained_bytes =
                num_tiles.saturating_mul(std::mem::size_of::<StreamTileDestRect>());
            let rects_prepass_extra = max_render_extra_workers.saturating_mul(rects_retained_bytes);
            let cmi_retained_index_bytes = tiled_stream_retained_index_bytes(
                cmi_spec, wy0, wy1, wx0, wx1, cmi_step_y, cmi_step_x,
            );
            let base_retained = dqf_mask
                .retained_after_drop_bytes()
                .saturating_add(output_reserved)
                .saturating_add(cmi_retained_index_bytes)
                .saturating_add(rects_retained_bytes);
            if base_retained >= budget.max_peak_bytes {
                last_err = format!(
                    "GOES streamed CMI+DQF retained buffers ({base_retained} bytes) exceed safety limit ({} bytes)",
                    budget.max_peak_bytes
                );
                continue;
            }
            let prepass_peak = base_retained.saturating_add(rects_prepass_extra);
            if prepass_peak > budget.max_peak_bytes {
                last_err = format!(
                    "GOES streamed CMI+DQF prepass peak ({prepass_peak} bytes) exceeds safety limit ({} bytes)",
                    budget.max_peak_bytes
                );
                continue;
            }
            let cmi_tile_budget = budget_after_retained(budget, base_retained);
            let tile_spec = RegionPlanSpec {
                is_full_dataset: false,
                ..cmi_spec
            };
            let mut max_peak = dqf_mask.peak_bytes().max(prepass_peak);
            let mut total_cmi_calls = 0_usize;
            let mut tile_err = None;
            for (ty0, ty1, tx0, tx1) in
                iter_stream_tiles(wy0, wy1, wx0, wx1, cmi_spec.chunks, cmi_step_y, cmi_step_x)
            {
                let tp = match plan_region_read(tile_spec, ty0, ty1, tx0, tx1, 1, cmi_tile_budget) {
                    Ok(tp) => tp,
                    Err(err) => {
                        tile_err = Some(err);
                        break;
                    }
                };
                total_cmi_calls = total_cmi_calls.saturating_add(tp.slice_calls());
                cmi_spec
                    .chunk_index
                    .multi_call_walk_records(cmi_region_chunks, total_cmi_calls)?;
                max_peak = max_peak.max(base_retained.saturating_add(tp.peak_bytes()));
            }
            if let Some(err) = tile_err {
                last_err = err;
                continue;
            }
            if max_peak <= budget.max_peak_bytes {
                return Ok(StreamedCmiRenderPlan {
                    cmi_step_y,
                    cmi_step_x,
                    cmi_tile_budget,
                    cmi_retained_index_bytes,
                    dqf: dqf_mask,
                    dqf_window,
                    peak_bytes: max_peak,
                });
            }
            last_err = format!(
                "GOES streamed CMI+DQF peak ({max_peak} bytes) exceeds safety limit ({} bytes)",
                budget.max_peak_bytes
            );
        }
        Err(last_err)
    };

    let primary_err = match try_window(
        y0,
        y1,
        x0,
        x1,
        cmi_primary,
        Some(dqf_primary_spec),
        DqfReadWindow::SameAsCmi,
    ) {
        Ok(plan) => return Ok(((y0, y1, x0, x1), plan)),
        Err(err) => err,
    };
    if !is_full {
        if let Ok(plan) = try_window(y0, y1, x0, x1, cmi_crop, dqf_full, DqfReadWindow::FullGrid) {
            return Ok(((y0, y1, x0, x1), plan));
        }
        if let Ok(plan) = try_window(0, ny, 0, nx, cmi_full, dqf_full, DqfReadWindow::SameAsCmi) {
            return Ok(((0, ny, 0, nx), plan));
        }
    }
    if primary_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX) {
        return Err(primary_err);
    }
    Err(format!(
        "GOES CMI + DQF combined peak memory exceeds safety limit ({} bytes)",
        budget.max_peak_bytes
    ))
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_streamed_cmi_render(
    cmi: RegionPlanSpec<'_>,
    dqf: Option<RegionPlanSpec<'_>>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    output_pixels_bytes: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(SourceWindow, StreamedCmiRenderPlan), String> {
    let cmi_full = RegionPlanSpec {
        is_full_dataset: true,
        ..cmi
    };
    let dqf_full = dqf.map(|spec| RegionPlanSpec {
        is_full_dataset: true,
        ..spec
    });
    plan_streamed_cmi_render_with_full_specs(
        cmi,
        cmi_full,
        dqf,
        dqf_full,
        ny,
        nx,
        y0,
        y1,
        x0,
        x1,
        output_pixels_bytes,
        io_workers,
        budget,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan_cmi_dqf_reads(
    cmi: RegionPlanSpec<'_>,
    dqf: Option<RegionPlanSpec<'_>>,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<PairReadSchedule, String> {
    let (_, _, _, cmi_dest_bytes) = checked_region_elems(y0, y1, x0, x1, cmi.elem_size)?;
    let Some(dqf) = dqf.filter(|spec| spec.elem_size > 0) else {
        let cmi_plan = plan_region_read(cmi, y0, y1, x0, x1, io_workers, budget)?;
        return Ok(PairReadSchedule::CmiOnly(cmi_plan));
    };
    let (_, _, _, dqf_dest_bytes) = checked_region_elems(y0, y1, x0, x1, dqf.elem_size)
        .map_err(format_dqf_admission_refusal)?;
    if cmi.chunks.is_some() && cmi.chunk_filter_scratch == ChunkFilterScratch::Unbounded {
        return Err("GOES chunk filter pipeline has unbounded decode scratch".into());
    }
    if dqf.chunks.is_some() && dqf.chunk_filter_scratch == ChunkFilterScratch::Unbounded {
        return Err(format_dqf_admission_refusal(
            "chunk filter pipeline has unbounded or unverified decode scratch",
        ));
    }

    let cmi_region_chunks = region_chunk_count(cmi.chunks, y0, y1, x0, x1);
    let dqf_region_chunks = region_chunk_count(dqf.chunks, y0, y1, x0, x1);
    let pair_walks_fit = |cmi_plan: &ReadPlan, dqf_plan: &ReadPlan| -> bool {
        cmi.chunk_index
            .multi_call_walk_records(cmi_region_chunks, cmi_plan.slice_calls())
            .is_ok()
            && dqf
                .chunk_index
                .multi_call_walk_records(dqf_region_chunks, dqf_plan.slice_calls())
                .is_ok()
    };

    let allow_concurrent = io_workers >= 2
        && cmi.chunk_filter_scratch != ChunkFilterScratch::Unbounded
        && dqf.chunk_filter_scratch != ChunkFilterScratch::Unbounded
        && cmi.chunk_index.allow_parallel(cmi.chunks)
        && dqf.chunk_index.allow_parallel(dqf.chunks);
    let concurrent_limit = budget.parallel_total_bytes.min(budget.max_peak_bytes);
    let combined_dest = cmi_dest_bytes.saturating_add(dqf_dest_bytes);
    if allow_concurrent && combined_dest < concurrent_limit {
        let combined_scratch = concurrent_limit
            .saturating_sub(combined_dest)
            .min(budget.parallel_scratch_bytes);
        let cmi_chunked = cmi.chunks.is_some_and(|c| c.len() == 2);
        let dqf_chunked = dqf.chunks.is_some_and(|c| c.len() == 2);

        let concurrent_plans: Option<(ReadPlan, ReadPlan)> = match (cmi_chunked, dqf_chunked) {
            (true, true) => {
                let cmi_w = (io_workers * 3 / 4).max(1);
                let dqf_w = (io_workers - cmi_w).max(1);
                let cmi_scratch = combined_scratch * 3 / 4;
                let dqf_scratch = combined_scratch - cmi_scratch;
                let cmi_b = cmi_dest_bytes.saturating_add(cmi_scratch);
                let dqf_b = dqf_dest_bytes.saturating_add(dqf_scratch);
                let cmi_budget = ReadBudget {
                    parallel_total_bytes: cmi_b,
                    parallel_scratch_bytes: cmi_scratch,
                    serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(cmi_b),
                    max_peak_bytes: cmi_b,
                };
                let dqf_budget = ReadBudget {
                    parallel_total_bytes: dqf_b,
                    parallel_scratch_bytes: dqf_scratch,
                    serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(dqf_b),
                    max_peak_bytes: dqf_b,
                };
                plan_region_read(cmi, y0, y1, x0, x1, cmi_w, cmi_budget)
                    .ok()
                    .zip(plan_region_read(dqf, y0, y1, x0, x1, dqf_w, dqf_budget).ok())
            }
            (true, false) => {
                let dqf_max = dqf_dest_bytes.saturating_add(combined_scratch);
                let dqf_budget = ReadBudget {
                    parallel_total_bytes: 0,
                    parallel_scratch_bytes: combined_scratch,
                    serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(dqf_max),
                    max_peak_bytes: dqf_max,
                };
                plan_region_read(dqf, y0, y1, x0, x1, 1, dqf_budget)
                    .ok()
                    .and_then(|dqf_plan| {
                        let dqf_used_scratch = dqf_plan.peak_bytes().saturating_sub(dqf_dest_bytes);
                        let cmi_scratch = combined_scratch.saturating_sub(dqf_used_scratch);
                        let cmi_b = cmi_dest_bytes.saturating_add(cmi_scratch);
                        let cmi_budget = ReadBudget {
                            parallel_total_bytes: cmi_b,
                            parallel_scratch_bytes: cmi_scratch,
                            serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(cmi_b),
                            max_peak_bytes: cmi_b,
                        };
                        plan_region_read(
                            cmi,
                            y0,
                            y1,
                            x0,
                            x1,
                            io_workers.saturating_sub(1).max(1),
                            cmi_budget,
                        )
                        .ok()
                        .map(|cmi_plan| (cmi_plan, dqf_plan))
                    })
            }
            (false, true) => {
                let cmi_max = cmi_dest_bytes.saturating_add(combined_scratch);
                let cmi_budget = ReadBudget {
                    parallel_total_bytes: 0,
                    parallel_scratch_bytes: combined_scratch,
                    serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(cmi_max),
                    max_peak_bytes: cmi_max,
                };
                plan_region_read(cmi, y0, y1, x0, x1, 1, cmi_budget)
                    .ok()
                    .and_then(|cmi_plan| {
                        let cmi_used_scratch = cmi_plan.peak_bytes().saturating_sub(cmi_dest_bytes);
                        let dqf_scratch = combined_scratch.saturating_sub(cmi_used_scratch);
                        let dqf_b = dqf_dest_bytes.saturating_add(dqf_scratch);
                        let dqf_budget = ReadBudget {
                            parallel_total_bytes: dqf_b,
                            parallel_scratch_bytes: dqf_scratch,
                            serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(dqf_b),
                            max_peak_bytes: dqf_b,
                        };
                        plan_region_read(
                            dqf,
                            y0,
                            y1,
                            x0,
                            x1,
                            io_workers.saturating_sub(1).max(1),
                            dqf_budget,
                        )
                        .ok()
                        .map(|dqf_plan| (cmi_plan, dqf_plan))
                    })
            }
            (false, false) => {
                let cmi_max = cmi_dest_bytes.saturating_add(combined_scratch);
                let cmi_budget = ReadBudget {
                    parallel_total_bytes: 0,
                    parallel_scratch_bytes: combined_scratch,
                    serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(cmi_max),
                    max_peak_bytes: cmi_max,
                };
                plan_region_read(cmi, y0, y1, x0, x1, 1, cmi_budget)
                    .ok()
                    .and_then(|cmi_plan| {
                        let cmi_used_scratch = cmi_plan.peak_bytes().saturating_sub(cmi_dest_bytes);
                        let dqf_scratch = combined_scratch.saturating_sub(cmi_used_scratch);
                        let dqf_b = dqf_dest_bytes.saturating_add(dqf_scratch);
                        let dqf_budget = ReadBudget {
                            parallel_total_bytes: 0,
                            parallel_scratch_bytes: dqf_scratch,
                            serial_slice_peak_bytes: budget.serial_slice_peak_bytes.min(dqf_b),
                            max_peak_bytes: dqf_b,
                        };
                        plan_region_read(dqf, y0, y1, x0, x1, 1, dqf_budget)
                            .ok()
                            .map(|dqf_plan| (cmi_plan, dqf_plan))
                    })
            }
        };

        if let Some((cmi_plan, dqf_plan)) = concurrent_plans {
            let total_peak = cmi_plan.peak_bytes().saturating_add(dqf_plan.peak_bytes());
            let total_scratch = cmi_plan
                .peak_bytes()
                .saturating_sub(cmi_dest_bytes)
                .saturating_add(dqf_plan.peak_bytes().saturating_sub(dqf_dest_bytes));
            if total_peak <= concurrent_limit
                && total_scratch <= budget.parallel_scratch_bytes
                && pair_walks_fit(&cmi_plan, &dqf_plan)
            {
                return Ok(PairReadSchedule::Concurrent {
                    cmi: cmi_plan,
                    dqf: dqf_plan,
                });
            }
        }
    }

    // Charge retained CMI (including retained HDF5 index cache entries) against every admission
    // ceiling — including `max_peak_bytes` — when scheduling the sequential second read.
    let cmi_plan = plan_region_read(cmi, y0, y1, x0, x1, io_workers, budget)?;
    let cmi_retained = cmi_plan.retained_bytes(cmi_dest_bytes);
    let dqf_budget = budget_after_retained(budget, cmi_retained);
    if let Ok(dqf_plan) = plan_region_read(dqf, y0, y1, x0, x1, io_workers, dqf_budget) {
        if pair_walks_fit(&cmi_plan, &dqf_plan) {
            return Ok(PairReadSchedule::Sequential {
                cmi: cmi_plan,
                dqf: dqf_plan,
                dqf_first: false,
                dqf_window: DqfReadWindow::SameAsCmi,
            });
        }
    }

    // If CMI-first left too little headroom for DQF's transient scratch (e.g. large DQF chunks
    // or byte-order conversion), try reading DQF first and charging retained DQF against CMI.
    let dqf_alone_err = match plan_region_read(dqf, y0, y1, x0, x1, io_workers, budget) {
        Ok(dqf_plan) => {
            let dqf_retained = dqf_plan.retained_bytes(dqf_dest_bytes);
            let cmi_budget = budget_after_retained(budget, dqf_retained);
            if let Ok(cmi_after_dqf) = plan_region_read(cmi, y0, y1, x0, x1, io_workers, cmi_budget)
            {
                if pair_walks_fit(&cmi_after_dqf, &dqf_plan) {
                    return Ok(PairReadSchedule::Sequential {
                        cmi: cmi_after_dqf,
                        dqf: dqf_plan,
                        dqf_first: true,
                        dqf_window: DqfReadWindow::SameAsCmi,
                    });
                }
            }
            None
        }
        Err(err) => Some(err),
    };

    // Never silently drop a readable in-budget quality mask; `cmi_plan` above already proved CMI
    // alone fits `budget`, so report an explicit DQF quality-mask admission refusal.
    if let Some(dqf_err) = dqf_alone_err {
        return Err(format_dqf_admission_refusal(dqf_err));
    }
    Err(format_dqf_admission_refusal(format!(
        "CMI + DQF combined peak memory exceeds safety limit ({} bytes)",
        budget.max_peak_bytes
    )))
}

fn try_plan_compact_dqf_pair(
    cmi: RegionPlanSpec<'_>,
    dqf: RegionPlanSpec<'_>,
    cmi_win: SourceWindow,
    dqf_win: SourceWindow,
    dqf_window: DqfReadWindow,
    io_workers: usize,
    budget: ReadBudget,
) -> Option<PairReadSchedule> {
    let (cy0, cy1, cx0, cx1) = cmi_win;
    let (dy0, dy1, dx0, dx1) = dqf_win;
    let dqf_mask = plan_dqf_bitmask(dqf, dy0, dy1, dx0, dx1, io_workers, budget).ok()?;
    let cmi_budget = budget_after_retained(budget, dqf_mask.retained_after_drop_bytes());
    let cmi_plan = plan_region_read(cmi, cy0, cy1, cx0, cx1, io_workers, cmi_budget).ok()?;
    let cmi_rc = region_chunk_count(cmi.chunks, cy0, cy1, cx0, cx1);
    cmi.chunk_index
        .multi_call_walk_records(cmi_rc, cmi_plan.slice_calls())
        .ok()?;
    Some(PairReadSchedule::CompactDqf {
        cmi: cmi_plan,
        dqf: dqf_mask,
        dqf_window,
    })
}

/// Plan a CMI/DQF read for `(y0, y1, x0, x1)` within a `(ny, nx)` grid using separate crop and
/// full-grid active filter specs, falling back on pair or crop budget refusal to:
/// 1. Cropped CMI + bounded full-grid DQF (preserving the source quality mask via `RawFull`),
/// 2. A separately admitted full-window `(0, ny, 0, nx)` schedule when the full grid fits the
///    decode budget without silently discarding an in-budget DQF mask,
/// 3. A compact 1-bit-per-cell `DqfBitmask` schedule (`CompactDqf`) that consumes and drops the
///    `DQF` grid before reading `CMI` so two large grids (such as two 128 MiB full-sector grids)
///    can be rendered together within the 192 MiB peak ceiling.
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_cmi_dqf_for_window_with_full_specs(
    cmi_crop: RegionPlanSpec<'_>,
    cmi_full_base: RegionPlanSpec<'_>,
    dqf_crop: Option<RegionPlanSpec<'_>>,
    dqf_full_base: Option<RegionPlanSpec<'_>>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(SourceWindow, PairReadSchedule), String> {
    let is_full = (y0, y1, x0, x1) == (0, ny, 0, nx);
    let cmi_full = RegionPlanSpec {
        is_full_dataset: true,
        ..cmi_full_base
    };
    let dqf_full = dqf_full_base.map(|spec| RegionPlanSpec {
        is_full_dataset: true,
        ..spec
    });
    let cmi_win = if is_full {
        cmi_full
    } else {
        RegionPlanSpec {
            is_full_dataset: false,
            ..cmi_crop
        }
    };
    let dqf_win = if is_full {
        dqf_full
    } else {
        dqf_crop.map(|spec| RegionPlanSpec {
            is_full_dataset: false,
            ..spec
        })
    };
    let crop_err = match plan_cmi_dqf_reads(cmi_win, dqf_win, y0, y1, x0, x1, io_workers, budget) {
        Ok(schedule) => return Ok(((y0, y1, x0, x1), schedule)),
        Err(err) => err,
    };

    let crop_has_readable_dqf = dqf_win.is_some_and(|spec| spec.elem_size > 0);

    if !is_full {
        // Fallback 1: cropped CMI paired with a bounded full-grid DQF read (unlocking `RawFull`
        // when large DQF chunks prevented regional streaming).
        if let Some(dqf_full_spec) = dqf_full {
            if let (Ok((_, _, _, cmi_crop_dest)), Ok((_, _, _, dqf_full_dest))) = (
                checked_region_elems(y0, y1, x0, x1, cmi_win.elem_size),
                checked_region_elems(0, ny, 0, nx, dqf_full_spec.elem_size),
            ) {
                let cmi_rc = region_chunk_count(cmi_win.chunks, y0, y1, x0, x1);
                let dqf_full_rc = region_chunk_count(dqf_full_spec.chunks, 0, ny, 0, nx);
                let full_dqf_walks_fit = |cp: &ReadPlan, dp: &ReadPlan| -> bool {
                    let Ok(cw) = cmi_win
                        .chunk_index
                        .multi_call_walk_records(cmi_rc, cp.slice_calls())
                    else {
                        return false;
                    };
                    let Ok(dw) = dqf_full_spec
                        .chunk_index
                        .multi_call_walk_records(dqf_full_rc, dp.slice_calls())
                    else {
                        return false;
                    };
                    cw.saturating_add(dw) <= MAX_FULL_INDEX_WALK_RECORDS
                };
                if let Ok(cmi_plan) = plan_region_read(cmi_win, y0, y1, x0, x1, io_workers, budget)
                {
                    let dqf_budget =
                        budget_after_retained(budget, cmi_plan.retained_bytes(cmi_crop_dest));
                    if let Ok(dqf_plan) =
                        plan_region_read(dqf_full_spec, 0, ny, 0, nx, io_workers, dqf_budget)
                    {
                        if full_dqf_walks_fit(&cmi_plan, &dqf_plan) {
                            return Ok((
                                (y0, y1, x0, x1),
                                PairReadSchedule::Sequential {
                                    cmi: cmi_plan,
                                    dqf: dqf_plan,
                                    dqf_first: false,
                                    dqf_window: DqfReadWindow::FullGrid,
                                },
                            ));
                        }
                    }
                }
                if let Ok(dqf_plan) =
                    plan_region_read(dqf_full_spec, 0, ny, 0, nx, io_workers, budget)
                {
                    let cmi_budget =
                        budget_after_retained(budget, dqf_plan.retained_bytes(dqf_full_dest));
                    if let Ok(cmi_plan) =
                        plan_region_read(cmi_win, y0, y1, x0, x1, io_workers, cmi_budget)
                    {
                        if full_dqf_walks_fit(&cmi_plan, &dqf_plan) {
                            return Ok((
                                (y0, y1, x0, x1),
                                PairReadSchedule::Sequential {
                                    cmi: cmi_plan,
                                    dqf: dqf_plan,
                                    dqf_first: true,
                                    dqf_window: DqfReadWindow::FullGrid,
                                },
                            ));
                        }
                    }
                }
            }
        }

        // Fallback 2: retry the full window `(0, ny, 0, nx)` when the full grid fits via `RawFull`
        // (never accepting an unmasked full plan when the crop itself had a readable DQF mask).
        if let Ok(full_schedule) =
            plan_cmi_dqf_reads(cmi_full, dqf_full, 0, ny, 0, nx, io_workers, budget)
        {
            let allow_unmasked_full = !crop_has_readable_dqf;
            if allow_unmasked_full || !matches!(full_schedule, PairReadSchedule::CmiOnly(_)) {
                return Ok(((0, ny, 0, nx), full_schedule));
            }
        }
    }

    // Fallback 3: consume DQF into a 1-bit-per-cell `DqfBitmask` and release the DQF grid buffer
    // before reading CMI so two large datasets need not stay resident together.
    if crop_has_readable_dqf {
        let dqf_win_spec = dqf_win.expect("dqf present when crop_has_readable_dqf");
        if let Some(compact) = try_plan_compact_dqf_pair(
            cmi_win,
            dqf_win_spec,
            (y0, y1, x0, x1),
            (y0, y1, x0, x1),
            DqfReadWindow::SameAsCmi,
            io_workers,
            budget,
        ) {
            return Ok(((y0, y1, x0, x1), compact));
        }
        if !is_full {
            if let Some(dqf_full_spec) = dqf_full {
                if let Some(compact_full_dqf) = try_plan_compact_dqf_pair(
                    cmi_win,
                    dqf_full_spec,
                    (y0, y1, x0, x1),
                    (0, ny, 0, nx),
                    DqfReadWindow::FullGrid,
                    io_workers,
                    budget,
                ) {
                    return Ok(((y0, y1, x0, x1), compact_full_dqf));
                }
                if let Some(compact_full_both) = try_plan_compact_dqf_pair(
                    cmi_full,
                    dqf_full_spec,
                    (0, ny, 0, nx),
                    (0, ny, 0, nx),
                    DqfReadWindow::SameAsCmi,
                    io_workers,
                    budget,
                ) {
                    return Ok(((0, ny, 0, nx), compact_full_both));
                }
            }
        }
    }

    Err(crop_err)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_cmi_dqf_for_window(
    cmi: RegionPlanSpec<'_>,
    dqf: Option<RegionPlanSpec<'_>>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(SourceWindow, PairReadSchedule), String> {
    plan_cmi_dqf_for_window_with_full_specs(
        cmi, cmi, dqf, dqf, ny, nx, y0, y1, x0, x1, io_workers, budget,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan_goes_render_window_with_full_specs(
    cmi_crop: RegionPlanSpec<'_>,
    cmi_full: RegionPlanSpec<'_>,
    dqf_crop: Option<RegionPlanSpec<'_>>,
    dqf_full: Option<RegionPlanSpec<'_>>,
    cmi_is_contiguous: bool,
    ny: usize,
    nx: usize,
    crop_y0: usize,
    crop_y1: usize,
    crop_x0: usize,
    crop_x1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(SourceWindow, PairReadSchedule), String> {
    if (crop_y0, crop_y1, crop_x0, crop_x1) != (0, ny, 0, nx)
        && should_expand_contiguous_crop(
            cmi_is_contiguous,
            cmi_crop.elem_size,
            dqf_crop.map(|spec| spec.elem_size),
            ny,
            nx,
            crop_y0,
            crop_y1,
            crop_x0,
            crop_x1,
        )
    {
        let crop_has_readable_dqf = dqf_crop.is_some_and(|spec| spec.elem_size > 0);
        if let Ok((full_win, full_sched)) = plan_cmi_dqf_for_window_with_full_specs(
            cmi_full, cmi_full, dqf_full, dqf_full, ny, nx, 0, ny, 0, nx, io_workers, budget,
        ) {
            let allow_unmasked_full = !crop_has_readable_dqf;
            if allow_unmasked_full || !matches!(full_sched, PairReadSchedule::CmiOnly(_)) {
                return Ok((full_win, full_sched));
            }
        }
    }
    plan_cmi_dqf_for_window_with_full_specs(
        cmi_crop, cmi_full, dqf_crop, dqf_full, ny, nx, crop_y0, crop_y1, crop_x0, crop_x1,
        io_workers, budget,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_goes_render_window(
    cmi: RegionPlanSpec<'_>,
    dqf: Option<RegionPlanSpec<'_>>,
    cmi_is_contiguous: bool,
    ny: usize,
    nx: usize,
    crop_y0: usize,
    crop_y1: usize,
    crop_x0: usize,
    crop_x1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(SourceWindow, PairReadSchedule), String> {
    plan_goes_render_window_with_full_specs(
        cmi,
        cmi,
        dqf,
        dqf,
        cmi_is_contiguous,
        ny,
        nx,
        crop_y0,
        crop_y1,
        crop_x0,
        crop_x1,
        io_workers,
        budget,
    )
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

pub(super) fn execute_read_plan<T, F>(
    plan: &ReadPlan,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    read_slice: F,
) -> Result<Vec<T>, String>
where
    T: Default + Copy + Send + Sync,
    F: Fn(usize, usize, usize, usize) -> Result<Vec<T>, String> + Sync,
{
    let sub_nx = x1 - x0;
    match *plan {
        ReadPlan::Serial { .. } | ReadPlan::RawFull { .. } => read_slice(y0, y1, x0, x1),
        ReadPlan::Bands {
            total_elems,
            cy,
            cr0,
            cr1,
            bands_count,
            cr_per_band,
            max_cr_per_call,
            ..
        } => {
            let failed = AtomicBool::new(false);
            let read_ref = &read_slice;
            let failed_ref = &failed;
            let run_band = move |b_cr0: usize, b_cr1: usize, band_r0: usize, dst: &mut [T]| {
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
            };

            let mut out = try_alloc_vec::<T>(total_elems)?;
            if bands_count <= 1 {
                run_band(cr0, cr1, y0, &mut out)?;
                return Ok(out);
            }

            let mut bands = Vec::with_capacity(bands_count);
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
            if bands.len() <= 1 {
                run_band(cr0, cr1, y0, &mut out)?;
                return Ok(out);
            }

            let mut slices: Vec<(usize, usize, usize, &mut [T])> = Vec::with_capacity(bands.len());
            let mut rest = out.as_mut_slice();
            for (b_cr0, b_cr1, r0, r1) in bands {
                let len = (r1 - r0) * sub_nx;
                let (head, tail) = rest.split_at_mut(len);
                slices.push((b_cr0, b_cr1, r0, head));
                rest = tail;
            }
            // Reverse so `pop()` visits bands in ascending row order when draining sequentially.
            slices.reverse();
            let extra_workers = slices.len() - 1;
            let queue = Mutex::new(slices);
            let queue_ref = &queue;
            let run_worker = move || -> Result<(), String> {
                loop {
                    if failed_ref.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let next = queue_ref.lock().unwrap_or_else(|e| e.into_inner()).pop();
                    let Some((b_cr0, b_cr1, band_r0, dst)) = next else {
                        break;
                    };
                    run_band(b_cr0, b_cr1, band_r0, dst)?;
                }
                Ok(())
            };

            // If worker spawning fails, keep the already-budgeted bands and drain the remaining
            // queue sequentially on the calling thread instead of issuing a whole-window read.
            let results = std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(extra_workers);
                for _ in 0..extra_workers {
                    match spawn_scoped_worker(scope, run_worker) {
                        Ok(handle) => handles.push(handle),
                        Err(_) => break,
                    }
                }
                let mut results = Vec::with_capacity(handles.len() + 1);
                results.push(run_worker());
                for h in handles {
                    let res = h
                        .join()
                        .unwrap_or_else(|_| Err("hdf5 band worker panicked".to_owned()));
                    results.push(res);
                }
                results
            });
            for res in results {
                res?;
            }
            Ok(out)
        }
        ReadPlan::Tiles {
            total_elems,
            cy,
            cx,
            cr0,
            cc0,
            cc1,
            active_workers,
            cc_per_group,
            num_col_groups,
            total_items,
            ..
        } => {
            let tile_bounds = move |idx: usize| {
                let cr = cr0 + idx / num_col_groups;
                let cg = idx % num_col_groups;
                let g_cc0 = cc0 + cg * cc_per_group;
                let g_cc1 = g_cc0.saturating_add(cc_per_group - 1).min(cc1);
                let r0 = cr.saturating_mul(cy).max(y0);
                let r1 = cr.saturating_add(1).saturating_mul(cy).min(y1);
                let c0 = g_cc0.saturating_mul(cx).max(x0);
                let c1 = g_cc1.saturating_add(1).saturating_mul(cx).min(x1);
                (r0, r1, c0, c1)
            };
            let copy_tile =
                move |dst: &mut [T], data: &[T], r0: usize, r1: usize, c0: usize, c1: usize| {
                    let tile_w = c1 - c0;
                    for r in 0..(r1 - r0) {
                        let dst_start = (r0 - y0 + r) * sub_nx + (c0 - x0);
                        let src_start = r * tile_w;
                        dst[dst_start..dst_start + tile_w]
                            .copy_from_slice(&data[src_start..src_start + tile_w]);
                    }
                };
            if active_workers <= 1 {
                let mut out = try_alloc_vec::<T>(total_elems)?;
                for idx in 0..total_items {
                    let (r0, r1, c0, c1) = tile_bounds(idx);
                    let data = read_slice(r0, r1, c0, c1)?;
                    copy_tile(&mut out, &data, r0, r1, c0, c1);
                }
                return Ok(out);
            }
            let out = Mutex::new(try_alloc_vec::<T>(total_elems)?);
            let next_item = AtomicUsize::new(0);
            let failed = AtomicBool::new(false);
            let out_ref = &out;
            let next_ref = &next_item;
            let failed_ref = &failed;
            let read_ref = &read_slice;
            let run_worker = move || -> Result<(), String> {
                loop {
                    if failed_ref.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= total_items {
                        break;
                    }
                    let (r0, r1, c0, c1) = tile_bounds(idx);
                    let data = match read_ref(r0, r1, c0, c1) {
                        Ok(data) => data,
                        Err(err) => {
                            failed_ref.store(true, Ordering::Relaxed);
                            return Err(err);
                        }
                    };
                    let mut dst = out_ref.lock().unwrap_or_else(|e| e.into_inner());
                    copy_tile(&mut dst, &data, r0, r1, c0, c1);
                }
                Ok(())
            };

            // On spawn failure, cooperatively drain the remaining already-budgeted tiles on the
            // calling thread (plus any spawned workers) instead of issuing a whole-window read.
            let results = std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(active_workers - 1);
                for _ in 1..active_workers {
                    match spawn_scoped_worker(scope, run_worker) {
                        Ok(handle) => handles.push(handle),
                        Err(_) => break,
                    }
                }
                let mut results = Vec::with_capacity(handles.len() + 1);
                results.push(run_worker());
                for h in handles {
                    let res = h
                        .join()
                        .unwrap_or_else(|_| Err("hdf5 tile worker panicked".to_owned()));
                    results.push(res);
                }
                results
            });
            for res in results {
                res?;
            }
            Ok(out.into_inner().unwrap_or_else(|e| e.into_inner()))
        }
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn read_typed_region_with<T, F>(
    chunks: Option<&[u32]>,
    full_walk_chunks: Option<usize>,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    workers: usize,
    budget: ReadBudget,
    read_slice: F,
) -> Result<Vec<T>, String>
where
    T: Default + Copy + Send + Sync,
    F: Fn(usize, usize, usize, usize) -> Result<Vec<T>, String> + Sync,
{
    let plan = plan_region_read(
        RegionPlanSpec {
            chunks,
            chunk_index: full_walk_chunks.map_or(
                ChunkIndexProfile::SyntheticNoIndex,
                ChunkIndexProfile::full_walk,
            ),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: std::mem::size_of::<T>(),
            is_full_dataset: false,
        },
        y0,
        y1,
        x0,
        x1,
        workers,
        budget,
    )?;
    execute_read_plan(&plan, y0, y1, x0, x1, read_slice)
}

pub(super) fn try_alloc_output_bytes(len: usize) -> Result<Vec<u8>, String> {
    try_alloc_vec::<u8>(len)
}

fn read_typed_region_with_plan<T: H5Type + Default + Copy + Send + Sync>(
    dataset: &hdf5_reader::Dataset,
    plan: &ReadPlan,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> Result<Vec<T>, String> {
    execute_read_plan(plan, y0, y1, x0, x1, |r0, r1, c0, c1| {
        read_slice_2d::<T>(dataset, r0, r1, c0, c1)
    })
}

pub(super) fn read_grid_samples_with_plan(
    dataset: &hdf5_reader::Dataset,
    plan: &ReadPlan,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    default_fill: Option<f64>,
) -> Result<GridSamples, String> {
    if let ReadPlan::RawFull { total_elems, .. } = *plan {
        let samples = read_samples(dataset, total_elems, default_fill)?;
        return Ok(GridSamples {
            data: TypedData::Raw {
                bytes: samples.raw,
                kind: samples.kind,
            },
            unsigned_attr: false,
            fill: samples.fill,
            scale: samples.scale,
            offset: samples.offset,
        });
    }
    let meta = read_sample_meta(dataset, default_fill);
    let data =
        match *dataset.dtype() {
            Datatype::FixedPoint {
                size: 1,
                signed: false,
                ..
            } => TypedData::U8(read_typed_region_with_plan::<u8>(
                dataset, plan, y0, y1, x0, x1,
            )?),
            Datatype::FixedPoint {
                size: 1,
                signed: true,
                ..
            } => TypedData::I8(read_typed_region_with_plan::<i8>(
                dataset, plan, y0, y1, x0, x1,
            )?),
            Datatype::FixedPoint {
                size: 2,
                signed: false,
                ..
            } => TypedData::U16(read_typed_region_with_plan::<u16>(
                dataset, plan, y0, y1, x0, x1,
            )?),
            Datatype::FixedPoint {
                size: 2,
                signed: true,
                ..
            } => TypedData::I16(read_typed_region_with_plan::<i16>(
                dataset, plan, y0, y1, x0, x1,
            )?),
            Datatype::FloatingPoint { size: 4, .. } => TypedData::F32(
                read_typed_region_with_plan::<f32>(dataset, plan, y0, y1, x0, x1)?,
            ),
            Datatype::FloatingPoint { size: 8, .. } => TypedData::F64(
                read_typed_region_with_plan::<f64>(dataset, plan, y0, y1, x0, x1)?,
            ),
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

pub(super) fn read_dqf_bitmask(
    dqf_ds: &hdf5_reader::Dataset,
    dqf_spec: RegionPlanSpec<'_>,
    dy0: usize,
    dy1: usize,
    dx0: usize,
    dx1: usize,
    mask_plan: &DqfMaskPlan,
) -> Result<DqfBitmask, String> {
    let (d_ny, d_nx, total_elems, _) = checked_region_elems(dy0, dy1, dx0, dx1, dqf_spec.elem_size)
        .map_err(format_dqf_admission_refusal)?;
    let mut mask = DqfBitmask::try_new_zeroed(total_elems).map_err(format_dqf_admission_refusal)?;
    match mask_plan {
        DqfMaskPlan::Whole { plan, .. } => {
            let samples =
                read_grid_samples_with_plan(dqf_ds, plan, dy0, dy1, dx0, dx1, Some(255.0))?;
            samples.populate_dqf_bitmask_tile(d_ny, d_nx, 0, 0, d_nx, &mut mask);
        }
        DqfMaskPlan::Tiled {
            step_y,
            step_x,
            tile_budget,
            ..
        } => {
            let tile_spec = RegionPlanSpec {
                is_full_dataset: false,
                ..dqf_spec
            };
            for (ty0, ty1, tx0, tx1) in
                iter_stream_tiles(dy0, dy1, dx0, dx1, dqf_spec.chunks, *step_y, *step_x)
            {
                let tp = plan_region_read(tile_spec, ty0, ty1, tx0, tx1, 1, *tile_budget)?;
                let tile =
                    read_grid_samples_with_plan(dqf_ds, &tp, ty0, ty1, tx0, tx1, Some(255.0))?;
                tile.populate_dqf_bitmask_tile(
                    ty1 - ty0,
                    tx1 - tx0,
                    ty0 - dy0,
                    tx0 - dx0,
                    d_nx,
                    &mut mask,
                );
            }
        }
    }
    Ok(mask)
}

pub(super) fn execute_cmi_dqf_schedule<C, D, FC, FD>(
    schedule: &PairReadSchedule,
    read_cmi: FC,
    read_dqf: FD,
) -> (Result<C, String>, Option<D>)
where
    C: Send,
    D: Send,
    FC: Fn(&ReadPlan) -> Result<C, String> + Sync,
    FD: Fn(&ReadPlan, DqfReadWindow) -> Result<D, String> + Sync,
{
    match schedule {
        PairReadSchedule::CmiOnly(cmi_plan) => (read_cmi(cmi_plan), None),
        PairReadSchedule::Sequential {
            cmi,
            dqf,
            dqf_first,
            dqf_window,
        } => {
            if *dqf_first {
                match read_dqf(dqf, *dqf_window) {
                    Ok(mask) => {
                        let cmi_res = read_cmi(cmi);
                        let dqf_opt = cmi_res.is_ok().then_some(mask);
                        (cmi_res, dqf_opt)
                    }
                    Err(err) => (Err(err), None),
                }
            } else {
                match read_cmi(cmi) {
                    Ok(cmi_val) => match read_dqf(dqf, *dqf_window) {
                        Ok(mask) => (Ok(cmi_val), Some(mask)),
                        Err(err) => (Err(err), None),
                    },
                    Err(err) => (Err(err), None),
                }
            }
        }
        PairReadSchedule::CompactDqf {
            cmi,
            dqf: DqfMaskPlan::Whole { plan, .. },
            dqf_window,
        } => match read_dqf(plan, *dqf_window) {
            Ok(mask) => {
                let cmi_res = read_cmi(cmi);
                let dqf_opt = cmi_res.is_ok().then_some(mask);
                (cmi_res, dqf_opt)
            }
            Err(err) => (Err(err), None),
        },
        PairReadSchedule::CompactDqf { .. } => (
            Err("GOES tiled DQF bitmask requires execute_cmi_dqf_reads".into()),
            None,
        ),
        PairReadSchedule::Concurrent { cmi, dqf } => std::thread::scope(|scope| {
            match spawn_scoped_worker(scope, || read_dqf(dqf, DqfReadWindow::SameAsCmi)) {
                Ok(dqf_handle) => {
                    let cmi_res = read_cmi(cmi);
                    let dqf_res = dqf_handle
                        .join()
                        .unwrap_or_else(|_| Err("hdf5 dqf worker panicked".to_owned()));
                    match (cmi_res, dqf_res) {
                        (Ok(cmi_val), Ok(mask)) => (Ok(cmi_val), Some(mask)),
                        (Err(cmi_err), _) => (Err(cmi_err), None),
                        (Ok(_), Err(dqf_err)) => (Err(dqf_err), None),
                    }
                }
                Err(_) => {
                    let cmi_single = cmi.as_single_worker();
                    let dqf_single = dqf.as_single_worker();
                    match read_cmi(&cmi_single) {
                        Ok(cmi_val) => match read_dqf(&dqf_single, DqfReadWindow::SameAsCmi) {
                            Ok(mask) => (Ok(cmi_val), Some(mask)),
                            Err(err) => (Err(err), None),
                        },
                        Err(err) => (Err(err), None),
                    }
                }
            }
        }),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_cmi_dqf_reads(
    cmi_ds: &hdf5_reader::Dataset,
    dqf_ds: Option<&hdf5_reader::Dataset>,
    dqf_spec: Option<RegionPlanSpec<'_>>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    schedule: &PairReadSchedule,
) -> Result<(GridSamples, Option<DqfSource>, DqfReadWindow), String> {
    if let PairReadSchedule::CompactDqf {
        cmi,
        dqf,
        dqf_window,
    } = schedule
    {
        let dqf_opt = match dqf_ds.zip(dqf_spec) {
            Some((ds, spec)) => {
                let (dy0, dy1, dx0, dx1) = match *dqf_window {
                    DqfReadWindow::SameAsCmi => (y0, y1, x0, x1),
                    DqfReadWindow::FullGrid => (0, ny, 0, nx),
                };
                let win_spec = RegionPlanSpec {
                    is_full_dataset: (dy0, dy1, dx0, dx1) == (0, ny, 0, nx),
                    ..spec
                };
                Some(DqfSource::Bitmask(read_dqf_bitmask(
                    ds, win_spec, dy0, dy1, dx0, dx1, dqf,
                )?))
            }
            None => None,
        };
        let cmi_samples = read_grid_samples_with_plan(cmi_ds, cmi, y0, y1, x0, x1, None)?;
        return Ok((cmi_samples, dqf_opt, *dqf_window));
    }

    let dqf_window = match *schedule {
        PairReadSchedule::Sequential { dqf_window, .. }
        | PairReadSchedule::CompactDqf { dqf_window, .. } => dqf_window,
        PairReadSchedule::CmiOnly(_) | PairReadSchedule::Concurrent { .. } => {
            DqfReadWindow::SameAsCmi
        }
    };
    let (cmi_res, dqf_opt) = execute_cmi_dqf_schedule(
        schedule,
        |plan| read_grid_samples_with_plan(cmi_ds, plan, y0, y1, x0, x1, None),
        |plan, window| {
            let ds = dqf_ds.expect("dqf dataset present for scheduled dqf read");
            let (dy0, dy1, dx0, dx1) = match window {
                DqfReadWindow::SameAsCmi => (y0, y1, x0, x1),
                DqfReadWindow::FullGrid => (0, ny, 0, nx),
            };
            read_grid_samples_with_plan(ds, plan, dy0, dy1, dx0, dx1, Some(255.0))
                .map(DqfSource::Grid)
        },
    );
    Ok((cmi_res?, dqf_opt, dqf_window))
}
