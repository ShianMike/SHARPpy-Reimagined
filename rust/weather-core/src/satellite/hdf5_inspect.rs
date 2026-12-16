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

/// Maximum chunk records and auxiliary buffer bytes inspected when resolving per-chunk
/// `filter_mask` bits across a planned read region.
const MAX_INSPECTED_CHUNK_RECORDS: usize = 65_536;
const MAX_INSPECT_AUX_BYTES: usize = 4 * 1024 * 1024;
const MAX_BOUNDED_EXTENSIBLE_ARRAY_BITS: u8 = 20;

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
        dataset_chunks,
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

fn filter_stage_output_multiplier(filter: &FilterDescription) -> Option<usize> {
    match filter.id {
        FILTER_DEFLATE | FILTER_SHUFFLE | FILTER_FLETCHER32 | FILTER_NBIT | FILTER_SCALEOFFSET => {
            Some(1)
        }
        FILTER_SZIP => {
            // `hdf5-reader` 0.13.0 `filters/szip.rs` allocates a second output buffer while
            // deinterleaving 32- and 64-bit pixels (`client_data[2]` is `bits_per_pixel`).
            match filter.client_data.get(2).copied() {
                Some(32 | 64) => Some(2),
                Some(1..=31) => Some(1),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Compute the worst-case simultaneously live chunk scratch for `hdf5-reader` 0.13.0
/// `apply_pipeline_with_limit` given a chunk's `filter_mask` (where bit `i` set marks stage `i`
/// as skipped for that chunk).
pub(super) fn chunk_filter_scratch_for_mask(
    filters: &[FilterDescription],
    filter_mask: u32,
    chunk_bytes: usize,
) -> ChunkFilterScratch {
    if filters.is_empty() {
        return ChunkFilterScratch::SingleBuffer;
    }
    if filters.len() > 32 {
        return ChunkFilterScratch::Unbounded;
    }
    let mut prev_out = 0_usize;
    let mut peak = chunk_bytes;
    for i in (0..filters.len()).rev() {
        if (filter_mask & (1_u32 << i)) != 0 {
            continue;
        }
        let Some(mult) = filter_stage_output_multiplier(&filters[i]) else {
            return ChunkFilterScratch::Unbounded;
        };
        let Some(stage_out) = filters[..i]
            .iter()
            .enumerate()
            .filter(|&(j, _)| (filter_mask & (1_u32 << j)) == 0)
            .try_fold(chunk_bytes, |n, (_, earlier)| {
                filter_encoded_size_bound(earlier.id, n)
            })
        else {
            return ChunkFilterScratch::Unbounded;
        };
        let stage_peak = prev_out.saturating_add(stage_out.saturating_mul(mult));
        peak = peak.max(stage_peak);
        prev_out = stage_out;
    }
    if peak <= chunk_bytes {
        ChunkFilterScratch::SingleBuffer
    } else {
        ChunkFilterScratch::BoundedBytes(peak)
    }
}

/// Compute the worst-case simultaneously live chunk scratch when all declared filters are active
/// (`filter_mask == 0`).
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

fn merge_entries_filter_scratch(
    entries: &[hdf5_reader::chunk_index::ChunkEntry],
    shape: &[u64],
    cy: u64,
    cx: u64,
    filters: &[FilterDescription],
    chunk_bytes: usize,
) -> ChunkFilterScratch {
    let mut acc = ChunkFilterScratch::SingleBuffer;
    let mut seen_masks = HashMap::<u32, ChunkFilterScratch>::new();
    for entry in entries {
        if is_stale_2d_chunk(&entry.offsets, shape, cy, cx) {
            continue;
        }
        let scratch = *seen_masks.entry(entry.filter_mask).or_insert_with(|| {
            chunk_filter_scratch_for_mask(filters, entry.filter_mask, chunk_bytes)
        });
        acc = acc.merge(scratch);
        if acc == ChunkFilterScratch::Unbounded {
            return ChunkFilterScratch::Unbounded;
        }
    }
    acc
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
) -> Option<ChunkFilterScratch> {
    let off_len = usize::from(offset_size);
    if !matches!(off_len, 1 | 2 | 4 | 8) {
        return None;
    }
    let header_len = 8 + 2 * off_len;
    let key_size = 32_usize;
    let entry_stride = key_size + off_len;
    let mut visited = HashSet::new();
    let mut stack = vec![(root_address, 0_usize)];
    let mut total_records = 0_usize;
    let mut acc = ChunkFilterScratch::SingleBuffer;
    let mut seen_masks = HashMap::<u32, ChunkFilterScratch>::new();

    while let Some((addr, depth)) = stack.pop() {
        if is_undefined_hdf5_offset(addr, offset_size) {
            continue;
        }
        if depth > MAX_BTREE_V1_INSPECT_DEPTH
            || visited.len() >= MAX_BOUNDED_BTREE_V1_NODES
            || !visited.insert(addr)
        {
            return None;
        }
        let hdr_buf = storage.read_range(addr, header_len).ok()?;
        let hdr = hdr_buf.as_ref();
        if &hdr[0..4] != b"TREE" || hdr[4] != 1 {
            return None;
        }
        let level = hdr[5];
        let entries_used = usize::from(u16::from_le_bytes([hdr[6], hdr[7]]));
        let node_len = entries_used
            .checked_add(1)
            .and_then(|k| k.checked_mul(key_size))
            .and_then(|kb| {
                let cb = entries_used.checked_mul(off_len)?;
                header_len.checked_add(kb)?.checked_add(cb)
            })
            .filter(|&len| len <= MAX_INSPECT_AUX_BYTES)?;

        if level == 0 {
            total_records = total_records.checked_add(entries_used)?;
            if total_records > MAX_INSPECTED_CHUNK_RECORDS {
                return None;
            }
            let node_buf = storage.read_range(addr, node_len).ok()?;
            let node_bytes = node_buf.as_ref();
            for i in 0..entries_used {
                let key_off = header_len + i * entry_stride;
                let filter_mask = u32::from_le_bytes([
                    node_bytes[key_off + 4],
                    node_bytes[key_off + 5],
                    node_bytes[key_off + 6],
                    node_bytes[key_off + 7],
                ]);
                let off_y = u64::from_le_bytes(
                    node_bytes[key_off + 8..key_off + 16]
                        .try_into()
                        .expect("8-byte v1 key offset y"),
                );
                let off_x = u64::from_le_bytes(
                    node_bytes[key_off + 16..key_off + 24]
                        .try_into()
                        .expect("8-byte v1 key offset x"),
                );
                if is_stale_2d_chunk(&[off_y, off_x], shape, cy, cx) {
                    continue;
                }
                let cy_idx = off_y / cy;
                let cx_idx = off_x / cx;
                if cy_idx >= first_chunk[0]
                    && cy_idx <= last_chunk[0]
                    && cx_idx >= first_chunk[1]
                    && cx_idx <= last_chunk[1]
                {
                    let scratch = *seen_masks.entry(filter_mask).or_insert_with(|| {
                        chunk_filter_scratch_for_mask(filters, filter_mask, chunk_bytes)
                    });
                    acc = acc.merge(scratch);
                    if acc == ChunkFilterScratch::Unbounded {
                        return Some(ChunkFilterScratch::Unbounded);
                    }
                }
            }
        } else {
            let node_buf = storage.read_range(addr, node_len).ok()?;
            let node_bytes = node_buf.as_ref();
            for i in 0..entries_used {
                let child_off = header_len + (i + 1) * key_size + i * off_len;
                let child_addr = read_le_uint(&node_bytes[child_off..child_off + off_len])?;
                if !is_undefined_hdf5_offset(child_addr, offset_size) {
                    stack.push((child_addr, depth + 1));
                }
            }
        }
    }

    Some(acc)
}

/// Compute the worst-case simultaneously live chunk-decode scratch across the stored chunks
/// intersecting `[y0, y1) x [x0, x1)` by honoring each chunk's HDF5 `filter_mask` skip bits.
///
/// Falls back to the unmasked declared pipeline scratch (retaining `Unbounded` rejection when the
/// declared pipeline contains an unsupported/unbounded stage) if the chunk index exceeds bounded
/// inspection limits or cannot be parsed.
pub(super) fn dataset_region_chunk_filter_scratch(
    file: &Hdf5File,
    dataset: &hdf5_reader::Dataset,
    elem_size: usize,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
) -> ChunkFilterScratch {
    let Some(chunks) = dataset.chunks() else {
        return ChunkFilterScratch::SingleBuffer;
    };
    let shape = dataset.shape();
    if chunks.len() != 2 || shape.len() != 2 {
        return ChunkFilterScratch::SingleBuffer;
    }
    if chunks[0] == 0 || chunks[1] == 0 {
        return ChunkFilterScratch::Unbounded;
    }
    let cy_u64 = u64::from(chunks[0]);
    let cx_u64 = u64::from(chunks[1]);
    let cy = usize::try_from(chunks[0]).unwrap_or(usize::MAX);
    let cx = usize::try_from(chunks[1]).unwrap_or(usize::MAX);
    let chunk_bytes = cy.saturating_mul(cx).saturating_mul(elem_size);

    let Ok(header) = file.get_or_parse_header(dataset.address()) else {
        return ChunkFilterScratch::Unbounded;
    };
    let pipeline = header.messages.iter().rev().find_map(|msg| match msg {
        HdfMessage::FilterPipeline(fp) => Some(fp.filters.as_slice()),
        _ => None,
    });
    let Some(filters) = pipeline.filter(|f| !f.is_empty()) else {
        return ChunkFilterScratch::SingleBuffer;
    };
    let unmasked = chunk_filter_scratch_for_mask(filters, 0, chunk_bytes);
    if unmasked == ChunkFilterScratch::SingleBuffer {
        return ChunkFilterScratch::SingleBuffer;
    }
    if y0 >= y1 || x0 >= x1 || shape.contains(&0) {
        return ChunkFilterScratch::SingleBuffer;
    }
    let y0_u64 = u64::try_from(y0).unwrap_or(u64::MAX);
    let x0_u64 = u64::try_from(x0).unwrap_or(u64::MAX);
    let y1_u64 = u64::try_from(y1).unwrap_or(u64::MAX).min(shape[0]);
    let x1_u64 = u64::try_from(x1).unwrap_or(u64::MAX).min(shape[1]);
    if y0_u64 >= y1_u64 || x0_u64 >= x1_u64 {
        return ChunkFilterScratch::SingleBuffer;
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
        return ChunkFilterScratch::Unbounded;
    };

    let sb = file.superblock();
    if is_undefined_hdf5_offset(*address, sb.offset_size) {
        return ChunkFilterScratch::SingleBuffer;
    }

    let first_chunk = [y0_u64 / cy_u64, x0_u64 / cx_u64];
    let last_chunk = [(y1_u64 - 1) / cy_u64, (x1_u64 - 1) / cx_u64];
    let region_chunks_u64 =
        (last_chunk[0] - first_chunk[0] + 1).saturating_mul(last_chunk[1] - first_chunk[1] + 1);

    match chunk_indexing {
        Some(ChunkIndexing::SingleChunk {
            filters: filter_mask,
            ..
        }) => chunk_filter_scratch_for_mask(filters, *filter_mask, chunk_bytes),
        Some(ChunkIndexing::Implicit) => unmasked,
        Some(ChunkIndexing::FixedArray { .. }) => {
            if region_chunks_u64 > MAX_INSPECTED_CHUNK_RECORDS as u64 {
                return unmasked;
            }
            let ChunkIndexProfile::Direct {
                call_fixed_bytes, ..
            } = inspect_fixed_array_2d(file.storage(), *address, sb.offset_size, sb.length_size, 0)
            else {
                return unmasked;
            };
            if call_fixed_bytes > MAX_INSPECT_AUX_BYTES {
                return unmasked;
            }
            hdf5_reader::fixed_array::collect_fixed_array_chunk_entries_storage(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
                shape,
                &chunks,
                Some((&first_chunk, &last_chunk)),
            )
            .map(|entries| {
                merge_entries_filter_scratch(&entries, shape, cy_u64, cx_u64, filters, chunk_bytes)
            })
            .unwrap_or(unmasked)
        }
        Some(ChunkIndexing::BTreeV2) => {
            let Ok(bthd) = hdf5_reader::btree_v2::BTreeV2Header::parse_at_storage(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
            ) else {
                return unmasked;
            };
            if bthd.total_records == 0 {
                return ChunkFilterScratch::SingleBuffer;
            }
            let aux_bytes = usize::from(bthd.depth)
                .saturating_add(1)
                .saturating_mul(bthd.node_size as usize);
            if bthd.total_records > MAX_INSPECTED_CHUNK_RECORDS as u64
                || aux_bytes > MAX_INSPECT_AUX_BYTES
            {
                return unmasked;
            }
            hdf5_reader::chunk_index::collect_v2_chunk_entries_storage(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
                2,
                &chunks,
                Some((&first_chunk, &last_chunk)),
            )
            .map(|entries| {
                merge_entries_filter_scratch(&entries, shape, cy_u64, cx_u64, filters, chunk_bytes)
            })
            .unwrap_or(unmasked)
        }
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
        )
        .unwrap_or(unmasked),
        Some(ChunkIndexing::ExtensibleArray { max_bits, .. }) => {
            if *max_bits > MAX_BOUNDED_EXTENSIBLE_ARRAY_BITS
                || region_chunks_u64 > MAX_INSPECTED_CHUNK_RECORDS as u64
            {
                return unmasked;
            }
            let Ok(ea_hdr) = file.storage().read_range(*address, 12) else {
                return unmasked;
            };
            let hdr_bytes = ea_hdr.as_ref();
            if &hdr_bytes[0..4] != b"EAHD"
                || hdr_bytes[4] != 0
                || hdr_bytes[7] > MAX_BOUNDED_EXTENSIBLE_ARRAY_BITS
            {
                return unmasked;
            }
            hdf5_reader::extensible_array::collect_extensible_array_chunk_entries_storage(
                file.storage(),
                *address,
                sb.offset_size,
                sb.length_size,
                shape,
                dataset.max_dims(),
                &chunks,
                Some((&first_chunk, &last_chunk)),
            )
            .map(|entries| {
                merge_entries_filter_scratch(&entries, shape, cy_u64, cx_u64, filters, chunk_bytes)
            })
            .unwrap_or(unmasked)
        }
    }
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
