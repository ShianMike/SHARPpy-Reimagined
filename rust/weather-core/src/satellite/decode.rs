//! HDF5 dataset decoding, memory-bounded parallel read planning, and fallible worker spawning
//! for GOES fixed-grid imagery.

use hdf5_reader::messages::layout::{ChunkIndexing, DataLayout};
use hdf5_reader::messages::HdfMessage;
use hdf5_reader::{ByteOrder, Datatype, H5Type, Hdf5File, SliceInfo, SliceInfoElem};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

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

/// Cap total B-tree chunk-index record visits across parallel subdivisions when the underlying
/// index (`BTreeV1` or `BTreeV2`) walks the entire tree per `read_slice` call.
/// Real NOAA GOES CONUS grids (84–322 chunks) and Full Disk IR (576 chunks) stay well within
/// this cap, while fine-chunked grids (e.g. 65,536 chunks) avoid multiplying full-tree walks.
pub(super) const MAX_FULL_INDEX_WALK_RECORDS: usize = 16_384;

#[cfg(test)]
thread_local! {
    static TEST_SPAWN_LIMIT: std::cell::RefCell<Option<std::sync::Arc<AtomicUsize>>> =
        const { std::cell::RefCell::new(None) };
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

pub(super) fn read_axis(dataset: &hdf5_reader::Dataset, len: usize) -> Result<Vec<f64>, String> {
    let samples = read_samples(dataset, len, None)?;
    Ok((0..len).map(|i| samples.value(i)).collect())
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
    if checked_region_elems(0, ny, 0, nx, cmi_elem_size).is_err() {
        return false;
    }
    if let Some(dqf_size) = dqf_elem_size {
        if checked_region_elems(y0, y1, x0, x1, dqf_size).is_ok()
            && checked_region_elems(0, ny, 0, nx, dqf_size).is_err()
        {
            return false;
        }
    }
    (y1 - y0).saturating_mul(x1 - x0).saturating_mul(4) >= ny.saturating_mul(nx)
}

/// For 2-D chunked datasets whose chunk index performs a full traversal per `read_slice`
/// (`BTreeV1` and `BTreeV2` in `hdf5-reader` 0.13.0), return the total number of chunks in
/// the dataset so the planner can bound repeated full-index walks.
/// Returns `None` for unchunked datasets and direct-lookup index types (`SingleChunk`,
/// `Implicit`, `FixedArray`, `ExtensibleArray`).
pub(super) fn dataset_full_walk_chunks(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
) -> Option<usize> {
    let chunks = dataset.chunks()?;
    let shape = dataset.shape();
    if shape.len() != 2 || chunks.len() != 2 {
        return None;
    }
    let cy = u64::from(chunks[0]).max(1);
    let cx = u64::from(chunks[1]).max(1);
    let rows = usize::try_from(shape[0].div_ceil(cy)).unwrap_or(usize::MAX);
    let cols = usize::try_from(shape[1].div_ceil(cx)).unwrap_or(usize::MAX);
    let total_chunks = rows.saturating_mul(cols);
    let header = file.get_or_parse_header(dataset.address()).ok();
    let layout = header.as_ref().and_then(|hdr| {
        hdr.messages.iter().rev().find_map(|msg| match msg {
            HdfMessage::DataLayout(dl) => Some(&dl.layout),
            _ => None,
        })
    });
    match layout {
        Some(DataLayout::Chunked {
            chunk_indexing:
                Some(
                    ChunkIndexing::SingleChunk { .. }
                    | ChunkIndexing::Implicit
                    | ChunkIndexing::FixedArray { .. }
                    | ChunkIndexing::ExtensibleArray { .. },
                ),
            ..
        }) => None,
        _ => Some(total_chunks),
    }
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
    },
    RawFull {
        total_elems: usize,
        peak_bytes: usize,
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
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RegionPlanSpec<'a> {
    pub(super) chunks: Option<&'a [u32]>,
    pub(super) full_walk_chunks: Option<usize>,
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

    let chunk_geo = spec.chunks.filter(|c| c.len() == 2).map(|chunks| {
        let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX).max(1);
        let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX).max(1);
        let chunk_bytes = cy.saturating_mul(cx).saturating_mul(spec.elem_size);
        let cr0 = y0 / cy;
        let cr1 = (y1 - 1) / cy;
        let cc0 = x0 / cx;
        let cc1 = (x1 - 1) / cx;
        let num_cr = cr1 - cr0 + 1;
        let num_cc = cc1 - cc0 + 1;
        (cy, cx, chunk_bytes, cr0, cr1, cc0, cc1, num_cr, num_cc)
    });

    let row_bytes = sub_nx.saturating_mul(spec.elem_size);
    let serial_peak_bytes = match chunk_geo {
        Some((_, _, chunk_bytes, ..)) => total_bytes
            .saturating_mul(SLICE_BUFFER_MULTIPLIER)
            .saturating_add(chunk_bytes),
        None => total_bytes
            .saturating_mul(SLICE_BUFFER_MULTIPLIER)
            .saturating_add(row_bytes),
    };

    let max_calls = spec.full_walk_chunks.map(|dataset_chunks| {
        MAX_FULL_INDEX_WALK_RECORDS
            .checked_div(dataset_chunks)
            .unwrap_or(usize::MAX)
    });

    // Try multi-worker chunk-aligned band or tile plans when the live destination plus active
    // worker buffers fit within both the parallel total and scratch budgets.
    let parallel_scratch_budget = budget
        .parallel_total_bytes
        .saturating_sub(total_bytes)
        .min(budget.parallel_scratch_bytes)
        .min(budget.max_peak_bytes.saturating_sub(total_bytes));

    if let Some((cy, cx, chunk_bytes, cr0, cr1, cc0, cc1, num_cr, num_cc)) = chunk_geo {
        if workers > 1
            && parallel_scratch_budget > 0
            && !max_calls.is_some_and(|limit| limit <= 1)
            && num_cr.saturating_mul(num_cc) > 1
        {
            if num_cr >= workers || num_cc == 1 {
                let strip_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(sub_nx)
                    .saturating_mul(spec.elem_size);
                let strip_call_unit = strip_bytes.saturating_mul(SLICE_BUFFER_MULTIPLIER);
                let worker_cap = workers.min(num_cr).min(max_calls.unwrap_or(usize::MAX));
                if worker_cap > 1 {
                    let full_bands_scratch = total_bytes
                        .saturating_mul(SLICE_BUFFER_MULTIPLIER)
                        .saturating_add(worker_cap.saturating_mul(chunk_bytes));
                    if full_bands_scratch <= parallel_scratch_budget {
                        let cr_per_band = num_cr.div_ceil(worker_cap);
                        let actual_bands = num_cr.div_ceil(cr_per_band);
                        if actual_bands > 1 {
                            let worker_scratch = total_bytes
                                .saturating_mul(SLICE_BUFFER_MULTIPLIER)
                                .saturating_add(actual_bands.saturating_mul(chunk_bytes));
                            return Ok(ReadPlan::Bands {
                                total_elems,
                                cy,
                                cr0,
                                cr1,
                                bands_count: actual_bands,
                                cr_per_band,
                                max_cr_per_call: cr_per_band,
                                peak_bytes: total_bytes.saturating_add(worker_scratch),
                            });
                        }
                    }

                    let worker_min_bytes = strip_call_unit.saturating_add(chunk_bytes);
                    let max_workers = parallel_scratch_budget / worker_min_bytes;
                    let max_bands = worker_cap.min(max_workers);
                    for candidate_bands in (2..=max_bands).rev() {
                        let worker_slice_budget =
                            (parallel_scratch_budget / candidate_bands).saturating_sub(chunk_bytes);
                        let max_cr_per_call = (worker_slice_budget / strip_call_unit).max(1);
                        let cr_per_band = num_cr.div_ceil(candidate_bands);
                        let mut actual_bands = 0_usize;
                        let mut planned_calls = 0_usize;
                        for b in 0..candidate_bands {
                            let b_cr0 = cr0 + b * cr_per_band;
                            if b_cr0 > cr1 {
                                break;
                            }
                            let b_cr1 = b_cr0.saturating_add(cr_per_band - 1).min(cr1);
                            let band_cr = b_cr1 - b_cr0 + 1;
                            planned_calls =
                                planned_calls.saturating_add(band_cr.div_ceil(max_cr_per_call));
                            actual_bands += 1;
                        }
                        if actual_bands <= 1 {
                            continue;
                        }
                        if max_calls.is_some_and(|limit| planned_calls > limit) {
                            continue;
                        }
                        let effective_cr_per_call = max_cr_per_call.min(cr_per_band);
                        let per_worker_peak = effective_cr_per_call
                            .saturating_mul(strip_call_unit)
                            .saturating_add(chunk_bytes);
                        let worker_scratch = actual_bands.saturating_mul(per_worker_peak).min(
                            total_bytes
                                .saturating_mul(SLICE_BUFFER_MULTIPLIER)
                                .saturating_add(actual_bands.saturating_mul(chunk_bytes)),
                        );
                        return Ok(ReadPlan::Bands {
                            total_elems,
                            cy,
                            cr0,
                            cr1,
                            bands_count: actual_bands,
                            cr_per_band,
                            max_cr_per_call: effective_cr_per_call,
                            peak_bytes: total_bytes.saturating_add(worker_scratch),
                        });
                    }
                }
            }

            if num_cc > 1 {
                let single_tile_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(cx.min(sub_nx))
                    .saturating_mul(spec.elem_size);
                let tile_call_unit = single_tile_bytes.saturating_mul(SLICE_BUFFER_MULTIPLIER);
                let worker_min_bytes = tile_call_unit.saturating_add(chunk_bytes);
                let max_workers = parallel_scratch_budget / worker_min_bytes;
                let total_chunks = num_cr.saturating_mul(num_cc);
                let max_active = workers.min(max_workers).min(total_chunks);
                for candidate_workers in (2..=max_active).rev() {
                    let worker_slice_budget =
                        (parallel_scratch_budget / candidate_workers).saturating_sub(chunk_bytes);
                    let max_cc_per_group = (worker_slice_budget / tile_call_unit).max(1);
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
                    let per_worker_peak = cc_per_group
                        .saturating_mul(tile_call_unit)
                        .saturating_add(chunk_bytes);
                    let worker_scratch = effective_workers.saturating_mul(per_worker_peak).min(
                        total_bytes
                            .saturating_mul(SLICE_BUFFER_MULTIPLIER)
                            .saturating_add(effective_workers.saturating_mul(chunk_bytes)),
                    );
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
        });
    }

    // 2. Single-buffer `read_raw_bytes()` for full-dataset reads whenever `hdf5-reader` will not
    //    duplicate the buffer in its 32 MiB hot full-dataset cache.
    if spec.is_full_dataset {
        let raw_full_peak = match chunk_geo {
            None => Some(total_bytes),
            Some((_, _, chunk_bytes, ..)) if total_bytes > HDF5_HOT_FULL_CACHE_MAX_BYTES => {
                Some(total_bytes.saturating_add(chunk_bytes))
            }
            Some(_) => None,
        };
        if let Some(raw_peak) = raw_full_peak {
            if raw_peak <= budget.max_peak_bytes {
                return Ok(ReadPlan::RawFull {
                    total_elems,
                    peak_bytes: raw_peak,
                });
            }
        }
    }

    // 3. Single-worker streamed bands or tiles into one destination buffer so large partial crops
    //    and constrained serial reads never allocate two full-window buffers simultaneously.
    let allow_btree_overflow = serial_peak_bytes > MAX_READ_BYTES;
    let try_plan_streamed = |scratch_cap: usize| -> Option<ReadPlan> {
        if scratch_cap == 0 {
            return None;
        }
        if let Some((cy, cx, chunk_bytes, cr0, cr1, cc0, cc1, num_cr, num_cc)) = chunk_geo {
            if num_cr > 1 {
                let strip_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(sub_nx)
                    .saturating_mul(spec.elem_size);
                let strip_call_unit = strip_bytes.saturating_mul(SLICE_BUFFER_MULTIPLIER);
                if strip_call_unit.saturating_add(chunk_bytes) <= scratch_cap {
                    let max_cr_per_call = (scratch_cap.saturating_sub(chunk_bytes)
                        / strip_call_unit)
                        .clamp(1, num_cr.saturating_sub(1).max(1));
                    let planned_calls = num_cr.div_ceil(max_cr_per_call);
                    let worker_scratch = max_cr_per_call
                        .saturating_mul(strip_call_unit)
                        .saturating_add(chunk_bytes)
                        .min(serial_peak_bytes);
                    let peak_bytes = total_bytes.saturating_add(worker_scratch);
                    if (allow_btree_overflow
                        || max_calls.is_none_or(|limit| planned_calls <= limit))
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
                            max_cr_per_call,
                            peak_bytes,
                        });
                    }
                }
            }
            if num_cc > 1 {
                let single_tile_bytes = cy
                    .min(sub_ny)
                    .saturating_mul(cx.min(sub_nx))
                    .saturating_mul(spec.elem_size);
                let tile_call_unit = single_tile_bytes.saturating_mul(SLICE_BUFFER_MULTIPLIER);
                if tile_call_unit.saturating_add(chunk_bytes) <= scratch_cap {
                    let max_cols = if num_cr == 1 {
                        num_cc.saturating_sub(1).max(1)
                    } else {
                        num_cc
                    };
                    let cc_per_group = (scratch_cap.saturating_sub(chunk_bytes) / tile_call_unit)
                        .clamp(1, max_cols);
                    let num_col_groups = num_cc.div_ceil(cc_per_group);
                    let total_items = num_cr.saturating_mul(num_col_groups);
                    let worker_scratch = cc_per_group
                        .saturating_mul(tile_call_unit)
                        .saturating_add(chunk_bytes)
                        .min(serial_peak_bytes);
                    let peak_bytes = total_bytes.saturating_add(worker_scratch);
                    if total_items > 1
                        && (allow_btree_overflow
                            || max_calls.is_none_or(|limit| total_items <= limit))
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
                            cc_per_group,
                            num_col_groups,
                            total_items,
                            peak_bytes,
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

    // 4. Only fall back to whole-window `Serial` if it still stays within `max_peak_bytes`.
    if serial_peak_bytes <= budget.max_peak_bytes {
        return Ok(ReadPlan::Serial {
            total_elems,
            peak_bytes: serial_peak_bytes,
        });
    }

    Err(format!(
        "GOES decoded grid peak memory ({serial_peak_bytes} bytes) exceeds safety limit ({} bytes)",
        budget.max_peak_bytes
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PairReadSchedule {
    CmiOnly(ReadPlan),
    Concurrent { cmi: ReadPlan, dqf: ReadPlan },
    Sequential { cmi: ReadPlan, dqf: ReadPlan },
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
    let dqf = dqf.and_then(|spec| {
        checked_region_elems(y0, y1, x0, x1, spec.elem_size)
            .ok()
            .map(|(_, _, _, dqf_dest_bytes)| (spec, dqf_dest_bytes))
    });
    let Some((dqf, dqf_dest_bytes)) = dqf else {
        let cmi_plan = plan_region_read(cmi, y0, y1, x0, x1, io_workers, budget)?;
        return Ok(PairReadSchedule::CmiOnly(cmi_plan));
    };

    let combined_dest = cmi_dest_bytes.saturating_add(dqf_dest_bytes);
    if io_workers >= 2 && combined_dest < budget.parallel_total_bytes {
        let combined_scratch = budget
            .parallel_total_bytes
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
            if total_peak <= budget.parallel_total_bytes
                && total_scratch <= budget.parallel_scratch_bytes
            {
                return Ok(PairReadSchedule::Concurrent {
                    cmi: cmi_plan,
                    dqf: dqf_plan,
                });
            }
        }
    }

    let cmi_plan = plan_region_read(cmi, y0, y1, x0, x1, io_workers, budget)?;
    // Reserve the live CMI destination retained in memory while planning sequential DQF.
    let dqf_budget = ReadBudget {
        parallel_total_bytes: budget.parallel_total_bytes.saturating_sub(cmi_dest_bytes),
        parallel_scratch_bytes: budget.parallel_scratch_bytes,
        serial_slice_peak_bytes: budget
            .serial_slice_peak_bytes
            .saturating_sub(cmi_dest_bytes),
        max_peak_bytes: budget.max_peak_bytes,
    };
    let Ok(dqf_plan) = plan_region_read(dqf, y0, y1, x0, x1, io_workers, dqf_budget) else {
        return Ok(PairReadSchedule::CmiOnly(cmi_plan));
    };
    Ok(PairReadSchedule::Sequential {
        cmi: cmi_plan,
        dqf: dqf_plan,
    })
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
            full_walk_chunks,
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

fn read_grid_samples_with_plan(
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

pub(super) fn execute_cmi_dqf_schedule<C, D, FC, FD>(
    schedule: &PairReadSchedule,
    read_cmi: FC,
    read_dqf: FD,
) -> (Result<C, String>, Option<D>)
where
    C: Send,
    D: Send,
    FC: Fn(&ReadPlan) -> Result<C, String> + Sync,
    FD: Fn(&ReadPlan) -> Result<D, String> + Sync,
{
    match schedule {
        PairReadSchedule::CmiOnly(cmi_plan) => (read_cmi(cmi_plan), None),
        PairReadSchedule::Sequential { cmi, dqf } => {
            let cmi_res = read_cmi(cmi);
            let dqf_opt = if cmi_res.is_ok() {
                read_dqf(dqf).ok()
            } else {
                None
            };
            (cmi_res, dqf_opt)
        }
        PairReadSchedule::Concurrent { cmi, dqf } => {
            std::thread::scope(
                |scope| match spawn_scoped_worker(scope, || read_dqf(dqf).ok()) {
                    Ok(dqf_handle) => {
                        let cmi_res = read_cmi(cmi);
                        let dqf_opt = dqf_handle.join().ok().flatten();
                        (cmi_res, dqf_opt)
                    }
                    Err(_) => {
                        let cmi_single = cmi.as_single_worker();
                        let dqf_single = dqf.as_single_worker();
                        let cmi_res = read_cmi(&cmi_single);
                        let dqf_opt = if cmi_res.is_ok() {
                            read_dqf(&dqf_single).ok()
                        } else {
                            None
                        };
                        (cmi_res, dqf_opt)
                    }
                },
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn read_cmi_and_dqf(
    file: &Hdf5File,
    cmi_ds: &hdf5_reader::Dataset,
    cmi_elem_size: usize,
    dqf_ds: Option<&hdf5_reader::Dataset>,
    dqf_elem_size: Option<usize>,
    ny: usize,
    nx: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    io_workers: usize,
    budget: ReadBudget,
) -> Result<(GridSamples, Option<GridSamples>), String> {
    let is_full_dataset = (y0, y1, x0, x1) == (0, ny, 0, nx);
    let cmi_chunks = cmi_ds.chunks();
    let cmi_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        full_walk_chunks: dataset_full_walk_chunks(file, cmi_ds),
        elem_size: cmi_elem_size,
        is_full_dataset,
    };
    let dqf_chunks = dqf_ds.and_then(|ds| ds.chunks());
    let dqf_spec = dqf_ds
        .zip(dqf_elem_size)
        .map(|(ds, elem_size)| RegionPlanSpec {
            chunks: dqf_chunks.as_deref(),
            full_walk_chunks: dataset_full_walk_chunks(file, ds),
            elem_size,
            is_full_dataset,
        });
    let schedule = plan_cmi_dqf_reads(cmi_spec, dqf_spec, y0, y1, x0, x1, io_workers, budget)?;
    let (cmi_res, dqf_opt) = execute_cmi_dqf_schedule(
        &schedule,
        |plan| read_grid_samples_with_plan(cmi_ds, plan, y0, y1, x0, x1, None),
        |plan| {
            let ds = dqf_ds.expect("dqf dataset present for scheduled dqf read");
            read_grid_samples_with_plan(ds, plan, y0, y1, x0, x1, Some(255.0))
        },
    );
    Ok((cmi_res?, dqf_opt))
}
