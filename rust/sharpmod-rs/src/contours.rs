//! Marching squares with the existing edge-pair convention and segment order.

use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub(crate) mod pressure;

pub type Segment = ((f64, f64), (f64, f64));
pub const TOO_DENSE: &str = "The contour lines of this product are too dense to draw.";
const PARALLEL_MIN_CELLS: usize = 16_384;
const PARALLEL_MIN_ROWS_PER_BAND: usize = 16;
const MAX_PARALLEL_RANK_BYTES: usize = 8 * 1024 * 1024;
const COUNTING_SCATTER_MAX_SPAN: usize = 16_384;
const ATOMIC_FLUSH_STRIDE: usize = 64;

#[inline]
fn crossing(a: f64, b: f64, level: f64) -> f64 {
    if a.is_finite() && b.is_finite() && (a < level) != (b < level) {
        (a - level) / (a - b)
    } else {
        f64::NAN
    }
}

#[inline]
fn bracket_value(levels: &[f64], first_step: i64, interval: f64, value: f64) -> u32 {
    if !value.is_finite() {
        return u32::MAX;
    }
    let len = levels.len();
    // Direct O(1) estimate from `value / interval`, verified against the exact
    // level bounds to handle fractional-interval rounding identically to
    // `levels.partition_point(|&level| level <= value)`.
    let q = (value / interval).floor();
    if q.is_finite() && q.abs() < (1u64 << 52) as f64 {
        let est =
            ((q as i64).saturating_sub(first_step).saturating_add(1)).clamp(0, len as i64) as usize;
        if (est == 0 || levels[est - 1] <= value) && (est == len || value < levels[est]) {
            return est as u32;
        }
    }
    levels.partition_point(|&level| level <= value) as u32
}

#[inline]
fn bracket_from_above(
    levels: &[f64],
    first_step: i64,
    interval: f64,
    above: u32,
    value: f64,
) -> u32 {
    if !value.is_finite() {
        return u32::MAX;
    }
    let len = levels.len();
    if above != u32::MAX {
        let idx = above as usize;
        if (idx == 0 || levels[idx - 1] <= value) && (idx == len || value < levels[idx]) {
            return above;
        }
        // Smooth fields frequently cross a single contour level between adjacent rows.
        if idx < len && value >= levels[idx] && (idx + 1 == len || value < levels[idx + 1]) {
            return above + 1;
        }
        if idx > 0 && value < levels[idx - 1] && (idx == 1 || levels[idx - 2] <= value) {
            return above - 1;
        }
    }
    bracket_value(levels, first_step, interval, value)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn extract_band_strict<T: Copy>(
    values: &[f64],
    width: usize,
    row_start: usize,
    row_end: usize,
    levels: &[f64],
    first_step: i64,
    interval: f64,
    limit: usize,
    global_count: &AtomicUsize,
    exceeded: &AtomicBool,
    with_level: &(impl Fn(f64, Segment) -> T + Sync),
) -> Result<Vec<(u32, T)>, ()> {
    let mut upper = &values[row_start * width..(row_start + 1) * width];
    let mut upper_ranks: Vec<u32> = upper
        .iter()
        .copied()
        .map(|v| bracket_value(levels, first_step, interval, v))
        .collect();
    let mut lower_ranks = vec![0u32; width];
    let mut out = Vec::new();
    let mut unflushed = 0usize;
    let level_count = levels.len() as u32;

    for row in row_start..row_end {
        if exceeded.load(Ordering::Relaxed) {
            return Err(());
        }
        let lower = &values[(row + 1) * width..(row + 2) * width];
        for ((rank, &above), &value) in lower_ranks.iter_mut().zip(&upper_ranks).zip(lower) {
            *rank = bracket_from_above(levels, first_step, interval, above, value);
        }
        let y = row as f64;
        for col in 0..width - 1 {
            let r0 = upper_ranks[col];
            let r1 = upper_ranks[col + 1];
            let r2 = lower_ranks[col];
            let r3 = lower_ranks[col + 1];
            if r0 == r1 && r0 == r2 && r0 == r3 {
                continue;
            }
            let mut first_rank = level_count;
            let mut last_rank = 0u32;
            for rank in [r0, r1, r2, r3] {
                if rank != u32::MAX {
                    first_rank = first_rank.min(rank);
                    last_rank = last_rank.max(rank);
                }
            }
            if first_rank >= last_rank {
                continue;
            }
            // Abort peer bands before scanning another cell's candidate levels without polling on empty cells.
            if exceeded.load(Ordering::Relaxed) {
                return Err(());
            }
            let [a, b, c, d] = [upper[col], upper[col + 1], lower[col], lower[col + 1]];
            let x = col as f64;
            for (offset, &level) in levels[first_rank as usize..last_rank as usize]
                .iter()
                .enumerate()
            {
                let f0 = crossing(a, b, level);
                let f1 = crossing(b, d, level);
                let f2 = crossing(c, d, level);
                let f3 = crossing(a, c, level);
                let code = u8::from(f0.is_finite())
                    | (u8::from(f1.is_finite()) << 1)
                    | (u8::from(f2.is_finite()) << 2)
                    | (u8::from(f3.is_finite()) << 3);
                let (bucket, added): (u32, usize) = match code {
                    3 => (0, 1),
                    5 => (1, 1),
                    6 => (2, 1),
                    9 => (3, 1),
                    10 => (4, 1),
                    12 => (5, 1),
                    15 => (6, 2),
                    _ => continue,
                };
                unflushed += added;
                if unflushed >= ATOMIC_FLUSH_STRIDE
                    || global_count
                        .load(Ordering::Relaxed)
                        .saturating_add(unflushed)
                        > limit
                {
                    let prev = global_count.fetch_add(unflushed, Ordering::Relaxed);
                    let total = prev.saturating_add(unflushed);
                    unflushed = 0;
                    if total > limit {
                        exceeded.store(true, Ordering::Relaxed);
                        return Err(());
                    }
                }
                let key = (first_rank + offset as u32) * 7 + bucket;
                let p0 = (x + f0, y);
                let p1 = (x + 1.0, y + f1);
                let p2 = (x + f2, y + 1.0);
                let p3 = (x, y + f3);
                match code {
                    3 => out.push((key, with_level(level, (p0, p1)))),
                    5 => out.push((key, with_level(level, (p0, p2)))),
                    6 => out.push((key, with_level(level, (p1, p2)))),
                    9 => out.push((key, with_level(level, (p0, p3)))),
                    10 => out.push((key, with_level(level, (p1, p3)))),
                    12 => out.push((key, with_level(level, (p2, p3)))),
                    15 => {
                        out.push((key, with_level(level, (p0, p1))));
                        out.push((key, with_level(level, (p2, p3))));
                    }
                    _ => unreachable!(),
                }
            }
        }
        upper = lower;
        std::mem::swap(&mut upper_ranks, &mut lower_ranks);
    }

    if unflushed > 0 {
        let prev = global_count.fetch_add(unflushed, Ordering::Relaxed);
        if prev.saturating_add(unflushed) > limit {
            exceeded.store(true, Ordering::Relaxed);
            return Err(());
        }
    }
    Ok(out)
}

fn assemble_ordered<T: Copy>(bands: Vec<Vec<(u32, T)>>, total_count: usize) -> Vec<T> {
    if total_count == 0 {
        return Vec::new();
    }
    let mut min_key = u32::MAX;
    let mut max_key = 0u32;
    let mut first_item = None;
    for band in &bands {
        for &(key, item) in band {
            if first_item.is_none() {
                first_item = Some(item);
            }
            min_key = min_key.min(key);
            max_key = max_key.max(key);
        }
    }
    let span = (max_key - min_key) as usize + 1;
    if span <= COUNTING_SCATTER_MAX_SPAN {
        let mut counts = vec![0usize; span];
        for band in &bands {
            for &(key, _) in band {
                counts[(key - min_key) as usize] += 1;
            }
        }
        let mut offset = 0usize;
        for slot in &mut counts {
            let c = *slot;
            *slot = offset;
            offset += c;
        }
        // Preserve the original level, crossing case, and row-major ordering.
        let mut output = vec![first_item.expect("total_count > 0"); total_count];
        for band in bands {
            for (key, item) in band {
                let slot = &mut counts[(key - min_key) as usize];
                output[*slot] = item;
                *slot += 1;
            }
        }
        return output;
    }

    let mut all = Vec::with_capacity(total_count);
    for band in bands {
        all.extend(band);
    }
    // Stable sort preserves exact row-major ordering within each (level, bucket) key.
    all.sort_by_key(|&(key, _)| key);
    all.into_iter().map(|(_, item)| item).collect()
}

pub fn extract(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    max_segments: usize,
) -> Result<Vec<Segment>, String> {
    extract_strict(
        values,
        height,
        width,
        interval,
        max_segments,
        |_, segment| segment,
    )
}

fn extract_strict<T: Copy + Send>(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    max_segments: usize,
    with_level: impl Fn(f64, Segment) -> T + Sync,
) -> Result<Vec<T>, String> {
    if height.checked_mul(width) != Some(values.len()) {
        return Err("contour grid dimensions do not match its values".into());
    }
    if height < 2 || width < 2 || !interval.is_finite() || interval <= 0.0 {
        return Ok(Vec::new());
    }
    let Some((minimum, maximum)) = values
        .par_iter()
        .with_min_len(16_384)
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| (v, v))
        .reduce_with(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)))
    else {
        return Ok(Vec::new());
    };
    let first = (minimum / interval).floor() + 1.0;
    let last = (maximum / interval).floor();
    // Bound level work even when isolated finite islands have no crossings.
    if !first.is_finite()
        || !last.is_finite()
        || first.abs() >= (1u64 << 53) as f64
        || last.abs() >= (1u64 << 53) as f64
        || last - first >= 100_000.0
    {
        return Err(TOO_DENSE.into());
    }
    let first_step = first as i64;
    let last_step = last as i64;
    let levels: Vec<f64> = (first_step..=last_step)
        .map(|step| step as f64 * interval)
        .collect();
    if levels.is_empty() {
        return Ok(Vec::new());
    }

    let limit = max_segments.min(100_000);
    let cell_rows = height - 1;
    let total_cells = cell_rows.saturating_mul(width - 1);
    let global_count = AtomicUsize::new(0);
    let exceeded = AtomicBool::new(false);

    let rank_bytes_per_band = width.saturating_mul(2 * std::mem::size_of::<u32>()).max(1);
    let max_bands_by_mem = (MAX_PARALLEL_RANK_BYTES / rank_bytes_per_band).max(1);
    let bands: Vec<Vec<(u32, T)>> = if total_cells >= PARALLEL_MIN_CELLS
        && cell_rows >= PARALLEL_MIN_ROWS_PER_BAND * 2
        && max_bands_by_mem >= 2
    {
        let num_bands = (rayon::current_num_threads() * 2)
            .min(cell_rows / PARALLEL_MIN_ROWS_PER_BAND)
            .min(max_bands_by_mem)
            .max(1);
        let rows_per_band = cell_rows.div_ceil(num_bands);
        let ranges: Vec<(usize, usize)> = (0..num_bands)
            .filter_map(|band| {
                let start = band * rows_per_band;
                if start >= cell_rows {
                    return None;
                }
                Some((start, (start + rows_per_band).min(cell_rows)))
            })
            .collect();
        let results: Result<Vec<Vec<(u32, T)>>, ()> = ranges
            .into_par_iter()
            .map(|(row_start, row_end)| {
                extract_band_strict(
                    values,
                    width,
                    row_start,
                    row_end,
                    &levels,
                    first_step,
                    interval,
                    limit,
                    &global_count,
                    &exceeded,
                    &with_level,
                )
            })
            .collect();
        results.map_err(|()| TOO_DENSE.to_owned())?
    } else {
        let single = extract_band_strict(
            values,
            width,
            0,
            cell_rows,
            &levels,
            first_step,
            interval,
            limit,
            &global_count,
            &exceeded,
            &with_level,
        )
        .map_err(|()| TOO_DENSE.to_owned())?;
        vec![single]
    };

    let total_count: usize = bands.iter().map(Vec::len).sum();
    if exceeded.load(Ordering::Relaxed) || total_count > limit {
        return Err(TOO_DENSE.into());
    }
    Ok(assemble_ordered(bands, total_count))
}

/// Complete display geometry, with the requested interval and at most 100,000 segments.
///
/// Ordinary fields retain the strict extractor's geometry and ordering. On a density
/// failure, progressively larger cells sample the original grid (never a filtered
/// weather field). All original samples inside an enlarged cell must be finite.
/// Thus a display segment cannot cross a missing-data hole hidden by downsampling.
///
/// Sampling steps double, retaining the last row/column even for uneven dimensions.
/// Crossings use those original coordinates; projection must still use the original
/// height and width. Affine fields are exact before projection's existing rounding.
/// For other fields, a crossing is bracketed by original edge samples, with spatial
/// uncertainty no greater than that enlarged edge's span. Subcell closed features
/// can disappear; this display approximation is not a replacement for weather data.
pub fn extract_display(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    max_segments: usize,
) -> Result<Vec<Segment>, String> {
    extract_display_levels(values, height, width, interval, max_segments)
        .map(|segments| segments.into_iter().map(|(_, segment)| segment).collect())
}

/// Display segments paired with the actual level used by marching squares.
///
/// Levels are computed during extraction, including adaptive attempts; callers
/// must not infer them from output order or resample the original weather field.
/// An over-budget attempt is discarded in full, never truncated. If even one cell
/// needs more levels than the budget permits, this returns `TOO_DENSE` rather than
/// widening the interval. Auxiliary memory is O(min(max_segments, 100,000)); no
/// reduced grid, mask, or list of levels is allocated. Each fallback attempt scans
/// at most four times the original sample count and visits at most the segment
/// limit's worth of levels. There are O(log(max(height, width))) attempts.
pub fn extract_display_levels(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    max_segments: usize,
) -> Result<Vec<(f64, Segment)>, String> {
    match extract_strict(
        values,
        height,
        width,
        interval,
        max_segments,
        |level, segment| (level, segment),
    ) {
        Ok(segments) => return Ok(segments),
        Err(error) if error == TOO_DENSE => (),
        Err(error) => return Err(error),
    }
    let limit = max_segments.min(100_000);
    if limit == 0 {
        return Err(TOO_DENSE.into());
    }
    // Shape/interval validation belongs to the strict extractor above.
    // Each adaptive attempt otherwise scans overlapping rectangles for gaps.
    let all_finite = values
        .par_iter()
        .with_min_len(16_384)
        .all(|v| v.is_finite());
    let maximum_stride = (height - 1).max(width - 1);
    let mut stride = 2.min(maximum_stride);
    loop {
        if let Ok(segments) =
            extract_display_at_stride(values, height, width, interval, limit, stride, all_finite)
        {
            return Ok(segments);
        }
        if stride == maximum_stride {
            return Err(TOO_DENSE.into());
        }
        stride = stride.saturating_mul(2).min(maximum_stride);
    }
}

fn extract_display_at_stride(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    limit: usize,
    stride: usize,
    all_finite: bool,
) -> Result<Vec<(f64, Segment)>, String> {
    let strided_rows = (height - 1).div_ceil(stride);
    let col_count = (width - 1).div_ceil(stride);
    let total_strided_cells = strided_rows.saturating_mul(col_count);

    let extract_row_range = |idx_start: usize,
                             idx_end: usize,
                             global_work: &AtomicUsize,
                             global_segs: &AtomicUsize,
                             exceeded: &AtomicBool|
     -> Result<Vec<(f64, Segment)>, ()> {
        let mut out = Vec::new();
        let mut local_work = 0usize;
        let mut local_segs = 0usize;
        for row_idx in idx_start..idx_end {
            let row = row_idx * stride;
            let next_row = row.saturating_add(stride).min(height - 1);
            let y = row as f64;
            let next_y = next_row as f64;
            let dy = (next_row - row) as f64;
            let row_off = row * width;
            let next_row_off = next_row * width;
            for col in (0..width - 1).step_by(stride) {
                if exceeded.load(Ordering::Relaxed) {
                    return Err(());
                }
                let next_col = col.saturating_add(stride).min(width - 1);
                if !all_finite
                    && !(row..=next_row).all(|r| {
                        values[r * width + col..=r * width + next_col]
                            .iter()
                            .all(|value| value.is_finite())
                    })
                {
                    continue;
                }
                let a = values[row_off + col];
                let b = values[row_off + next_col];
                let c = values[next_row_off + col];
                let d = values[next_row_off + next_col];
                let minimum = a.min(b).min(c).min(d);
                let maximum = a.max(b).max(c).max(d);
                let first = (minimum / interval).floor() + 1.0;
                let last = (maximum / interval).floor();
                if !first.is_finite()
                    || !last.is_finite()
                    || first.abs() >= (1u64 << 53) as f64
                    || last.abs() >= (1u64 << 53) as f64
                {
                    exceeded.store(true, Ordering::Relaxed);
                    return Err(());
                }
                if first > last {
                    continue;
                }
                let cell_levels = (last - first) + 1.0;
                if cell_levels > limit as f64 {
                    exceeded.store(true, Ordering::Relaxed);
                    return Err(());
                }
                let cell_levels_usize = cell_levels as usize;
                local_work += cell_levels_usize;
                if local_work >= ATOMIC_FLUSH_STRIDE
                    || global_work
                        .load(Ordering::Relaxed)
                        .saturating_add(local_work)
                        > limit
                {
                    let prev = global_work.fetch_add(local_work, Ordering::Relaxed);
                    let total = prev.saturating_add(local_work);
                    local_work = 0;
                    if total > limit {
                        exceeded.store(true, Ordering::Relaxed);
                        return Err(());
                    }
                }
                let x = col as f64;
                let next_x = next_col as f64;
                let dx = (next_col - col) as f64;
                let mut step = first;
                while step <= last {
                    let level = step * interval;
                    let f0 = crossing(a, b, level);
                    let f1 = crossing(b, d, level);
                    let f2 = crossing(c, d, level);
                    let f3 = crossing(a, c, level);
                    let code = u8::from(f0.is_finite())
                        | (u8::from(f1.is_finite()) << 1)
                        | (u8::from(f2.is_finite()) << 2)
                        | (u8::from(f3.is_finite()) << 3);
                    let added = match code {
                        3 | 5 | 6 | 9 | 10 | 12 => 1usize,
                        15 => 2usize,
                        _ => {
                            step += 1.0;
                            continue;
                        }
                    };
                    local_segs += added;
                    if local_segs >= ATOMIC_FLUSH_STRIDE
                        || global_segs
                            .load(Ordering::Relaxed)
                            .saturating_add(local_segs)
                            > limit
                    {
                        let prev = global_segs.fetch_add(local_segs, Ordering::Relaxed);
                        let total = prev.saturating_add(local_segs);
                        local_segs = 0;
                        if total > limit {
                            exceeded.store(true, Ordering::Relaxed);
                            return Err(());
                        }
                    }
                    let p0 = (x + f0 * dx, y);
                    let p1 = (next_x, y + f1 * dy);
                    let p2 = (x + f2 * dx, next_y);
                    let p3 = (x, y + f3 * dy);
                    match code {
                        3 => out.push((level, (p0, p1))),
                        5 => out.push((level, (p0, p2))),
                        6 => out.push((level, (p1, p2))),
                        9 => out.push((level, (p0, p3))),
                        10 => out.push((level, (p1, p3))),
                        12 => out.push((level, (p2, p3))),
                        15 => {
                            out.push((level, (p0, p1)));
                            out.push((level, (p2, p3)));
                        }
                        _ => unreachable!(),
                    }
                    step += 1.0;
                }
            }
        }
        if local_work > 0 {
            let prev = global_work.fetch_add(local_work, Ordering::Relaxed);
            if prev.saturating_add(local_work) > limit {
                exceeded.store(true, Ordering::Relaxed);
                return Err(());
            }
        }
        if local_segs > 0 {
            let prev = global_segs.fetch_add(local_segs, Ordering::Relaxed);
            if prev.saturating_add(local_segs) > limit {
                exceeded.store(true, Ordering::Relaxed);
                return Err(());
            }
        }
        Ok(out)
    };

    let global_work = AtomicUsize::new(0);
    let global_segs = AtomicUsize::new(0);
    let exceeded = AtomicBool::new(false);

    if total_strided_cells >= PARALLEL_MIN_CELLS && strided_rows >= 16 {
        let num_bands = (rayon::current_num_threads() * 2)
            .min(strided_rows / 8)
            .max(1);
        let chunk_len = strided_rows.div_ceil(num_bands);
        let parts: Result<Vec<Vec<(f64, Segment)>>, ()> = (0..num_bands)
            .into_par_iter()
            .map(|band| {
                let start = band * chunk_len;
                if start >= strided_rows {
                    return Ok(Vec::new());
                }
                let end = (start + chunk_len).min(strided_rows);
                extract_row_range(start, end, &global_work, &global_segs, &exceeded)
            })
            .collect();
        let parts = parts.map_err(|()| TOO_DENSE.to_owned())?;
        let total: usize = parts.iter().map(Vec::len).sum();
        if exceeded.load(Ordering::Relaxed)
            || global_work.load(Ordering::Relaxed) > limit
            || total > limit
        {
            return Err(TOO_DENSE.into());
        }
        let mut output = Vec::with_capacity(total);
        for part in parts {
            output.extend(part);
        }
        Ok(output)
    } else {
        let output = extract_row_range(0, strided_rows, &global_work, &global_segs, &exceeded)
            .map_err(|()| TOO_DENSE.to_owned())?;
        if exceeded.load(Ordering::Relaxed)
            || global_work.load(Ordering::Relaxed) > limit
            || output.len() > limit
        {
            return Err(TOO_DENSE.into());
        }
        Ok(output)
    }
}

pub fn project(
    segments: &mut [Segment],
    height: usize,
    width: usize,
    bounds: (f64, f64, f64, f64),
) -> Result<(), String> {
    let projection = Projection::new(height, width, bounds)?;
    for segment in segments {
        for point in [&mut segment.0, &mut segment.1] {
            let [lon, lat] = projection.point([point.0, point.1]);
            *point = (lon, lat);
        }
    }
    Ok(())
}

pub(crate) struct Projection {
    width: f64,
    height: f64,
    west: f64,
    north: f64,
    longitude_span: f64,
    latitude_span: f64,
}

impl Projection {
    pub(crate) fn new(
        height: usize,
        width: usize,
        (west, east, south, north): (f64, f64, f64, f64),
    ) -> Result<Self, String> {
        if width == 0
            || height == 0
            || !(-180.0..=180.0).contains(&west)
            || !(-180.0..=180.0).contains(&east)
            || !(-90.0..=90.0).contains(&south)
            || !(-90.0..=90.0).contains(&north)
            || west >= east
            || south >= north
        {
            return Err("contour bounds are invalid".into());
        }
        Ok(Self {
            width: width as f64,
            height: height as f64,
            west,
            north,
            longitude_span: east - west,
            latitude_span: north - south,
        })
    }

    pub(crate) fn point(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let longitude = self.west + (x + 0.5) * self.longitude_span / self.width;
        let latitude = self.north - (y + 0.5) * self.latitude_span / self.height;
        [longitude, latitude].map(round_coordinate)
    }
}

fn round_coordinate(coordinate: f64) -> f64 {
    const SCALE: f64 = 100_000.0;
    let scaled = coordinate * SCALE;
    // Multiplication can round a near-halfway value onto the tie. Keep the
    // original decimal rounding in that case, with no string on the common path.
    if scaled.fract().abs() == 0.5 {
        format!("{coordinate:.5}")
            .parse()
            .expect("formatted finite coordinate")
    } else {
        scaled.round() / SCALE
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod display_tests;
