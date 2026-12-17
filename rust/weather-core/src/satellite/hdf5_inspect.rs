//! HDF5 chunk-index memory profiling and region-scoped active filter-pipeline scratch inspection
//! for `hdf5-reader` 0.13.0.

use hdf5_reader::messages::filter_pipeline::{
    FilterDescription, FILTER_DEFLATE, FILTER_FLETCHER32, FILTER_NBIT, FILTER_SCALEOFFSET,
    FILTER_SHUFFLE, FILTER_SZIP,
};
use hdf5_reader::messages::layout::{ChunkIndexing, DataLayout};
use hdf5_reader::messages::HdfMessage;
use hdf5_reader::Hdf5File;
use std::collections::{HashMap, HashSet};

use super::decode::SLICE_BUFFER_MULTIPLIER;

/// Cap total B-tree chunk-index record visits across parallel or streamed subdivisions when the
/// underlying index (`BTreeV1` or `BTreeV2`) walks the entire tree per `read_slice` call.
/// Real NOAA GOES CONUS grids (84–322 chunks) and Full Disk IR (576 chunks) stay well within
/// this cap, while fine-chunked grids (e.g. 65,536 or 1,048,576 chunks) avoid multiplying
/// full-tree walks.
pub(super) const MAX_FULL_INDEX_WALK_RECORDS: usize = 16_384;

/// `Dataset::chunk_entry_cache` in `hdf5-reader` 0.13.0 is an `LruCache` of capacity 32 retaining
/// `Arc<Vec<ChunkEntry>>` copies for distinct regional `(first_chunk, last_chunk)` slices.
pub(super) const HDF5_SLICE_INDEX_CACHE_SLOTS: usize = 32;

/// Retained heap bytes per cached 2-D `ChunkEntry` (`48` B struct + `2 * 8` B `offsets` `Vec`).
pub(super) const CHUNK_INDEX_CACHED_ENTRY_BYTES: usize = 64;

/// Per-slot `LruCache` node + `ChunkEntryCacheKey` + `Arc<Vec<ChunkEntry>>` bookkeeping overhead.
pub(super) const CHUNK_INDEX_SLOT_OVERHEAD_BYTES: usize = 128;

/// Transient per-chunk working set during `Dataset::collect_chunk_entries` (`targets` / `leaves` /
/// `records` live alongside `entries` and its cached clone before temporary work vectors drop).
pub(super) const CHUNK_INDEX_COLLECT_ENTRY_BYTES: usize = 192;

/// Maximum B-tree v1 nodes inspected up front to bound a dataset's chunk-index working set or
/// active filter masks; trees exceeding this cap are serialized under `UnboundedLayout`.
const MAX_BOUNDED_BTREE_V1_NODES: usize = 512;
const MAX_BTREE_V1_INSPECT_DEPTH: usize = 32;
const MAX_BTREE_V2_INSPECT_DEPTH: u16 = 64;

/// Hard frame-level verification ceiling for B-tree (`BTreeV1` / `BTreeV2`) datasets whose active
/// filter scratch depends on per-chunk `filter_mask` bits or stored chunk byte sizes after the
/// `512`-node fast pass returns `InspectionCapExceeded`.
pub(super) const MAX_VERIFIED_BTREE_NODES: usize = 16_384;
pub(super) const MAX_VERIFIED_BTREE_RECORDS: usize = 262_144;

/// Absolute ceiling on one built-in filter's decoded output in `hdf5-reader` 0.13.0
/// (`filters/mod.rs:220`: `HDF5_MAX_CHUNK_BYTES.saturating_add(1)`).
const HDF5_MAX_FILTER_OUTPUT: usize = (u32::MAX as usize).saturating_add(1);

/// Maximum chunk records and auxiliary buffer bytes inspected when resolving per-chunk
/// `filter_mask` bits across a planned read region.
const MAX_INSPECTED_CHUNK_RECORDS: usize = 65_536;
const MAX_FRAME_TILE_INSPECTED_CHUNK_RECORDS: usize = 1_048_576;
const MAX_INSPECT_AUX_BYTES: usize = 4 * 1024 * 1024;
const MAX_BOUNDED_EXTENSIBLE_ARRAY_PAGE_BITS: u8 = 20;
const MAX_BOUNDED_EXTENSIBLE_ARRAY_LINEAR_INDEX: u64 = 1_u64 << 26;

/// Chunk-index memory and concurrency profile for `hdf5-reader` 0.13.0.
///
/// `hdf5-reader` allocates per-call index work vectors during `Dataset::collect_chunk_entries`,
/// retains up to 32 distinct regional slice-index vectors in `Dataset::chunk_entry_cache`, and
/// retains full-dataset chunk entries in `Dataset::full_chunk_entries`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChunkIndexProfile {
    /// Unchunked dataset (`Compact` / `Contiguous`) or direct chunk index (`SingleChunk`,
    /// `Implicit`, or bounded `FixedArray`) whose per-call working set scales with the selected
    /// chunk rectangle plus a verified fixed per-call header/page overhead.
    Direct {
        dataset_chunks: usize,
        call_fixed_bytes: usize,
        raw_full_extra_bytes: usize,
    },
    /// Tree-based chunk index (`BTreeV1` or `BTreeV2`) with a verified total record count and
    /// bounded per-traversal overhead.
    FullWalk {
        dataset_chunks: usize,
        total_records: usize,
        call_fixed_bytes: usize,
    },
    /// Chunked layout whose index working set cannot be tightly bounded up front (e.g.
    /// `ExtensibleArray`, `BTreeV1` exceeding the bounded node-inspection cap, or an unreadable
    /// index header). Disallows overlapping worker reads, concurrent dataset reads, and
    /// multi-tile streamed index walks.
    UnboundedLayout { dataset_chunks: usize },
    /// Synthetic closure-backed unit tests that exercise slice-buffer math without an HDF5
    /// chunk index. Unreachable in non-test builds.
    #[cfg(test)]
    SyntheticNoIndex,
}

impl ChunkIndexProfile {
    pub(super) const fn direct() -> Self {
        Self::Direct {
            dataset_chunks: 0,
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 0,
        }
    }

    #[cfg(test)]
    pub(super) const fn full_walk(records: usize) -> Self {
        Self::FullWalk {
            dataset_chunks: records,
            total_records: records,
            call_fixed_bytes: records.saturating_mul(32),
        }
    }

    pub(super) fn allow_parallel(self, chunks: Option<&[u32]>) -> bool {
        if chunks.is_none() {
            return true;
        }
        !matches!(self, Self::UnboundedLayout { .. })
    }

    pub(super) fn max_slice_calls(self, region_chunks: usize) -> Option<usize> {
        match self {
            Self::Direct { .. } => None,
            Self::FullWalk {
                dataset_chunks,
                total_records,
                ..
            } => {
                let walk = total_records.max(dataset_chunks).max(region_chunks);
                Some(
                    MAX_FULL_INDEX_WALK_RECORDS
                        .checked_div(walk)
                        .unwrap_or(usize::MAX)
                        .max(1),
                )
            }
            Self::UnboundedLayout { .. } => Some(1),
            #[cfg(test)]
            Self::SyntheticNoIndex => None,
        }
    }

    /// Verify that `calls` slice/index reads on this dataset stay within its single-dataset
    /// B-tree walk allowance, and return the multi-call record visits charged against the
    /// frame-level walk budget (`0` for a single read or direct index).
    pub(super) fn multi_call_walk_records(
        self,
        region_chunks: usize,
        calls: usize,
    ) -> Result<usize, String> {
        if let Some(limit) = self.max_slice_calls(region_chunks) {
            if calls > limit {
                return Err("GOES B-tree chunk-index walk count exceeds safety limit".into());
            }
        }
        if calls <= 1 {
            return Ok(0);
        }
        match self {
            Self::Direct { .. } => Ok(0),
            Self::FullWalk {
                dataset_chunks,
                total_records,
                ..
            } => {
                let walk = total_records.max(dataset_chunks).max(region_chunks);
                let total_walk = calls.saturating_mul(walk);
                if total_walk > MAX_FULL_INDEX_WALK_RECORDS {
                    return Err("GOES B-tree chunk-index walk count exceeds safety limit".into());
                }
                Ok(total_walk)
            }
            Self::UnboundedLayout { .. } => {
                Err("GOES B-tree chunk-index walk count exceeds safety limit".into())
            }
            #[cfg(test)]
            Self::SyntheticNoIndex => Ok(0),
        }
    }

    pub(super) fn slice_call_worker_peak(
        self,
        region_chunks: usize,
        call_chunks: usize,
        call_slice_bytes: usize,
        chunk_scratch: usize,
    ) -> usize {
        let slice_buffers = call_slice_bytes
            .saturating_mul(SLICE_BUFFER_MULTIPLIER)
            .saturating_add(chunk_scratch);
        #[cfg(test)]
        if matches!(self, Self::SyntheticNoIndex) {
            return slice_buffers;
        }
        let phase1 = match self {
            Self::Direct {
                call_fixed_bytes, ..
            } => call_fixed_bytes
                .saturating_add(call_chunks.saturating_mul(CHUNK_INDEX_COLLECT_ENTRY_BYTES)),
            Self::FullWalk {
                dataset_chunks,
                total_records,
                call_fixed_bytes,
            } => {
                let full = dataset_chunks.max(region_chunks);
                let stale = total_records.saturating_sub(full);
                call_fixed_bytes.saturating_add(
                    call_chunks
                        .saturating_add(stale)
                        .saturating_mul(CHUNK_INDEX_COLLECT_ENTRY_BYTES),
                )
            }
            Self::UnboundedLayout { dataset_chunks } => {
                let full = dataset_chunks.max(region_chunks);
                full.saturating_mul(32)
                    .saturating_add(call_chunks.saturating_mul(CHUNK_INDEX_COLLECT_ENTRY_BYTES))
            }
            #[cfg(test)]
            Self::SyntheticNoIndex => 0,
        };
        let phase2 = slice_buffers
            .saturating_add(call_chunks.saturating_mul(CHUNK_INDEX_CACHED_ENTRY_BYTES));
        phase1.max(phase2)
    }

    pub(super) fn retained_slice_cache_bytes(
        self,
        region_chunks: usize,
        max_call_chunks: usize,
    ) -> usize {
        if region_chunks == 0 {
            return 0;
        }
        #[cfg(test)]
        if matches!(self, Self::SyntheticNoIndex) {
            return 0;
        }
        let max_slots = region_chunks.clamp(1, HDF5_SLICE_INDEX_CACHE_SLOTS);
        let cached_entries =
            region_chunks.min(HDF5_SLICE_INDEX_CACHE_SLOTS.saturating_mul(max_call_chunks));
        cached_entries
            .saturating_mul(CHUNK_INDEX_CACHED_ENTRY_BYTES)
            .saturating_add(max_slots.saturating_mul(CHUNK_INDEX_SLOT_OVERHEAD_BYTES))
    }

    /// Return `(decode_extra_peak_bytes, retained_cached_index_bytes, working_index_bytes)` for a
    /// cold `Dataset::read_raw_bytes()` (`RawFull`) call in `hdf5-reader` 0.13.0.
    ///
    /// During `read_chunked_bytes_into`, `entries` (`working_index_bytes`) remains live alongside
    /// `Dataset::full_chunk_entries` (`retained_cached_index_bytes`) through the `<= 32 MiB`
    /// hot-cache clone (`dst.to_vec()`), dropping only when `read_raw_bytes()` returns.
    pub(super) fn raw_full_index_bytes(
        self,
        region_chunks: usize,
        chunk_scratch: usize,
    ) -> (usize, usize, usize) {
        #[cfg(test)]
        if matches!(self, Self::SyntheticNoIndex) {
            return (chunk_scratch, 0, 0);
        }
        let full_entries = match self {
            Self::Direct { dataset_chunks, .. }
            | Self::FullWalk { dataset_chunks, .. }
            | Self::UnboundedLayout { dataset_chunks } => dataset_chunks.max(region_chunks),
            #[cfg(test)]
            Self::SyntheticNoIndex => 0,
        };
        let working_index_bytes = full_entries.saturating_mul(CHUNK_INDEX_CACHED_ENTRY_BYTES);
        let retained_index_bytes =
            working_index_bytes.saturating_add(CHUNK_INDEX_SLOT_OVERHEAD_BYTES);
        let phase1_extra = match self {
            Self::Direct {
                call_fixed_bytes,
                raw_full_extra_bytes,
                ..
            } => call_fixed_bytes
                .saturating_add(raw_full_extra_bytes)
                .saturating_add(full_entries.saturating_mul(CHUNK_INDEX_COLLECT_ENTRY_BYTES)),
            Self::FullWalk {
                total_records,
                call_fixed_bytes,
                ..
            } => call_fixed_bytes.saturating_add(
                total_records
                    .max(full_entries)
                    .saturating_mul(CHUNK_INDEX_COLLECT_ENTRY_BYTES),
            ),
            Self::UnboundedLayout { .. } => {
                full_entries.saturating_mul(32 + CHUNK_INDEX_COLLECT_ENTRY_BYTES)
            }
            #[cfg(test)]
            Self::SyntheticNoIndex => 0,
        };
        let phase2_extra = retained_index_bytes
            .saturating_add(working_index_bytes)
            .saturating_add(chunk_scratch);
        (
            phase1_extra.max(phase2_extra),
            retained_index_bytes,
            working_index_bytes,
        )
    }
}

fn is_undefined_hdf5_offset(offset: u64, offset_size: u8) -> bool {
    match offset_size {
        1 => offset == u64::from(u8::MAX),
        2 => offset == u64::from(u16::MAX),
        4 => offset == u64::from(u32::MAX),
        8 => offset == u64::MAX,
        _ => false,
    }
}

fn read_le_uint(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return None;
    }
    let mut buf = [0_u8; 8];
    buf[..bytes.len()].copy_from_slice(bytes);
    Some(u64::from_le_bytes(buf))
}

fn inspect_fixed_array_2d(
    storage: &dyn hdf5_reader::Storage,
    address: u64,
    offset_size: u8,
    length_size: u8,
    dataset_chunks: usize,
) -> ChunkIndexProfile {
    let off_len = usize::from(offset_size);
    let len_len = usize::from(length_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) || !matches!(len_len, 1 | 2 | 4 | 8) {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    }
    let header_len = 8 + len_len + off_len + 4;
    let Ok(hdr) = storage.read_range(address, header_len) else {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    };
    let bytes = hdr.as_ref();
    if &bytes[0..4] != b"FAHD" || bytes[4] != 0 {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    }
    let csum_off = 8 + len_len + off_len;
    let stored_csum = u32::from_le_bytes([
        bytes[csum_off],
        bytes[csum_off + 1],
        bytes[csum_off + 2],
        bytes[csum_off + 3],
    ]);
    if hdf5_reader::checksum::jenkins_lookup3(&bytes[..csum_off]) != stored_csum {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    }
    let entry_size = usize::from(bytes[6]);
    if entry_size < off_len {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    }
    let page_bits = bytes[7];
    let Some(num_entries_u64) = read_le_uint(&bytes[8..8 + len_len]) else {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    };
    let Some(dblk_addr) = read_le_uint(&bytes[8 + len_len..8 + len_len + off_len]) else {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    };
    if is_undefined_hdf5_offset(dblk_addr, offset_size) {
        return ChunkIndexProfile::Direct {
            dataset_chunks: 0,
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 0,
        };
    }
    let Ok(num_entries) = usize::try_from(num_entries_u64) else {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    };
    let entries_per_page = if page_bits == 0 {
        None
    } else {
        1_usize
            .checked_shl(u32::from(page_bits))
            .filter(|&per_page| num_entries > per_page)
    };
    let num_pages = entries_per_page.map_or(0, |per_page| num_entries.div_ceil(per_page));
    let bitmap_bytes = num_pages.div_ceil(8);
    let call_fixed_bytes = num_pages
        .saturating_mul(std::mem::size_of::<Option<u64>>())
        .saturating_add(bitmap_bytes);
    let raw_full_extra_bytes = num_entries
        .saturating_mul(entry_size.saturating_add(24))
        .saturating_add(call_fixed_bytes);
    ChunkIndexProfile::Direct {
        dataset_chunks: dataset_chunks.max(num_entries),
        call_fixed_bytes,
        raw_full_extra_bytes,
    }
}

fn inspect_btree_v1_2d(
    storage: &dyn hdf5_reader::Storage,
    root_address: u64,
    offset_size: u8,
    dataset_chunks: usize,
) -> ChunkIndexProfile {
    let off_len = usize::from(offset_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    }
    let header_len = 8 + 2 * off_len;
    let key_size = 32_usize; // 4B chunk_size + 4B filter_mask + 3 * 8B fixed 64-bit offsets
    let mut visited = HashSet::new();
    let mut stack = vec![(root_address, 0_usize)];
    let mut total_records = 0_usize;
    let mut max_depth = 0_usize;
    let mut max_node_len = 0_usize;

    while let Some((addr, depth)) = stack.pop() {
        if is_undefined_hdf5_offset(addr, offset_size) {
            continue;
        }
        if depth > MAX_BTREE_V1_INSPECT_DEPTH
            || visited.len() >= MAX_BOUNDED_BTREE_V1_NODES
            || !visited.insert(addr)
        {
            return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
        }
        let Ok(hdr_buf) = storage.read_range(addr, header_len) else {
            return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
        };
        let hdr = hdr_buf.as_ref();
        if &hdr[0..4] != b"TREE" || hdr[4] != 1 {
            return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
        }
        let level = hdr[5];
        let entries_used = usize::from(u16::from_le_bytes([hdr[6], hdr[7]]));
        let Some(node_len) = entries_used
            .checked_add(1)
            .and_then(|k| k.checked_mul(key_size))
            .and_then(|kb| {
                let cb = entries_used.checked_mul(off_len)?;
                header_len.checked_add(kb)?.checked_add(cb)
            })
        else {
            return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
        };
        max_depth = max_depth.max(depth);
        max_node_len = max_node_len.max(node_len);

        if level == 0 {
            let Ok(node_len_u64) = u64::try_from(node_len) else {
                return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
            };
            if addr
                .checked_add(node_len_u64)
                .is_none_or(|end| end > storage.len())
            {
                return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
            }
            total_records = total_records.saturating_add(entries_used);
        } else {
            let Ok(node_buf) = storage.read_range(addr, node_len) else {
                return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
            };
            let node_bytes = node_buf.as_ref();
            for i in 0..entries_used {
                let child_off = header_len + (i + 1) * key_size + i * off_len;
                let Some(child_addr) = read_le_uint(&node_bytes[child_off..child_off + off_len])
                else {
                    return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
                };
                if !is_undefined_hdf5_offset(child_addr, offset_size) {
                    stack.push((child_addr, depth + 1));
                }
            }
        }
    }

    let stack_bytes = max_depth
        .saturating_add(1)
        .saturating_mul(max_node_len)
        .saturating_mul(3);
    let visited_bytes = visited.len().saturating_mul(32);
    ChunkIndexProfile::FullWalk {
        dataset_chunks,
        total_records,
        call_fixed_bytes: stack_bytes.saturating_add(visited_bytes),
    }
}

pub(super) fn dataset_chunk_index_profile(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
) -> ChunkIndexProfile {
    let Some(chunks) = dataset.chunks() else {
        return ChunkIndexProfile::direct();
    };
    let shape = dataset.shape();
    if shape.len() != 2 || chunks.len() != 2 {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks: 1 };
    }
    let cy = u64::from(chunks[0]).max(1);
    let cx = u64::from(chunks[1]).max(1);
    let rows = usize::try_from(shape[0].div_ceil(cy)).unwrap_or(usize::MAX);
    let cols = usize::try_from(shape[1].div_ceil(cx)).unwrap_or(usize::MAX);
    let dataset_chunks = rows.saturating_mul(cols);

    let Ok(header) = file.get_or_parse_header(dataset.address()) else {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    };
    let layout = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::DataLayout(dl) => Some(&dl.layout),
        _ => None,
    });
    let Some(DataLayout::Chunked {
        address,
        chunk_indexing,
        ..
    }) = layout
    else {
        return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
    };

    let sb = file.superblock();
    if is_undefined_hdf5_offset(*address, sb.offset_size) {
        return ChunkIndexProfile::Direct {
            dataset_chunks: 0,
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 0,
        };
    }

    match chunk_indexing {
        Some(ChunkIndexing::SingleChunk { .. }) => ChunkIndexProfile::Direct {
            dataset_chunks: 1,
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 0,
        },
        Some(ChunkIndexing::Implicit) => ChunkIndexProfile::Direct {
            dataset_chunks,
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 0,
        },
        Some(ChunkIndexing::FixedArray { .. }) => inspect_fixed_array_2d(
            file.storage(),
            *address,
            sb.offset_size,
            sb.length_size,
            dataset_chunks,
        ),
        Some(ChunkIndexing::BTreeV2) => {
            let Ok(bthd) = hdf5_reader::btree_v2::BTreeV2Header::parse_at_storage(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
            ) else {
                return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
            };
            let Ok(total_records) = usize::try_from(bthd.total_records) else {
                return ChunkIndexProfile::UnboundedLayout { dataset_chunks };
            };
            let stack_bytes = usize::from(bthd.depth)
                .saturating_add(1)
                .saturating_mul(bthd.node_size as usize)
                .saturating_mul(4);
            let visited_bytes = total_records.saturating_add(1).saturating_mul(32);
            ChunkIndexProfile::FullWalk {
                dataset_chunks,
                total_records,
                call_fixed_bytes: stack_bytes.saturating_add(visited_bytes),
            }
        }
        None => inspect_btree_v1_2d(file.storage(), *address, sb.offset_size, dataset_chunks),
        Some(ChunkIndexing::ExtensibleArray { .. }) => {
            ChunkIndexProfile::UnboundedLayout { dataset_chunks }
        }
    }
}

/// Worst-case simultaneously live chunk-decode scratch for a chunked dataset's active HDF5 filter
/// pipeline in `hdf5-reader` 0.13.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChunkFilterScratch {
    /// Unfiltered or single-stage built-in filter guaranteed to hold at most one decoded chunk.
    SingleBuffer,
    /// Multi-stage (or interleaved SZIP) filter pipeline with a bounded worst-case peak across
    /// overlapping stage buffers (`filters/mod.rs`, `filters/shuffle.rs`, `filters/szip.rs`).
    BoundedBytes(usize),
    /// Active filter pipeline whose intermediate or final stage output cannot be tightly bounded
    /// from chunk dimensions (e.g. SZIP before an outer filter, unknown active filter, or
    /// uninspectable pipeline with an unsupported stage); rejected by `plan_region_read` so every
    /// admitted read fits its planned scratch peak.
    Unbounded,
}

impl ChunkFilterScratch {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unbounded, _) | (_, Self::Unbounded) => Self::Unbounded,
            (Self::BoundedBytes(a), Self::BoundedBytes(b)) => Self::BoundedBytes(a.max(b)),
            (Self::BoundedBytes(a), Self::SingleBuffer)
            | (Self::SingleBuffer, Self::BoundedBytes(a)) => Self::BoundedBytes(a),
            (Self::SingleBuffer, Self::SingleBuffer) => Self::SingleBuffer,
        }
    }
}

/// Outcome of region-scoped HDF5 chunk-filter scratch inspection for `[y0, y1) x [x0, x1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegionFilterInspection {
    /// Every allocated chunk intersecting the region was verified to decode within this finite
    /// worst-case simultaneously live scratch bound (`SingleBuffer` or `BoundedBytes`).
    Verified(ChunkFilterScratch),
    /// Inspection proved that `hdf5-reader` 0.13.0 itself will fail to decode this region at
    /// runtime (e.g. an intersecting chunk enables an unsupported filter ID outside built-ins
    /// `1..=6` or invalid SZIP parameters, or the dataset header/layout/chunk index is malformed).
    ReaderUnsupported,
    /// At least one intersecting chunk enables a filter pipeline that `hdf5-reader` 0.13.0 can
    /// decode at runtime, but whose intermediate decompression buffer cannot be tightly bounded
    /// (e.g. active `SZIP -> SZIP` or `> 32` pipeline stages).
    ReaderDecodableUnbounded,
    /// The declared pipeline contains a stage whose unmasked scratch is unbounded, and the chunk
    /// index exceeded bounded inspection limits before every intersecting chunk's `filter_mask`
    /// and stored byte size could be verified.
    InspectionCapExceeded,
}

impl RegionFilterInspection {
    pub(super) const fn into_scratch_or_unbounded(self) -> ChunkFilterScratch {
        match self {
            Self::Verified(scratch) => scratch,
            Self::ReaderUnsupported
            | Self::ReaderDecodableUnbounded
            | Self::InspectionCapExceeded => ChunkFilterScratch::Unbounded,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChunkMaskClassification {
    Bounded(ChunkFilterScratch),
    ReaderUnsupported,
    ReaderDecodableUnbounded,
}

fn filter_encoded_size_bound(id: u16, n: usize) -> Option<usize> {
    Some(match id {
        // Mirrors `hdf5-reader` 0.13.0 `filters::encoded_size_bound`.
        FILTER_DEFLATE => n
            .saturating_add(n >> 12)
            .saturating_add(n >> 14)
            .saturating_add(n >> 25)
            .saturating_add(13),
        FILTER_FLETCHER32 => n.saturating_add(4),
        FILTER_SCALEOFFSET => n.saturating_add(22),
        FILTER_SHUFFLE | FILTER_NBIT => n,
        _ => return None,
    })
}

fn filter_decoded_size_bound(
    id: u16,
    input_bytes: usize,
    forward_limit: Option<usize>,
) -> Option<usize> {
    match id {
        // `fletcher32::verify_and_strip` verifies the trailing 4-byte checksum and allocates
        // `payload.to_vec()` of length `input.len() - 4` before `validate_output_limit` runs.
        FILTER_FLETCHER32 => Some(input_bytes.saturating_sub(4)),
        // `shuffle::unshuffle` allocates a single buffer of length `input.len()` before
        // `validate_output_limit` runs.
        FILTER_SHUFFLE => Some(input_bytes),
        // `deflate::decompress_bounded` reserves `limit.min(input.len() * 1032 + 64)` exact bytes
        // and `decompress_vec` never grows that `Vec<u8>`, bounding intermediate `[SZIP, DEFLATE]`
        // scratch whenever stored chunk byte sizes are verified.
        FILTER_DEFLATE => {
            let limit =
                forward_limit.map_or(HDF5_MAX_FILTER_OUTPUT, |n| n.min(HDF5_MAX_FILTER_OUTPUT));
            let stream_cap = input_bytes.saturating_mul(1032).saturating_add(64);
            Some(limit.min(stream_cap))
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StageScratchModel {
    SingleOutput,
    Szip {
        scanline_workspace_bytes: usize,
        interleaved_deinterleave: bool,
    },
}

fn filter_stage_scratch_model(filter: &FilterDescription) -> Option<StageScratchModel> {
    match filter.id {
        FILTER_DEFLATE | FILTER_SHUFFLE | FILTER_FLETCHER32 | FILTER_NBIT | FILTER_SCALEOFFSET => {
            Some(StageScratchModel::SingleOutput)
        }
        FILTER_SZIP => {
            // Mirror `hdf5-reader` 0.13.0 `filters/szip.rs` `Parameters::parse` and `Decoder::new`:
            // invalid client data fails before allocating; `Decoder` allocates a `Vec<u32>` scanline
            // workspace of `blocks_per_rsi * pixels_per_block` samples while `output` and any
            // previous filter output are live, then drops that workspace before `deinterleave`
            // allocates a second output buffer for 32- and 64-bit interleaved pixels.
            let &[_, pixels_per_block, bits_per_pixel, pixels_per_scanline] =
                filter.client_data.as_slice()
            else {
                return None;
            };
            if !(1..=32).contains(&pixels_per_block)
                || pixels_per_scanline == 0
                || pixels_per_scanline.div_ceil(pixels_per_block) > 4096
                || !matches!(bits_per_pixel, 1..=32 | 64)
            {
                return None;
            }
            let ppb = pixels_per_block as usize;
            let blocks_per_rsi = (pixels_per_scanline as usize).div_ceil(ppb);
            let scanline_workspace_bytes = blocks_per_rsi
                .saturating_mul(ppb)
                .saturating_mul(std::mem::size_of::<u32>());
            Some(StageScratchModel::Szip {
                scanline_workspace_bytes,
                interleaved_deinterleave: matches!(bits_per_pixel, 32 | 64),
            })
        }
        _ => None,
    }
}

fn classify_chunk_filter_scratch(
    filters: &[FilterDescription],
    filter_mask: u32,
    chunk_bytes: usize,
    stored_chunk_bytes: Option<usize>,
) -> ChunkMaskClassification {
    if filters.is_empty() {
        return ChunkMaskClassification::Bounded(ChunkFilterScratch::SingleBuffer);
    }
    if filters.len() > 32 {
        return ChunkMaskClassification::ReaderDecodableUnbounded;
    }
    let mut stage_models = [StageScratchModel::SingleOutput; 32];
    for (i, filter) in filters.iter().enumerate() {
        if (filter_mask & (1_u32 << i)) != 0 {
            continue;
        }
        let Some(model) = filter_stage_scratch_model(filter) else {
            return ChunkMaskClassification::ReaderUnsupported;
        };
        stage_models[i] = model;
    }

    let mut in_bound = stored_chunk_bytes;
    let mut prev_out = 0_usize;
    let mut peak = chunk_bytes;
    for i in (0..filters.len()).rev() {
        if (filter_mask & (1_u32 << i)) != 0 {
            continue;
        }
        let forward_out = filters[..i]
            .iter()
            .enumerate()
            .filter(|&(j, _)| (filter_mask & (1_u32 << j)) == 0)
            .try_fold(chunk_bytes, |n, (_, earlier)| {
                filter_encoded_size_bound(earlier.id, n)
            });
        let reverse_out =
            in_bound.and_then(|n| filter_decoded_size_bound(filters[i].id, n, forward_out));
        let stage_out = match (reverse_out, forward_out) {
            (Some(rev), _) => rev,
            (None, Some(fwd)) => fwd,
            (None, None) => return ChunkMaskClassification::ReaderDecodableUnbounded,
        };
        let stage_self_peak = match stage_models[i] {
            StageScratchModel::SingleOutput => stage_out,
            StageScratchModel::Szip {
                scanline_workspace_bytes,
                interleaved_deinterleave,
            } => {
                let decode_phase = stage_out.saturating_add(scanline_workspace_bytes);
                let deinterleave_phase = if interleaved_deinterleave {
                    stage_out.saturating_mul(2)
                } else {
                    stage_out
                };
                decode_phase.max(deinterleave_phase)
            }
        };
        let stage_peak = prev_out.saturating_add(stage_self_peak);
        peak = peak.max(stage_peak);
        prev_out = stage_out;
        in_bound = Some(stage_out);
    }
    let scratch = if peak <= chunk_bytes {
        ChunkFilterScratch::SingleBuffer
    } else {
        ChunkFilterScratch::BoundedBytes(peak)
    };
    ChunkMaskClassification::Bounded(scratch)
}

/// Compute the worst-case simultaneously live chunk scratch for `hdf5-reader` 0.13.0
/// `apply_pipeline_with_limit` given a chunk's `filter_mask` (where bit `i` set marks stage `i`
/// as skipped for that chunk) and optional stored on-disk chunk byte size.
#[cfg(test)]
pub(super) fn chunk_filter_scratch_for_stored_chunk(
    filters: &[FilterDescription],
    filter_mask: u32,
    chunk_bytes: usize,
    stored_chunk_bytes: Option<usize>,
) -> ChunkFilterScratch {
    match classify_chunk_filter_scratch(filters, filter_mask, chunk_bytes, stored_chunk_bytes) {
        ChunkMaskClassification::Bounded(scratch) => scratch,
        ChunkMaskClassification::ReaderUnsupported
        | ChunkMaskClassification::ReaderDecodableUnbounded => ChunkFilterScratch::Unbounded,
    }
}

#[cfg(test)]
pub(super) fn chunk_filter_scratch_for_mask(
    filters: &[FilterDescription],
    filter_mask: u32,
    chunk_bytes: usize,
) -> ChunkFilterScratch {
    chunk_filter_scratch_for_stored_chunk(filters, filter_mask, chunk_bytes, None)
}

/// Compute the worst-case simultaneously live chunk scratch when all declared filters are active
/// (`filter_mask == 0`) and no stored chunk size bound is supplied.
#[cfg(test)]
pub(super) fn chunk_filter_scratch_from_filters(
    filters: Option<&[FilterDescription]>,
    chunk_bytes: usize,
) -> ChunkFilterScratch {
    filters.map_or(ChunkFilterScratch::SingleBuffer, |f| {
        chunk_filter_scratch_for_mask(f, 0, chunk_bytes)
    })
}

fn is_stale_2d_chunk(offsets: &[u64], shape: &[u64], cy: u64, cx: u64) -> bool {
    offsets.len() == 2
        && offsets[0].is_multiple_of(cy)
        && offsets[1].is_multiple_of(cx)
        && (offsets[0] >= shape[0] || offsets[1] >= shape[1])
}

fn record_chunk_mask_and_size(
    max_stored_by_mask: &mut HashMap<u32, usize>,
    filter_mask: u32,
    raw_size: u64,
    chunk_bytes: usize,
) -> Result<(), ()> {
    let stored_bytes = if raw_size == 0 {
        chunk_bytes
    } else {
        usize::try_from(raw_size).map_err(|_| ())?
    };
    max_stored_by_mask
        .entry(filter_mask)
        .and_modify(|cur| *cur = (*cur).max(stored_bytes))
        .or_insert(stored_bytes);
    Ok(())
}

fn finalize_region_mask_scratch(
    max_stored_by_mask: &HashMap<u32, usize>,
    filters: &[FilterDescription],
    chunk_bytes: usize,
) -> RegionFilterInspection {
    let mut acc = ChunkFilterScratch::SingleBuffer;
    let mut saw_decodable_unbounded = false;
    for (&filter_mask, &max_stored) in max_stored_by_mask {
        match classify_chunk_filter_scratch(filters, filter_mask, chunk_bytes, Some(max_stored)) {
            ChunkMaskClassification::ReaderUnsupported => {
                return RegionFilterInspection::ReaderUnsupported;
            }
            ChunkMaskClassification::ReaderDecodableUnbounded => {
                saw_decodable_unbounded = true;
            }
            ChunkMaskClassification::Bounded(scratch) => {
                acc = acc.merge(scratch);
            }
        }
    }
    if saw_decodable_unbounded {
        RegionFilterInspection::ReaderDecodableUnbounded
    } else {
        RegionFilterInspection::Verified(acc)
    }
}

fn merge_entries_filter_scratch(
    entries: &[hdf5_reader::chunk_index::ChunkEntry],
    shape: &[u64],
    cy: u64,
    cx: u64,
    filters: &[FilterDescription],
    chunk_bytes: usize,
) -> RegionFilterInspection {
    let mut max_stored_by_mask = HashMap::<u32, usize>::new();
    for entry in entries {
        if is_stale_2d_chunk(&entry.offsets, shape, cy, cx) {
            continue;
        }
        if record_chunk_mask_and_size(
            &mut max_stored_by_mask,
            entry.filter_mask,
            entry.size,
            chunk_bytes,
        )
        .is_err()
        {
            return RegionFilterInspection::ReaderUnsupported;
        }
    }
    finalize_region_mask_scratch(&max_stored_by_mask, filters, chunk_bytes)
}

struct ParsedFixedArray {
    off_len: usize,
    offset_size: u8,
    is_filtered: bool,
    entry_size: usize,
    chunk_size_len: usize,
    page_bits: u8,
    num_entries: usize,
    after_fadb_hdr: u64,
}

fn parse_fixed_array_index(
    storage: &dyn hdf5_reader::Storage,
    address: u64,
    offset_size: u8,
    length_size: u8,
) -> Result<Option<ParsedFixedArray>, RegionFilterInspection> {
    let off_len = usize::from(offset_size);
    let len_len = usize::from(length_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) || !matches!(len_len, 1 | 2 | 4 | 8) {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let header_len = 8 + len_len + off_len + 4;
    let Ok(hdr) = storage.read_range(address, header_len) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    let bytes = hdr.as_ref();
    if &bytes[0..4] != b"FAHD" || bytes[4] != 0 {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let csum_off = 8 + len_len + off_len;
    let stored_csum = u32::from_le_bytes([
        bytes[csum_off],
        bytes[csum_off + 1],
        bytes[csum_off + 2],
        bytes[csum_off + 3],
    ]);
    if hdf5_reader::checksum::jenkins_lookup3(&bytes[..csum_off]) != stored_csum {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let is_filtered = bytes[5] == 1;
    let entry_size = usize::from(bytes[6]);
    if entry_size < off_len {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let chunk_size_len = if is_filtered {
        let Some(csl) = entry_size
            .checked_sub(off_len)
            .and_then(|rem| rem.checked_sub(4))
            .filter(|&csl| (1..=8).contains(&csl))
        else {
            return Err(RegionFilterInspection::ReaderUnsupported);
        };
        csl
    } else {
        0
    };
    let page_bits = bytes[7];
    let Some(num_entries_u64) = read_le_uint(&bytes[8..8 + len_len]) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    let Some(dblk_addr) = read_le_uint(&bytes[8 + len_len..csum_off]) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    if is_undefined_hdf5_offset(dblk_addr, offset_size) {
        return Ok(None);
    }
    let Ok(num_entries) = usize::try_from(num_entries_u64) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };

    let block_header_len = 6 + off_len;
    let Ok(fadb_hdr) = storage.read_range(dblk_addr, block_header_len) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    let fadb_bytes = fadb_hdr.as_ref();
    if &fadb_bytes[0..4] != b"FADB" || fadb_bytes[4] != 0 {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let Some(after_fadb_hdr) = dblk_addr.checked_add(block_header_len as u64) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };

    Ok(Some(ParsedFixedArray {
        off_len,
        offset_size,
        is_filtered,
        entry_size,
        chunk_size_len,
        page_bits,
        num_entries,
        after_fadb_hdr,
    }))
}

fn scan_fixed_array_entries(
    raw_bytes: &[u8],
    fa: &ParsedFixedArray,
    chunk_bytes: usize,
    max_stored_by_mask: &mut HashMap<u32, usize>,
) -> Result<(), ()> {
    for raw_entry in raw_bytes.chunks_exact(fa.entry_size) {
        let addr = read_le_uint(&raw_entry[..fa.off_len]).ok_or(())?;
        if is_undefined_hdf5_offset(addr, fa.offset_size) {
            continue;
        }
        let (raw_size, filter_mask) = if fa.is_filtered {
            let sz =
                read_le_uint(&raw_entry[fa.off_len..fa.off_len + fa.chunk_size_len]).ok_or(())?;
            let fm_off = fa.off_len + fa.chunk_size_len;
            let fm = u32::from_le_bytes([
                raw_entry[fm_off],
                raw_entry[fm_off + 1],
                raw_entry[fm_off + 2],
                raw_entry[fm_off + 3],
            ]);
            (sz, fm)
        } else {
            (0, 0)
        };
        record_chunk_mask_and_size(max_stored_by_mask, filter_mask, raw_size, chunk_bytes)?;
    }
    Ok(())
}

fn scan_fixed_array_linear_range(
    storage: &dyn hdf5_reader::Storage,
    fa: &ParsedFixedArray,
    start_idx: usize,
    count: usize,
    chunk_bytes: usize,
    cached_bitmap_byte: &mut Option<(usize, u8)>,
    max_stored_by_mask: &mut HashMap<u32, usize>,
) -> Result<(), ()> {
    const MAX_SLICE_ENTRIES: usize = 4096;
    let end_idx = start_idx
        .checked_add(count)
        .filter(|&e| e <= fa.num_entries)
        .ok_or(())?;
    let entries_per_page = if fa.page_bits == 0 {
        None
    } else {
        1_usize
            .checked_shl(u32::from(fa.page_bits))
            .filter(|&per_page| fa.num_entries > per_page)
    };

    if let Some(per_page) = entries_per_page {
        let num_pages = fa.num_entries.div_ceil(per_page);
        let bitmap_bytes = num_pages.div_ceil(8);
        let pages_start = bitmap_bytes
            .checked_add(4)
            .and_then(|n| u64::try_from(n).ok())
            .and_then(|n| fa.after_fadb_hdr.checked_add(n))
            .filter(|&s| s <= storage.len())
            .ok_or(())?;
        let page_stride = per_page
            .checked_mul(fa.entry_size)
            .and_then(|n| n.checked_add(4))
            .and_then(|n| u64::try_from(n).ok())
            .ok_or(())?;

        let mut cur = start_idx;
        while cur < end_idx {
            let page_idx = cur / per_page;
            let within_start = cur % per_page;
            let entries_in_page =
                if page_idx + 1 == num_pages && !fa.num_entries.is_multiple_of(per_page) {
                    fa.num_entries % per_page
                } else {
                    per_page
                };
            let take = (end_idx - cur)
                .min(entries_in_page - within_start)
                .min(MAX_SLICE_ENTRIES);
            let byte_idx = page_idx / 8;
            let bval = match *cached_bitmap_byte {
                Some((idx, val)) if idx == byte_idx => val,
                _ => {
                    let b = storage
                        .read_range(fa.after_fadb_hdr + byte_idx as u64, 1)
                        .map_err(|_| ())?;
                    let val = b.as_ref()[0];
                    *cached_bitmap_byte = Some((byte_idx, val));
                    val
                }
            };
            if (bval & (0x80 >> (page_idx % 8))) != 0 {
                let seg_off = (page_idx as u64)
                    .checked_mul(page_stride)
                    .and_then(|p| pages_start.checked_add(p))
                    .and_then(|p| {
                        within_start
                            .checked_mul(fa.entry_size)
                            .and_then(|w| u64::try_from(w).ok())
                            .and_then(|w| p.checked_add(w))
                    })
                    .ok_or(())?;
                let seg_len = take.checked_mul(fa.entry_size).ok_or(())?;
                let seg_buf = storage.read_range(seg_off, seg_len).map_err(|_| ())?;
                scan_fixed_array_entries(seg_buf.as_ref(), fa, chunk_bytes, max_stored_by_mask)?;
            }
            cur += take;
        }
    } else {
        let mut cur = start_idx;
        while cur < end_idx {
            let take = (end_idx - cur).min(MAX_SLICE_ENTRIES);
            let slice_off = cur
                .checked_mul(fa.entry_size)
                .and_then(|o| u64::try_from(o).ok())
                .and_then(|o| fa.after_fadb_hdr.checked_add(o))
                .ok_or(())?;
            let slice_len = take.checked_mul(fa.entry_size).ok_or(())?;
            let slice_buf = storage.read_range(slice_off, slice_len).map_err(|_| ())?;
            scan_fixed_array_entries(slice_buf.as_ref(), fa, chunk_bytes, max_stored_by_mask)?;
            cur += take;
        }
    }
    Ok(())
}

fn parse_checked_fixed_array(
    storage: &dyn hdf5_reader::Storage,
    address: u64,
    offset_size: u8,
    length_size: u8,
    expected_entries: Option<usize>,
) -> Result<Option<ParsedFixedArray>, RegionFilterInspection> {
    let Some(expected) = expected_entries else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    let Some(fa) = parse_fixed_array_index(storage, address, offset_size, length_size)? else {
        return Ok(None);
    };
    if fa.num_entries != expected {
        return Err(RegionFilterInspection::ReaderDecodableUnbounded);
    }
    Ok(Some(fa))
}

#[allow(clippy::too_many_arguments)]
fn inspect_fixed_array_region_filter_scratch_2d(
    storage: &dyn hdf5_reader::Storage,
    address: u64,
    offset_size: u8,
    length_size: u8,
    shape: &[u64],
    cy: u64,
    cx: u64,
    first_chunk: [u64; 2],
    last_chunk: [u64; 2],
    filters: &[FilterDescription],
    chunk_bytes: usize,
) -> RegionFilterInspection {
    let chunks_per_col = shape[0].div_ceil(cy);
    let chunks_per_row = shape[1].div_ceil(cx);
    let expected_entries = chunks_per_col
        .checked_mul(chunks_per_row)
        .and_then(|n| usize::try_from(n).ok());
    let fa = match parse_checked_fixed_array(
        storage,
        address,
        offset_size,
        length_size,
        expected_entries,
    ) {
        Ok(Some(fa)) => fa,
        Ok(None) => return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
        Err(failed) => return failed,
    };
    let Some(max_linear_u64) = last_chunk[0]
        .checked_mul(chunks_per_row)
        .and_then(|r| r.checked_add(last_chunk[1]))
    else {
        return RegionFilterInspection::ReaderUnsupported;
    };
    let Ok(max_linear) = usize::try_from(max_linear_u64) else {
        return RegionFilterInspection::ReaderUnsupported;
    };
    if max_linear >= fa.num_entries {
        return RegionFilterInspection::ReaderUnsupported;
    }
    let Ok(run_cols) = usize::try_from(last_chunk[1] - first_chunk[1] + 1) else {
        return RegionFilterInspection::ReaderUnsupported;
    };

    let mut max_stored_by_mask = HashMap::<u32, usize>::new();
    let mut cached_bitmap_byte: Option<(usize, u8)> = None;
    for cr in first_chunk[0]..=last_chunk[0] {
        let row_start =
            usize::try_from(cr * chunks_per_row + first_chunk[1]).expect("checked <= max_linear");
        if scan_fixed_array_linear_range(
            storage,
            &fa,
            row_start,
            run_cols,
            chunk_bytes,
            &mut cached_bitmap_byte,
            &mut max_stored_by_mask,
        )
        .is_err()
        {
            return RegionFilterInspection::ReaderUnsupported;
        }
    }

    finalize_region_mask_scratch(&max_stored_by_mask, filters, chunk_bytes)
}

enum BTreeWalkOutcome {
    Verified {
        primary: RegionFilterInspection,
        secondary: Option<RegionFilterInspection>,
        total_records: usize,
        call_fixed_bytes: usize,
    },
    Failed(RegionFilterInspection),
}

fn walk_btree_v1_chunks(
    storage: &dyn hdf5_reader::Storage,
    root_address: u64,
    offset_size: u8,
    ndims: usize,
    max_nodes: usize,
    max_records: usize,
    mut on_leaf: impl FnMut(u64, u32, &[u64]) -> Result<(), ()>,
) -> Result<(usize, usize), RegionFilterInspection> {
    let off_len = usize::from(offset_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) || !(1..=2).contains(&ndims) {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    if is_undefined_hdf5_offset(root_address, offset_size) {
        return Ok((0, 0));
    }
    let header_len = 8 + 2 * off_len;
    let key_size = 8 + 8 * (ndims + 1);
    let entry_stride = key_size + off_len;
    let mut seen = HashSet::new();
    seen.insert(root_address);
    let mut stack = vec![(root_address, 0_usize)];
    let mut total_records = 0_usize;
    let mut max_depth = 0_usize;
    let mut max_node_len = 0_usize;

    while let Some((addr, depth)) = stack.pop() {
        let Ok(hdr_buf) = storage.read_range(addr, header_len) else {
            return Err(RegionFilterInspection::ReaderUnsupported);
        };
        let hdr = hdr_buf.as_ref();
        if &hdr[0..4] != b"TREE" || hdr[4] != 1 {
            return Err(RegionFilterInspection::ReaderUnsupported);
        }
        let level = hdr[5];
        let entries_used = usize::from(u16::from_le_bytes([hdr[6], hdr[7]]));
        let Some(node_len) = entries_used
            .checked_add(1)
            .and_then(|k| k.checked_mul(key_size))
            .and_then(|kb| {
                let cb = entries_used.checked_mul(off_len)?;
                header_len.checked_add(kb)?.checked_add(cb)
            })
        else {
            return Err(RegionFilterInspection::ReaderUnsupported);
        };
        if u64::try_from(node_len)
            .ok()
            .and_then(|len_u64| addr.checked_add(len_u64))
            .is_none_or(|end| end > storage.len())
        {
            return Err(RegionFilterInspection::ReaderUnsupported);
        }
        if node_len > MAX_INSPECT_AUX_BYTES {
            return Err(RegionFilterInspection::InspectionCapExceeded);
        }
        max_depth = max_depth.max(depth);
        max_node_len = max_node_len.max(node_len);

        if level == 0 {
            let Some(next_total) = total_records.checked_add(entries_used) else {
                return Err(RegionFilterInspection::InspectionCapExceeded);
            };
            total_records = next_total;
            if total_records > max_records {
                return Err(RegionFilterInspection::InspectionCapExceeded);
            }
            let Ok(node_buf) = storage.read_range(addr, node_len) else {
                return Err(RegionFilterInspection::ReaderUnsupported);
            };
            let node_bytes = node_buf.as_ref();
            for i in 0..entries_used {
                let key_off = header_len + i * entry_stride;
                let chunk_size = u64::from(u32::from_le_bytes([
                    node_bytes[key_off],
                    node_bytes[key_off + 1],
                    node_bytes[key_off + 2],
                    node_bytes[key_off + 3],
                ]));
                let filter_mask = u32::from_le_bytes([
                    node_bytes[key_off + 4],
                    node_bytes[key_off + 5],
                    node_bytes[key_off + 6],
                    node_bytes[key_off + 7],
                ]);
                let mut offs = [0_u64; 2];
                for (d, slot) in offs[..ndims].iter_mut().enumerate() {
                    let pos = key_off + 8 + d * 8;
                    *slot = u64::from_le_bytes(
                        node_bytes[pos..pos + 8]
                            .try_into()
                            .expect("8-byte v1 key offset"),
                    );
                }
                if on_leaf(chunk_size, filter_mask, &offs[..ndims]).is_err() {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                }
            }
        } else {
            let Ok(node_buf) = storage.read_range(addr, node_len) else {
                return Err(RegionFilterInspection::ReaderUnsupported);
            };
            let node_bytes = node_buf.as_ref();
            for i in 0..entries_used {
                let child_off = header_len + (i + 1) * key_size + i * off_len;
                let Some(child_addr) = read_le_uint(&node_bytes[child_off..child_off + off_len])
                else {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                };
                if is_undefined_hdf5_offset(child_addr, offset_size) {
                    continue;
                }
                if !seen.insert(child_addr) {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                }
                if depth + 1 > MAX_BTREE_V1_INSPECT_DEPTH || seen.len() > max_nodes {
                    return Err(RegionFilterInspection::InspectionCapExceeded);
                }
                stack.push((child_addr, depth + 1));
            }
        }
    }

    let stack_bytes = max_depth
        .saturating_add(1)
        .saturating_mul(max_node_len)
        .saturating_mul(3);
    let visited_bytes = seen.len().saturating_mul(32);
    Ok((total_records, stack_bytes.saturating_add(visited_bytes)))
}

#[allow(clippy::too_many_arguments)]
fn inspect_btree_v1_regions_2d(
    storage: &dyn hdf5_reader::Storage,
    root_address: u64,
    offset_size: u8,
    shape: &[u64],
    cy: u64,
    cx: u64,
    primary_bounds: ([u64; 2], [u64; 2]),
    secondary_bounds: Option<([u64; 2], [u64; 2])>,
    filters: &[FilterDescription],
    chunk_bytes: usize,
    max_nodes: usize,
    max_records: usize,
) -> BTreeWalkOutcome {
    let mut primary_masks = HashMap::<u32, usize>::new();
    let mut secondary_masks = HashMap::<u32, usize>::new();
    let (p_first, p_last) = primary_bounds;
    match walk_btree_v1_chunks(
        storage,
        root_address,
        offset_size,
        2,
        max_nodes,
        max_records,
        |chunk_size, filter_mask, offs| {
            let off_y = offs[0];
            let off_x = offs[1];
            if is_stale_2d_chunk(&[off_y, off_x], shape, cy, cx) {
                return Ok(());
            }
            let cy_idx = off_y / cy;
            let cx_idx = off_x / cx;
            if cy_idx >= p_first[0]
                && cy_idx <= p_last[0]
                && cx_idx >= p_first[1]
                && cx_idx <= p_last[1]
            {
                record_chunk_mask_and_size(
                    &mut primary_masks,
                    filter_mask,
                    chunk_size,
                    chunk_bytes,
                )?;
            }
            if let Some((s_first, s_last)) = secondary_bounds {
                if cy_idx >= s_first[0]
                    && cy_idx <= s_last[0]
                    && cx_idx >= s_first[1]
                    && cx_idx <= s_last[1]
                {
                    record_chunk_mask_and_size(
                        &mut secondary_masks,
                        filter_mask,
                        chunk_size,
                        chunk_bytes,
                    )?;
                }
            }
            Ok(())
        },
    ) {
        Ok((total_records, call_fixed_bytes)) => BTreeWalkOutcome::Verified {
            primary: finalize_region_mask_scratch(&primary_masks, filters, chunk_bytes),
            secondary: secondary_bounds
                .map(|_| finalize_region_mask_scratch(&secondary_masks, filters, chunk_bytes)),
            total_records,
            call_fixed_bytes,
        },
        Err(failed) => BTreeWalkOutcome::Failed(failed),
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect_btree_v1_region_filter_scratch_2d(
    storage: &dyn hdf5_reader::Storage,
    root_address: u64,
    offset_size: u8,
    shape: &[u64],
    cy: u64,
    cx: u64,
    first_chunk: [u64; 2],
    last_chunk: [u64; 2],
    filters: &[FilterDescription],
    chunk_bytes: usize,
) -> RegionFilterInspection {
    match inspect_btree_v1_regions_2d(
        storage,
        root_address,
        offset_size,
        shape,
        cy,
        cx,
        (first_chunk, last_chunk),
        None,
        filters,
        chunk_bytes,
        MAX_BOUNDED_BTREE_V1_NODES,
        MAX_INSPECTED_CHUNK_RECORDS,
    ) {
        BTreeWalkOutcome::Verified { primary, .. } | BTreeWalkOutcome::Failed(primary) => primary,
    }
}

fn btree_v2_num_records_size(max_records: u64) -> usize {
    (max_records.max(1).ilog2() / 8 + 1) as usize
}

fn btree_v2_max_leaf_records(node_size: u32, record_size: u16) -> u64 {
    let overhead = 10_u32;
    if node_size <= overhead || record_size == 0 {
        return 0;
    }
    u64::from((node_size - overhead) / u32::from(record_size))
}

fn btree_v2_max_internal_records(node_size: u32, record_size: u16, pointer_size: u64) -> u64 {
    let reserved = 10 + pointer_size;
    if u64::from(node_size) <= reserved || record_size == 0 {
        return 0;
    }
    (u64::from(node_size) - reserved) / (u64::from(record_size) + pointer_size)
}

fn btree_v2_child_count_sizes(
    header: &hdf5_reader::btree_v2::BTreeV2Header,
    offset_size: u8,
    depth: u16,
) -> (usize, usize) {
    let leaf_records = btree_v2_max_leaf_records(header.node_size, header.record_size);
    let child_size = btree_v2_num_records_size(leaf_records);
    let mut subtree_records = leaf_records;
    let mut total_size = 0;
    for _ in 1..depth {
        let pointer_size = u64::from(offset_size) + (child_size + total_size) as u64;
        let records =
            btree_v2_max_internal_records(header.node_size, header.record_size, pointer_size);
        subtree_records = (records + 1)
            .saturating_mul(subtree_records)
            .saturating_add(records);
        total_size = btree_v2_num_records_size(subtree_records);
    }
    (child_size, total_size)
}

#[allow(clippy::too_many_arguments)]
fn walk_btree_v2_chunks(
    storage: &dyn hdf5_reader::Storage,
    btree_address: u64,
    offset_size: u8,
    length_size: u8,
    ndims: usize,
    max_nodes: usize,
    max_records: usize,
    mut on_record: impl FnMut(u64, u32, &[u8]) -> Result<(), ()>,
) -> Result<(usize, usize), RegionFilterInspection> {
    let off_len = usize::from(offset_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) || !(1..=2).contains(&ndims) {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let Ok(bthd) = hdf5_reader::btree_v2::BTreeV2Header::parse_at_storage(
        storage,
        btree_address,
        offset_size,
        length_size,
    ) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    if is_undefined_hdf5_offset(bthd.root_node_address, offset_size)
        || bthd.total_records == 0
        || bthd.num_records_in_root == 0
    {
        return Ok((0, 0));
    }
    if bthd.depth > MAX_BTREE_V2_INSPECT_DEPTH {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let Ok(node_size) = usize::try_from(bthd.node_size) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    if node_size < 10 {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let aux_bytes = usize::from(bthd.depth)
        .saturating_add(1)
        .saturating_mul(node_size);
    if bthd.total_records > max_records as u64 || aux_bytes > MAX_INSPECT_AUX_BYTES {
        return Err(RegionFilterInspection::InspectionCapExceeded);
    }
    let record_size = usize::from(bthd.record_size);
    let chunk_size_len = match bthd.btree_type {
        10 => {
            let Some(off_bytes) = record_size.checked_sub(off_len) else {
                return Err(RegionFilterInspection::ReaderUnsupported);
            };
            if off_bytes / 8 != ndims || (ndims == 1 && off_bytes != 8) {
                return Err(RegionFilterInspection::ReaderUnsupported);
            }
            0
        }
        11 => {
            let Some(csl) = record_size
                .checked_sub(off_len + 4 + 8 * ndims)
                .filter(|&n| (1..=8).contains(&n))
            else {
                return Err(RegionFilterInspection::ReaderUnsupported);
            };
            csl
        }
        _ if ndims == 1 => return Err(RegionFilterInspection::ReaderUnsupported),
        _ => 0,
    };

    let mut seen = HashSet::new();
    seen.insert(bthd.root_node_address);
    let mut stack = vec![(bthd.root_node_address, bthd.num_records_in_root, bthd.depth)];
    let mut total_records = 0_usize;

    while let Some((addr, num_rec, depth)) = stack.pop() {
        let Ok(node_buf) = storage.read_range(addr, node_size) else {
            return Err(RegionFilterInspection::ReaderUnsupported);
        };
        let bytes = node_buf.as_ref();
        let expected_sig = if depth == 0 { b"BTLF" } else { b"BTIN" };
        if &bytes[0..4] != expected_sig || bytes[4] != 0 || bytes[5] != bthd.btree_type {
            return Err(RegionFilterInspection::ReaderUnsupported);
        }
        let num_rec_usize = usize::from(num_rec);
        let Some(records_end) = num_rec_usize
            .checked_mul(record_size)
            .and_then(|n| 6_usize.checked_add(n))
        else {
            return Err(RegionFilterInspection::ReaderUnsupported);
        };
        let (compact_end, child_meta) = if depth == 0 {
            (records_end, None)
        } else {
            let (nrec_bytes, total_nrec_bytes) =
                btree_v2_child_count_sizes(&bthd, offset_size, depth);
            if !(1..=8).contains(&nrec_bytes) || (depth > 1 && !(1..=8).contains(&total_nrec_bytes))
            {
                return Err(RegionFilterInspection::ReaderUnsupported);
            }
            let child_entry_len =
                off_len + nrec_bytes + if depth > 1 { total_nrec_bytes } else { 0 };
            let num_children = num_rec_usize + 1;
            let Some(end) = num_children
                .checked_mul(child_entry_len)
                .and_then(|n| records_end.checked_add(n))
            else {
                return Err(RegionFilterInspection::ReaderUnsupported);
            };
            (end, Some((nrec_bytes, child_entry_len, num_children)))
        };
        let Some(csum_end) = compact_end.checked_add(4).filter(|&end| end <= node_size) else {
            return Err(RegionFilterInspection::ReaderUnsupported);
        };
        let stored_csum = u32::from_le_bytes(
            bytes[compact_end..csum_end]
                .try_into()
                .expect("4-byte B-tree v2 node checksum"),
        );
        if hdf5_reader::checksum::jenkins_lookup3(&bytes[..compact_end]) != stored_csum {
            return Err(RegionFilterInspection::ReaderUnsupported);
        }
        let Some(next_total) = total_records.checked_add(num_rec_usize) else {
            return Err(RegionFilterInspection::InspectionCapExceeded);
        };
        total_records = next_total;
        if total_records > max_records {
            return Err(RegionFilterInspection::InspectionCapExceeded);
        }

        if matches!(bthd.btree_type, 10 | 11) {
            for rec in bytes[6..records_end].chunks_exact(record_size) {
                let (raw_size, filter_mask, off_pos) = if bthd.btree_type == 10 {
                    (0_u64, 0_u32, off_len)
                } else {
                    let Some(sz) = read_le_uint(&rec[off_len..off_len + chunk_size_len]) else {
                        return Err(RegionFilterInspection::ReaderUnsupported);
                    };
                    let fm_off = off_len + chunk_size_len;
                    let fm = u32::from_le_bytes([
                        rec[fm_off],
                        rec[fm_off + 1],
                        rec[fm_off + 2],
                        rec[fm_off + 3],
                    ]);
                    (sz, fm, fm_off + 4)
                };
                if on_record(raw_size, filter_mask, &rec[off_pos..off_pos + 8 * ndims]).is_err() {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                }
            }
        }

        if let Some((nrec_bytes, child_entry_len, num_children)) = child_meta {
            for c in 0..num_children {
                let entry_off = records_end + c * child_entry_len;
                let entry = &bytes[entry_off..entry_off + child_entry_len];
                let Some(child_addr) = read_le_uint(&entry[..off_len]) else {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                };
                let Some(child_nrec) = read_le_uint(&entry[off_len..off_len + nrec_bytes]) else {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                };
                if is_undefined_hdf5_offset(child_addr, offset_size) {
                    continue;
                }
                if !seen.insert(child_addr) {
                    return Err(RegionFilterInspection::ReaderUnsupported);
                }
                if seen.len() > max_nodes {
                    return Err(RegionFilterInspection::InspectionCapExceeded);
                }
                stack.push((child_addr, child_nrec as u16, depth - 1));
            }
        }
    }

    let declared_total = usize::try_from(bthd.total_records).unwrap_or(total_records);
    let effective_records = total_records.max(declared_total);
    let visited_bytes = seen
        .len()
        .max(effective_records.saturating_add(1))
        .saturating_mul(32);
    Ok((
        effective_records,
        aux_bytes.saturating_mul(4).saturating_add(visited_bytes),
    ))
}

#[allow(clippy::too_many_arguments)]
fn inspect_btree_v2_regions_2d(
    storage: &dyn hdf5_reader::Storage,
    btree_address: u64,
    offset_size: u8,
    length_size: u8,
    shape: &[u64],
    cy: u64,
    cx: u64,
    primary_bounds: ([u64; 2], [u64; 2]),
    secondary_bounds: Option<([u64; 2], [u64; 2])>,
    filters: &[FilterDescription],
    chunk_bytes: usize,
    max_nodes: usize,
    max_records: usize,
) -> BTreeWalkOutcome {
    let mut primary_masks = HashMap::<u32, usize>::new();
    let mut secondary_masks = HashMap::<u32, usize>::new();
    let (p_first, p_last) = primary_bounds;
    match walk_btree_v2_chunks(
        storage,
        btree_address,
        offset_size,
        length_size,
        2,
        max_nodes,
        max_records,
        |raw_size, filter_mask, off_slice| {
            let scaled_y =
                u64::from_le_bytes(off_slice[..8].try_into().expect("8-byte v2 scaled y"));
            let scaled_x =
                u64::from_le_bytes(off_slice[8..16].try_into().expect("8-byte v2 scaled x"));
            let (Some(off_y), Some(off_x)) = (scaled_y.checked_mul(cy), scaled_x.checked_mul(cx))
            else {
                return Err(());
            };
            if is_stale_2d_chunk(&[off_y, off_x], shape, cy, cx) {
                return Ok(());
            }
            if scaled_y >= p_first[0]
                && scaled_y <= p_last[0]
                && scaled_x >= p_first[1]
                && scaled_x <= p_last[1]
            {
                record_chunk_mask_and_size(&mut primary_masks, filter_mask, raw_size, chunk_bytes)?;
            }
            if let Some((s_first, s_last)) = secondary_bounds {
                if scaled_y >= s_first[0]
                    && scaled_y <= s_last[0]
                    && scaled_x >= s_first[1]
                    && scaled_x <= s_last[1]
                {
                    record_chunk_mask_and_size(
                        &mut secondary_masks,
                        filter_mask,
                        raw_size,
                        chunk_bytes,
                    )?;
                }
            }
            Ok(())
        },
    ) {
        Ok((total_records, call_fixed_bytes)) => BTreeWalkOutcome::Verified {
            primary: finalize_region_mask_scratch(&primary_masks, filters, chunk_bytes),
            secondary: secondary_bounds
                .map(|_| finalize_region_mask_scratch(&secondary_masks, filters, chunk_bytes)),
            total_records,
            call_fixed_bytes,
        },
        Err(failed) => BTreeWalkOutcome::Failed(failed),
    }
}

fn parse_ea_max_dblk_page_bits(
    storage: &dyn hdf5_reader::Storage,
    address: u64,
    offset_size: u8,
    length_size: u8,
) -> Result<u8, RegionFilterInspection> {
    let off_len = usize::from(offset_size);
    let len_len = usize::from(length_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) || !matches!(len_len, 1 | 2 | 4 | 8) {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    let ea_hdr_len = 12 + 6 * len_len + off_len + 4;
    let Ok(ea_hdr) = storage.read_range(address, ea_hdr_len) else {
        return Err(RegionFilterInspection::ReaderUnsupported);
    };
    let hdr_bytes = ea_hdr.as_ref();
    let csum_off = ea_hdr_len - 4;
    let stored_csum = u32::from_le_bytes([
        hdr_bytes[csum_off],
        hdr_bytes[csum_off + 1],
        hdr_bytes[csum_off + 2],
        hdr_bytes[csum_off + 3],
    ]);
    if &hdr_bytes[0..4] != b"EAHD"
        || hdr_bytes[4] != 0
        || hdr_bytes[7] > 64
        || hdf5_reader::checksum::jenkins_lookup3(&hdr_bytes[..csum_off]) != stored_csum
    {
        return Err(RegionFilterInspection::ReaderUnsupported);
    }
    Ok(hdr_bytes[11])
}

fn extensible_array_max_linear_index_2d(
    shape: &[u64],
    cy: u64,
    cx: u64,
    max_dims: Option<&[u64]>,
    last_chunk: [u64; 2],
) -> u64 {
    let counts = [shape[0].div_ceil(cy), shape[1].div_ceil(cx)];
    let max_dims = max_dims.filter(|md| md.len() == 2);
    let unlimited = max_dims
        .and_then(|md| md.iter().position(|&d| d == u64::MAX))
        .unwrap_or(0);
    let other = 1 - unlimited;
    let other_chunk = if other == 0 { cy } else { cx };
    let other_max_count = match max_dims {
        Some(md) if md[other] != u64::MAX => md[other].div_ceil(other_chunk).max(counts[other]),
        _ => counts[other],
    };
    last_chunk[unlimited]
        .saturating_mul(other_max_count)
        .saturating_add(last_chunk[other])
}

/// Inspect the stored chunks intersecting `[y0, y1) x [x0, x1)` within single-region inspection
/// limits (`MAX_INSPECTED_CHUNK_RECORDS`), distinguishing verified bounds, active reader-failing
/// filters (`ReaderUnsupported`), active reader-decodable unbounded pipelines
/// (`ReaderDecodableUnbounded`), and unverified inspection-cap hits (`InspectionCapExceeded`).
pub(super) fn inspect_dataset_region_chunk_filter_scratch(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> RegionFilterInspection {
    let Some(chunks) = dataset.chunks() else {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    };
    let shape = dataset.shape();
    if chunks.len() != 2 || shape.len() != 2 {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    }
    if chunks[0] == 0 || chunks[1] == 0 {
        return RegionFilterInspection::ReaderUnsupported;
    }
    let cy_u64 = u64::from(chunks[0]);
    let cx_u64 = u64::from(chunks[1]);
    let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX);
    let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX);
    let chunk_bytes = cy.saturating_mul(cx).saturating_mul(elem_size);

    let Ok(header) = file.get_or_parse_header(dataset.address()) else {
        return RegionFilterInspection::ReaderUnsupported;
    };
    let layout = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::DataLayout(dl) => Some(&dl.layout),
        _ => None,
    });
    let Some(DataLayout::Chunked {
        address,
        chunk_indexing,
        ..
    }) = layout
    else {
        return RegionFilterInspection::ReaderUnsupported;
    };

    let sb = file.superblock();
    if is_undefined_hdf5_offset(*address, sb.offset_size) {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    }

    if y0 >= y1 || x0 >= x1 || shape.contains(&0) {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    }
    let y0_u64 = u64::try_from(y0).unwrap_or(u64::MAX);
    let x0_u64 = u64::try_from(x0).unwrap_or(u64::MAX);
    let y1_u64 = u64::try_from(y1).unwrap_or(u64::MAX).min(shape[0]);
    let x1_u64 = u64::try_from(x1).unwrap_or(u64::MAX).min(shape[1]);
    if y0_u64 >= y1_u64 || x0_u64 >= x1_u64 {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    }

    if matches!(chunk_indexing, Some(ChunkIndexing::FixedArray { .. })) {
        let expected_entries = shape[0]
            .div_ceil(cy_u64)
            .checked_mul(shape[1].div_ceil(cx_u64))
            .and_then(|n| usize::try_from(n).ok());
        match parse_checked_fixed_array(
            file.storage(),
            *address,
            sb.offset_size,
            sb.length_size,
            expected_entries,
        ) {
            Ok(Some(_)) => {}
            Ok(None) => return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
            Err(failed) => return failed,
        }
    }

    let pipeline = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::FilterPipeline(fp) => Some(fp.filters.as_slice()),
        _ => None,
    });
    let Some(filters) = pipeline.filter(|f| !f.is_empty()) else {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    };
    // `Shuffle` and `Fletcher32` in `hdf5-reader` 0.13.0 allocate output buffers directly from
    // stored input bytes before `validate_output_limit` runs, whereas `DEFLATE`, `SZIP`, `NBit`,
    // and `ScaleOffset` enforce `stage_limit` before allocating. Never treat a pipeline containing
    // `Shuffle` or `Fletcher32` as verified without inspecting stored chunk sizes.
    let pipeline_enforces_limit_before_alloc = !filters
        .iter()
        .any(|f| matches!(f.id, FILTER_FLETCHER32 | FILTER_SHUFFLE));
    let unmasked = classify_chunk_filter_scratch(filters, 0, chunk_bytes, None);
    if pipeline_enforces_limit_before_alloc
        && unmasked == ChunkMaskClassification::Bounded(ChunkFilterScratch::SingleBuffer)
    {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    }

    let first_chunk = [y0_u64 / cy_u64, x0_u64 / cx_u64];
    let last_chunk = [(y1_u64 - 1) / cy_u64, (x1_u64 - 1) / cx_u64];
    let region_chunks_u64 =
        (last_chunk[0] - first_chunk[0] + 1).saturating_mul(last_chunk[1] - first_chunk[1] + 1);

    let outcome = match chunk_indexing {
        Some(ChunkIndexing::SingleChunk {
            filtered_size,
            filters: filter_mask,
        }) => {
            let stored_bytes = if *filtered_size == 0 {
                chunk_bytes
            } else {
                let Ok(sz) = usize::try_from(*filtered_size) else {
                    return RegionFilterInspection::ReaderUnsupported;
                };
                sz
            };
            match classify_chunk_filter_scratch(
                filters,
                *filter_mask,
                chunk_bytes,
                Some(stored_bytes),
            ) {
                ChunkMaskClassification::Bounded(scratch) => {
                    RegionFilterInspection::Verified(scratch)
                }
                ChunkMaskClassification::ReaderUnsupported => {
                    RegionFilterInspection::ReaderUnsupported
                }
                ChunkMaskClassification::ReaderDecodableUnbounded => {
                    RegionFilterInspection::ReaderDecodableUnbounded
                }
            }
        }
        Some(ChunkIndexing::Implicit) => {
            match classify_chunk_filter_scratch(filters, 0, chunk_bytes, Some(chunk_bytes)) {
                ChunkMaskClassification::Bounded(scratch) => {
                    RegionFilterInspection::Verified(scratch)
                }
                ChunkMaskClassification::ReaderUnsupported => {
                    RegionFilterInspection::ReaderUnsupported
                }
                ChunkMaskClassification::ReaderDecodableUnbounded => {
                    RegionFilterInspection::ReaderDecodableUnbounded
                }
            }
        }
        Some(ChunkIndexing::FixedArray { .. }) => {
            if region_chunks_u64 > MAX_INSPECTED_CHUNK_RECORDS as u64 {
                RegionFilterInspection::InspectionCapExceeded
            } else {
                inspect_fixed_array_region_filter_scratch_2d(
                    file.storage(),
                    *address,
                    sb.offset_size,
                    sb.length_size,
                    shape,
                    cy_u64,
                    cx_u64,
                    first_chunk,
                    last_chunk,
                    filters,
                    chunk_bytes,
                )
            }
        }
        Some(ChunkIndexing::BTreeV2) => match inspect_btree_v2_regions_2d(
            file.storage(),
            *address,
            sb.offset_size,
            sb.length_size,
            shape,
            cy_u64,
            cx_u64,
            (first_chunk, last_chunk),
            None,
            filters,
            chunk_bytes,
            MAX_VERIFIED_BTREE_NODES,
            MAX_INSPECTED_CHUNK_RECORDS,
        ) {
            BTreeWalkOutcome::Verified { primary, .. } | BTreeWalkOutcome::Failed(primary) => {
                primary
            }
        },
        None => inspect_btree_v1_region_filter_scratch_2d(
            file.storage(),
            *address,
            sb.offset_size,
            shape,
            cy_u64,
            cx_u64,
            first_chunk,
            last_chunk,
            filters,
            chunk_bytes,
        ),
        Some(ChunkIndexing::ExtensibleArray { .. }) => {
            match parse_ea_max_dblk_page_bits(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
            ) {
                Ok(max_dblk_page_bits) => {
                    let max_linear = extensible_array_max_linear_index_2d(
                        shape,
                        cy_u64,
                        cx_u64,
                        dataset.max_dims(),
                        last_chunk,
                    );
                    if region_chunks_u64 > MAX_INSPECTED_CHUNK_RECORDS as u64
                        || max_dblk_page_bits > MAX_BOUNDED_EXTENSIBLE_ARRAY_PAGE_BITS
                        || max_linear > MAX_BOUNDED_EXTENSIBLE_ARRAY_LINEAR_INDEX
                    {
                        RegionFilterInspection::InspectionCapExceeded
                    } else {
                        match hdf5_reader::extensible_array::collect_extensible_array_chunk_entries_storage(
                            file.storage(),
                            *address,
                            sb.offset_size,
                            sb.length_size,
                            shape,
                            dataset.max_dims(),
                            &chunks,
                            Some((&first_chunk, &last_chunk)),
                        ) {
                            Ok(entries) => merge_entries_filter_scratch(
                                &entries,
                                shape,
                                cy_u64,
                                cx_u64,
                                filters,
                                chunk_bytes,
                            ),
                            Err(_) => RegionFilterInspection::ReaderUnsupported,
                        }
                    }
                }
                Err(failed) => failed,
            }
        }
    };

    match (outcome, unmasked) {
        (
            RegionFilterInspection::InspectionCapExceeded,
            ChunkMaskClassification::Bounded(unmasked_scratch),
        ) if pipeline_enforces_limit_before_alloc => {
            RegionFilterInspection::Verified(unmasked_scratch)
        }
        _ => outcome,
    }
}

/// Inspect `[y0, y1) x [x0, x1)`, and when a direct-indexed dataset (`FixedArray` or
/// `ExtensibleArray`) exceeds the single-region record cap (`65,536` chunks) while staying within
/// the frame-level tiled inspection cap (`1,048,576` chunks), subdivide `[y0, y1) x [x0, x1)`
/// into chunk-aligned tiles of `<= 65,536` chunks so fine-chunked grids can still verify every
/// intersecting chunk's `filter_mask` and stored chunk size without walking full B-trees.
pub(super) fn inspect_dataset_region_with_tile_fallback(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> RegionFilterInspection {
    let single =
        inspect_dataset_region_chunk_filter_scratch(file, dataset, elem_size, y0, y1, x0, x1);
    if single != RegionFilterInspection::InspectionCapExceeded {
        return single;
    }
    let Some(chunks) = dataset.chunks() else {
        return single;
    };
    let shape = dataset.shape();
    if chunks.len() != 2 || shape.len() != 2 || chunks[0] == 0 || chunks[1] == 0 {
        return single;
    }
    let Ok(header) = file.get_or_parse_header(dataset.address()) else {
        return RegionFilterInspection::ReaderUnsupported;
    };
    let is_direct_indexed = header
        .messages
        .iter()
        .rev()
        .find_map(|msg| match msg {
            HdfMessage::DataLayout(dl) => Some(&dl.layout),
            _ => None,
        })
        .is_some_and(|layout| {
            matches!(
                layout,
                DataLayout::Chunked {
                    chunk_indexing: Some(
                        ChunkIndexing::FixedArray { .. } | ChunkIndexing::ExtensibleArray { .. }
                    ),
                    ..
                }
            )
        });
    if !is_direct_indexed {
        return RegionFilterInspection::InspectionCapExceeded;
    }

    let Ok(ny) = usize::try_from(shape[0]) else {
        return RegionFilterInspection::InspectionCapExceeded;
    };
    let Ok(nx) = usize::try_from(shape[1]) else {
        return RegionFilterInspection::InspectionCapExceeded;
    };
    let ry1 = y1.min(ny);
    let rx1 = x1.min(nx);
    if y0 >= ry1 || x0 >= rx1 {
        return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer);
    }
    let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX).max(1);
    let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX).max(1);
    let cr0 = y0 / cy;
    let cr1 = (ry1 - 1) / cy;
    let cc0 = x0 / cx;
    let cc1 = (rx1 - 1) / cx;
    let num_cr = cr1 - cr0 + 1;
    let num_cc = cc1 - cc0 + 1;
    let total_chunks = num_cr.saturating_mul(num_cc);
    if total_chunks > MAX_FRAME_TILE_INSPECTED_CHUNK_RECORDS {
        return RegionFilterInspection::InspectionCapExceeded;
    }

    let (cr_step, cc_step) = if num_cc <= MAX_INSPECTED_CHUNK_RECORDS {
        ((MAX_INSPECTED_CHUNK_RECORDS / num_cc).max(1), num_cc)
    } else {
        (1, MAX_INSPECTED_CHUNK_RECORDS)
    };

    let mut acc = ChunkFilterScratch::SingleBuffer;
    let mut saw_decodable_unbounded = false;
    let mut cur_cr = cr0;
    while cur_cr <= cr1 {
        let end_cr = cur_cr.saturating_add(cr_step - 1).min(cr1);
        let ty0 = cur_cr.saturating_mul(cy).max(y0);
        let ty1 = end_cr.saturating_add(1).saturating_mul(cy).min(ry1);
        let mut cur_cc = cc0;
        while cur_cc <= cc1 {
            let end_cc = cur_cc.saturating_add(cc_step - 1).min(cc1);
            let tx0 = cur_cc.saturating_mul(cx).max(x0);
            let tx1 = end_cc.saturating_add(1).saturating_mul(cx).min(rx1);
            match inspect_dataset_region_chunk_filter_scratch(
                file, dataset, elem_size, ty0, ty1, tx0, tx1,
            ) {
                RegionFilterInspection::Verified(tile_scratch) => {
                    acc = acc.merge(tile_scratch);
                }
                RegionFilterInspection::ReaderUnsupported => {
                    return RegionFilterInspection::ReaderUnsupported;
                }
                RegionFilterInspection::ReaderDecodableUnbounded => {
                    saw_decodable_unbounded = true;
                }
                RegionFilterInspection::InspectionCapExceeded => {
                    return RegionFilterInspection::InspectionCapExceeded;
                }
            }
            cur_cc = end_cc + 1;
        }
        cur_cr = end_cr + 1;
    }

    if saw_decodable_unbounded {
        RegionFilterInspection::ReaderDecodableUnbounded
    } else {
        RegionFilterInspection::Verified(acc)
    }
}

/// Bounded single-pass full-tree verification fallback for B-tree (`BTreeV1` / `BTreeV2`)
/// datasets whose fast `512`-node / `65,536`-record inspection hit `InspectionCapExceeded`.
///
/// Walks at most [`MAX_VERIFIED_BTREE_NODES`] (`16,384`) cycle-checked B-tree nodes (`<= 4 MiB`
/// per node) and [`MAX_VERIFIED_BTREE_RECORDS`] (`262,144`) chunk records in `O(1)` per-record
/// memory, verifying both the `[crop_y0, crop_y1) x [crop_x0, crop_x1)` window and the full
/// `[0, ny) x [0, nx)` grid in one pass and returning an exact [`ChunkIndexProfile::FullWalk`]
/// when the entire tree fits within those verification bounds.
#[allow(clippy::too_many_arguments)]
pub(super) fn verify_btree_dataset_regions_for_render(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
    crop_y0: usize,
    crop_y1: usize,
    crop_x0: usize,
    crop_x1: usize,
    ny: usize,
    nx: usize,
) -> Option<(
    RegionFilterInspection,
    RegionFilterInspection,
    Option<ChunkIndexProfile>,
)> {
    let chunks = dataset.chunks()?;
    let shape = dataset.shape();
    if chunks.len() != 2 || shape.len() != 2 || chunks[0] == 0 || chunks[1] == 0 {
        return None;
    }
    let cy_u64 = u64::from(chunks[0]);
    let cx_u64 = u64::from(chunks[1]);
    let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX);
    let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX);
    let chunk_bytes = cy.saturating_mul(cx).saturating_mul(elem_size);
    let rows = usize::try_from(shape[0].div_ceil(cy_u64)).unwrap_or(usize::MAX);
    let cols = usize::try_from(shape[1].div_ceil(cx_u64)).unwrap_or(usize::MAX);
    let dataset_chunks = rows.saturating_mul(cols);

    let Ok(header) = file.get_or_parse_header(dataset.address()) else {
        return Some((
            RegionFilterInspection::ReaderUnsupported,
            RegionFilterInspection::ReaderUnsupported,
            None,
        ));
    };
    let filters = header
        .messages
        .iter()
        .rev()
        .find_map(|msg| match msg {
            HdfMessage::FilterPipeline(fp) => Some(fp.filters.as_slice()),
            _ => None,
        })
        .unwrap_or(&[]);
    if filters.is_empty() || shape.contains(&0) || ny == 0 || nx == 0 {
        return Some((
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
            None,
        ));
    }

    let layout = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::DataLayout(dl) => Some(&dl.layout),
        _ => None,
    });
    let Some(DataLayout::Chunked {
        address,
        chunk_indexing,
        ..
    }) = layout
    else {
        return Some((
            RegionFilterInspection::ReaderUnsupported,
            RegionFilterInspection::ReaderUnsupported,
            None,
        ));
    };
    if !matches!(chunk_indexing, None | Some(ChunkIndexing::BTreeV2)) {
        return None;
    }

    let sb = file.superblock();
    if is_undefined_hdf5_offset(*address, sb.offset_size) {
        return Some((
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
            Some(ChunkIndexProfile::Direct {
                dataset_chunks: 0,
                call_fixed_bytes: 0,
                raw_full_extra_bytes: 0,
            }),
        ));
    }

    let full_first = [0_u64, 0_u64];
    let full_last = [
        (u64::try_from(ny).unwrap_or(u64::MAX).min(shape[0]) - 1) / cy_u64,
        (u64::try_from(nx).unwrap_or(u64::MAX).min(shape[1]) - 1) / cx_u64,
    ];
    let crop_bounds = {
        let cy0 = u64::try_from(crop_y0).unwrap_or(u64::MAX);
        let cx0 = u64::try_from(crop_x0).unwrap_or(u64::MAX);
        let cy1 = u64::try_from(crop_y1).unwrap_or(u64::MAX).min(shape[0]);
        let cx1 = u64::try_from(crop_x1).unwrap_or(u64::MAX).min(shape[1]);
        (cy0 < cy1 && cx0 < cx1).then(|| {
            (
                [cy0 / cy_u64, cx0 / cx_u64],
                [(cy1 - 1) / cy_u64, (cx1 - 1) / cx_u64],
            )
        })
    };

    let outcome = match chunk_indexing {
        None => inspect_btree_v1_regions_2d(
            file.storage(),
            *address,
            sb.offset_size,
            shape,
            cy_u64,
            cx_u64,
            (full_first, full_last),
            crop_bounds,
            filters,
            chunk_bytes,
            MAX_VERIFIED_BTREE_NODES,
            MAX_VERIFIED_BTREE_RECORDS,
        ),
        Some(ChunkIndexing::BTreeV2) => inspect_btree_v2_regions_2d(
            file.storage(),
            *address,
            sb.offset_size,
            sb.length_size,
            shape,
            cy_u64,
            cx_u64,
            (full_first, full_last),
            crop_bounds,
            filters,
            chunk_bytes,
            MAX_VERIFIED_BTREE_NODES,
            MAX_VERIFIED_BTREE_RECORDS,
        ),
        _ => return None,
    };

    match outcome {
        BTreeWalkOutcome::Verified {
            primary: full_res,
            secondary: crop_opt,
            total_records,
            call_fixed_bytes,
        } => {
            let crop_res = crop_opt.unwrap_or(RegionFilterInspection::Verified(
                ChunkFilterScratch::SingleBuffer,
            ));
            let profile = ChunkIndexProfile::FullWalk {
                dataset_chunks,
                total_records,
                call_fixed_bytes,
            };
            Some((crop_res, full_res, Some(profile)))
        }
        BTreeWalkOutcome::Failed(failed) => Some((failed, failed, None)),
    }
}

fn inspect_fixed_array_filter_scratch_1d(
    storage: &dyn hdf5_reader::Storage,
    address: u64,
    offset_size: u8,
    length_size: u8,
    num_chunks: usize,
    filters: &[FilterDescription],
    chunk_bytes: usize,
) -> RegionFilterInspection {
    let fa = match parse_checked_fixed_array(
        storage,
        address,
        offset_size,
        length_size,
        Some(num_chunks),
    ) {
        Ok(Some(fa)) => fa,
        Ok(None) => return RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
        Err(failed) => return failed,
    };
    let mut max_stored_by_mask = HashMap::<u32, usize>::new();
    let mut cached_bitmap_byte = None;
    if scan_fixed_array_linear_range(
        storage,
        &fa,
        0,
        num_chunks,
        chunk_bytes,
        &mut cached_bitmap_byte,
        &mut max_stored_by_mask,
    )
    .is_err()
    {
        return RegionFilterInspection::ReaderUnsupported;
    }
    finalize_region_mask_scratch(&max_stored_by_mask, filters, chunk_bytes)
}

/// Verify that a 1-D GOES fixed-grid coordinate axis decodes within bounded filter scratch by
/// inspecting its stored chunk indexing metadata rather than extrapolating from file length.
pub(super) fn verify_1d_axis_filters(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
) -> Result<(), String> {
    const MAX_1D_AXIS_FILTER_BYTES: usize = 16 * 1024 * 1024;
    let Some(chunks) = dataset.chunks() else {
        return Ok(());
    };
    let shape = dataset.shape();
    if chunks.len() != 1 || shape.len() != 1 || chunks[0] == 0 {
        return Err("GOES fixed-grid coordinate axis chunks are malformed".into());
    }
    let axis_len = shape[0];
    if axis_len > super::decode::MAX_AXIS_LEN as u64 {
        return Err("GOES fixed-grid coordinate axis exceeds safety limit".into());
    }
    if axis_len == 0 {
        return Ok(());
    }
    let chunk_bytes = usize::try_from(chunks[0])
        .ok()
        .and_then(|n| n.checked_mul(elem_size))
        .filter(|&n| n <= MAX_1D_AXIS_FILTER_BYTES)
        .ok_or_else(|| "GOES fixed-grid coordinate axis exceeds safety limit".to_owned())?;
    let header = file
        .get_or_parse_header(dataset.address())
        .map_err(|e| format!("GOES fixed-grid coordinate axis is malformed: {e}"))?;
    let layout = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::DataLayout(dl) => Some(&dl.layout),
        _ => None,
    });
    let Some(DataLayout::Chunked {
        address,
        chunk_indexing,
        ..
    }) = layout
    else {
        return Err("GOES fixed-grid coordinate axis chunks are malformed".into());
    };

    let sb = file.superblock();
    if is_undefined_hdf5_offset(*address, sb.offset_size) {
        return Ok(());
    }
    let chunk_dim = u64::from(chunks[0]);
    let last_chunk = (axis_len - 1) / chunk_dim;
    let Ok(num_chunks) = usize::try_from(last_chunk + 1) else {
        return Err("GOES fixed-grid coordinate axis exceeds safety limit".into());
    };

    let pipeline = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::FilterPipeline(fp) => Some(fp.filters.as_slice()),
        _ => None,
    });
    let Some(filters) = pipeline.filter(|f| !f.is_empty()) else {
        if matches!(chunk_indexing, Some(ChunkIndexing::FixedArray { .. }))
            && parse_checked_fixed_array(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
                Some(num_chunks),
            )
            .is_err()
        {
            return Err("GOES fixed-grid coordinate axis chunks are malformed".into());
        }
        return Ok(());
    };
    if filters.len() > 8 {
        return Err("GOES fixed-grid coordinate axis filter pipeline exceeds safety limit".into());
    }

    let inspection = match chunk_indexing {
        Some(ChunkIndexing::SingleChunk {
            filtered_size,
            filters: filter_mask,
        }) => {
            let stored_bytes = if *filtered_size == 0 {
                chunk_bytes
            } else {
                usize::try_from(*filtered_size).map_err(|_| {
                    "GOES fixed-grid coordinate axis filter pipeline exceeds safety limit"
                        .to_owned()
                })?
            };
            match classify_chunk_filter_scratch(
                filters,
                *filter_mask,
                chunk_bytes,
                Some(stored_bytes),
            ) {
                ChunkMaskClassification::Bounded(scratch) => {
                    RegionFilterInspection::Verified(scratch)
                }
                ChunkMaskClassification::ReaderUnsupported => {
                    RegionFilterInspection::ReaderUnsupported
                }
                ChunkMaskClassification::ReaderDecodableUnbounded => {
                    RegionFilterInspection::ReaderDecodableUnbounded
                }
            }
        }
        Some(ChunkIndexing::Implicit) => {
            match classify_chunk_filter_scratch(filters, 0, chunk_bytes, Some(chunk_bytes)) {
                ChunkMaskClassification::Bounded(scratch) => {
                    RegionFilterInspection::Verified(scratch)
                }
                ChunkMaskClassification::ReaderUnsupported => {
                    RegionFilterInspection::ReaderUnsupported
                }
                ChunkMaskClassification::ReaderDecodableUnbounded => {
                    RegionFilterInspection::ReaderDecodableUnbounded
                }
            }
        }
        Some(ChunkIndexing::FixedArray { .. }) => inspect_fixed_array_filter_scratch_1d(
            file.storage(),
            *address,
            sb.offset_size,
            sb.length_size,
            num_chunks,
            filters,
            chunk_bytes,
        ),
        Some(ChunkIndexing::ExtensibleArray { .. }) => {
            match parse_ea_max_dblk_page_bits(file.storage(), *address, sb.offset_size, sb.length_size) {
                Ok(max_dblk_page_bits)
                    if max_dblk_page_bits <= MAX_BOUNDED_EXTENSIBLE_ARRAY_PAGE_BITS =>
                {
                    match hdf5_reader::extensible_array::collect_extensible_array_chunk_entries_storage(
                        file.storage(),
                        *address,
                        sb.offset_size,
                        sb.length_size,
                        shape,
                        dataset.max_dims(),
                        &chunks,
                        Some((&[0_u64], &[last_chunk])),
                    ) {
                        Ok(entries) => {
                            let mut max_stored_by_mask = HashMap::<u32, usize>::new();
                            for entry in &entries {
                                if entry.offsets.len() == 1
                                    && entry.offsets[0].is_multiple_of(chunk_dim)
                                    && entry.offsets[0] >= axis_len
                                {
                                    continue;
                                }
                                if record_chunk_mask_and_size(
                                    &mut max_stored_by_mask,
                                    entry.filter_mask,
                                    entry.size,
                                    chunk_bytes,
                                )
                                .is_err()
                                {
                                    return Err(
                                        "GOES fixed-grid coordinate axis filter pipeline exceeds safety limit"
                                            .into(),
                                    );
                                }
                            }
                            finalize_region_mask_scratch(&max_stored_by_mask, filters, chunk_bytes)
                        }
                        Err(_) => RegionFilterInspection::ReaderUnsupported,
                    }
                }
                Ok(_) => RegionFilterInspection::InspectionCapExceeded,
                Err(failed) => failed,
            }
        }
        Some(ChunkIndexing::BTreeV2) => {
            let mut max_stored_by_mask = HashMap::<u32, usize>::new();
            match walk_btree_v2_chunks(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
                1,
                MAX_VERIFIED_BTREE_NODES,
                MAX_VERIFIED_BTREE_RECORDS,
                |raw_size, filter_mask, off_slice| {
                    let scaled_0 =
                        u64::from_le_bytes(off_slice[..8].try_into().expect("8-byte v2 scaled 0"));
                    let off_0 = scaled_0.checked_mul(chunk_dim).ok_or(())?;
                    if off_0 >= axis_len {
                        return Ok(());
                    }
                    record_chunk_mask_and_size(
                        &mut max_stored_by_mask,
                        filter_mask,
                        raw_size,
                        chunk_bytes,
                    )
                },
            ) {
                Ok(_) => finalize_region_mask_scratch(&max_stored_by_mask, filters, chunk_bytes),
                Err(failed) => failed,
            }
        }
        None => {
            let mut max_stored_by_mask = HashMap::<u32, usize>::new();
            match walk_btree_v1_chunks(
                file.storage(),
                *address,
                sb.offset_size,
                1,
                MAX_VERIFIED_BTREE_NODES,
                MAX_VERIFIED_BTREE_RECORDS,
                |chunk_size, filter_mask, offs| {
                    let off_0 = offs[0];
                    if off_0.is_multiple_of(chunk_dim) && off_0 >= axis_len {
                        return Ok(());
                    }
                    record_chunk_mask_and_size(
                        &mut max_stored_by_mask,
                        filter_mask,
                        chunk_size,
                        chunk_bytes,
                    )
                },
            ) {
                Ok(_) => finalize_region_mask_scratch(&max_stored_by_mask, filters, chunk_bytes),
                Err(failed) => failed,
            }
        }
    };

    match inspection {
        RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer) => Ok(()),
        RegionFilterInspection::Verified(ChunkFilterScratch::BoundedBytes(bytes))
            if bytes <= MAX_1D_AXIS_FILTER_BYTES =>
        {
            Ok(())
        }
        RegionFilterInspection::Verified(_) => {
            Err("GOES fixed-grid coordinate axis filter exceeds safety limit".into())
        }
        RegionFilterInspection::ReaderUnsupported
        | RegionFilterInspection::ReaderDecodableUnbounded
        | RegionFilterInspection::InspectionCapExceeded => {
            Err("GOES fixed-grid coordinate axis filter pipeline exceeds safety limit".into())
        }
    }
}

/// Compute the worst-case simultaneously live chunk-decode scratch across the stored chunks
/// intersecting `[y0, y1) x [x0, x1)` within single-region inspection limits.
#[cfg(test)]
pub(super) fn dataset_region_chunk_filter_scratch(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> ChunkFilterScratch {
    inspect_dataset_region_chunk_filter_scratch(file, dataset, elem_size, y0, y1, x0, x1)
        .into_scratch_or_unbounded()
}

#[cfg(test)]
pub(super) fn dataset_chunk_filter_scratch(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
) -> ChunkFilterScratch {
    let shape = dataset.shape();
    if shape.len() != 2 {
        return ChunkFilterScratch::SingleBuffer;
    }
    let ny = usize::try_from(shape[0]).unwrap_or(usize::MAX);
    let nx = usize::try_from(shape[1]).unwrap_or(usize::MAX);
    dataset_region_chunk_filter_scratch(file, dataset, elem_size, 0, ny, 0, nx)
}
