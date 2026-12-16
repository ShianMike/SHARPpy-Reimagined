//! First finite height bracket for terrain-relative model fields.

use rayon::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Precision {
    pub heights_f32: bool,
    pub values_f32: bool,
    pub target_f32: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum TargetSlice<'a> {
    Single(&'a [f32]),
    Double(&'a [f64]),
}

const TILE_CELLS: usize = 2048;
const SCAN_BLOCK: usize = 64;

fn dispatch_tiles(output: &mut [f64], run_tile: impl Fn(usize, &mut [f64]) + Sync) {
    if output.len() >= TILE_CELLS * 2 {
        output
            .par_chunks_mut(TILE_CELLS)
            .enumerate()
            .for_each(|(tile_idx, out_tile)| run_tile(tile_idx, out_tile));
    } else {
        for (tile_idx, out_tile) in output.chunks_mut(TILE_CELLS).enumerate() {
            run_tile(tile_idx, out_tile);
        }
    }
}

#[inline(always)]
fn finalize_missing(
    out_tile: &mut [f64],
    resolved: &[bool; TILE_CELLS],
    remaining: usize,
    missing_val: f64,
) {
    let len = out_tile.len();
    if remaining == len {
        out_tile.fill(missing_val);
    } else if remaining > 0 {
        for i in 0..len {
            if !resolved[i] {
                out_tile[i] = missing_val;
            }
        }
    }
}

#[inline(always)]
fn candidate_f64(
    low: f64,
    high: f64,
    v_lo: f64,
    v_hi: f64,
    target: f64,
    precision: Precision,
) -> f64 {
    let depth = if precision.heights_f32 {
        (high as f32 - low as f32) as f64
    } else {
        high - low
    };
    // NumPy rounds the input subtraction/division before its f64 weight buffer.
    let weight = if precision.heights_f32 && precision.target_f32 {
        ((target as f32 - low as f32) / depth as f32) as f64
    } else {
        (target - low) / depth
    };
    let delta = if precision.values_f32 {
        (v_hi as f32 - v_lo as f32) as f64
    } else {
        v_hi - v_lo
    };
    v_lo + delta * weight
}

pub(crate) fn interpolate_into(
    heights: &[f64],
    values: &[f64],
    target: &[f64],
    levels: usize,
    precision: Precision,
    missing: f64,
    output: &mut [f64],
) {
    let cells = target.len();
    assert_eq!(output.len(), cells);
    let missing_val = (missing as f32) as f64;
    if cells == 0 {
        return;
    }
    if levels < 2 {
        output.fill(missing_val);
        return;
    }
    let expected = levels
        .checked_mul(cells)
        .expect("height-grid dimensions overflow");
    assert_eq!(heights.len(), expected);
    assert_eq!(values.len(), expected);

    dispatch_tiles(output, |tile_idx, out_tile| {
        let start = tile_idx * TILE_CELLS;
        let len = out_tile.len();
        let target_tile = &target[start..start + len];
        let mut resolved = [false; TILE_CELLS];
        let mut remaining = len;
        for level in 0..levels - 1 {
            let base = level * cells + start;
            let h_lo = &heights[base..base + len];
            let h_hi = &heights[base + cells..base + cells + len];
            if remaining == len {
                let mut first_block = len;
                let mut block = 0;
                while block < len {
                    let block_end = (block + SCAN_BLOCK).min(len);
                    let mut any = false;
                    for i in block..block_end {
                        let t = target_tile[i];
                        let low = h_lo[i];
                        let high = h_hi[i];
                        any |= (low <= t) & (t <= high) & (high > low);
                    }
                    if any {
                        first_block = block;
                        break;
                    }
                    block = block_end;
                }
                if first_block == len {
                    continue;
                }
                let v_lo = &values[base..base + len];
                let v_hi = &values[base + cells..base + cells + len];
                for i in first_block..len {
                    let t = target_tile[i];
                    let low = h_lo[i];
                    let high = h_hi[i];
                    if low <= t && t <= high && high > low {
                        let candidate = candidate_f64(low, high, v_lo[i], v_hi[i], t, precision);
                        if candidate.is_finite() {
                            out_tile[i] = candidate;
                            resolved[i] = true;
                            remaining -= 1;
                        }
                    }
                }
            } else {
                let v_lo = &values[base..base + len];
                let v_hi = &values[base + cells..base + cells + len];
                for i in 0..len {
                    if resolved[i] {
                        continue;
                    }
                    let t = target_tile[i];
                    let low = h_lo[i];
                    let high = h_hi[i];
                    if low <= t && t <= high && high > low {
                        let candidate = candidate_f64(low, high, v_lo[i], v_hi[i], t, precision);
                        if candidate.is_finite() {
                            out_tile[i] = candidate;
                            resolved[i] = true;
                            remaining -= 1;
                        }
                    }
                }
            }
            if remaining == 0 {
                break;
            }
        }
        finalize_missing(out_tile, &resolved, remaining, missing_val);
    });
}

#[cfg(test)]
pub(crate) fn interpolate(
    heights: &[f64],
    values: &[f64],
    target: &[f64],
    levels: usize,
    precision: Precision,
    missing: f64,
) -> Vec<f64> {
    let mut output = vec![0.0_f64; target.len()];
    interpolate_into(
        heights,
        values,
        target,
        levels,
        precision,
        missing,
        &mut output,
    );
    output
}

pub(crate) fn interpolate_f32_into(
    heights: &[f32],
    values: &[f32],
    target: TargetSlice<'_>,
    levels: usize,
    missing: f64,
    output: &mut [f64],
) {
    let cells = output.len();
    let target_len = match target {
        TargetSlice::Single(slice) => slice.len(),
        TargetSlice::Double(slice) => slice.len(),
    };
    assert_eq!(target_len, cells);
    let missing_val = (missing as f32) as f64;
    if cells == 0 {
        return;
    }
    if levels < 2 {
        output.fill(missing_val);
        return;
    }
    let expected = levels
        .checked_mul(cells)
        .expect("height-grid dimensions overflow");
    assert_eq!(heights.len(), expected);
    assert_eq!(values.len(), expected);

    match target {
        TargetSlice::Single(target) => dispatch_tiles(output, |tile_idx, out_tile| {
            let start = tile_idx * TILE_CELLS;
            let len = out_tile.len();
            let target_tile = &target[start..start + len];
            let mut resolved = [false; TILE_CELLS];
            let mut remaining = len;
            for level in 0..levels - 1 {
                let base = level * cells + start;
                let h_lo = &heights[base..base + len];
                let h_hi = &heights[base + cells..base + cells + len];
                if remaining == len {
                    let mut first_block = len;
                    let mut block = 0;
                    while block < len {
                        let block_end = (block + SCAN_BLOCK).min(len);
                        let mut any = false;
                        for i in block..block_end {
                            let t = target_tile[i];
                            let low = h_lo[i];
                            let high = h_hi[i];
                            any |= (low <= t) & (t <= high) & (high > low);
                        }
                        if any {
                            first_block = block;
                            break;
                        }
                        block = block_end;
                    }
                    if first_block == len {
                        continue;
                    }
                    let v_lo = &values[base..base + len];
                    let v_hi = &values[base + cells..base + cells + len];
                    for i in first_block..len {
                        let t = target_tile[i];
                        let low = h_lo[i];
                        let high = h_hi[i];
                        if low <= t && t <= high && high > low {
                            let weight = f64::from((t - low) / (high - low));
                            let delta = f64::from(v_hi[i] - v_lo[i]);
                            let candidate = f64::from(v_lo[i]) + delta * weight;
                            if candidate.is_finite() {
                                out_tile[i] = candidate;
                                resolved[i] = true;
                                remaining -= 1;
                            }
                        }
                    }
                } else {
                    let v_lo = &values[base..base + len];
                    let v_hi = &values[base + cells..base + cells + len];
                    for i in 0..len {
                        if resolved[i] {
                            continue;
                        }
                        let t = target_tile[i];
                        let low = h_lo[i];
                        let high = h_hi[i];
                        if low <= t && t <= high && high > low {
                            let weight = f64::from((t - low) / (high - low));
                            let delta = f64::from(v_hi[i] - v_lo[i]);
                            let candidate = f64::from(v_lo[i]) + delta * weight;
                            if candidate.is_finite() {
                                out_tile[i] = candidate;
                                resolved[i] = true;
                                remaining -= 1;
                            }
                        }
                    }
                }
                if remaining == 0 {
                    break;
                }
            }
            finalize_missing(out_tile, &resolved, remaining, missing_val);
        }),
        TargetSlice::Double(target) => dispatch_tiles(output, |tile_idx, out_tile| {
            let start = tile_idx * TILE_CELLS;
            let len = out_tile.len();
            let target_tile = &target[start..start + len];
            let mut resolved = [false; TILE_CELLS];
            let mut remaining = len;
            for level in 0..levels - 1 {
                let base = level * cells + start;
                let h_lo = &heights[base..base + len];
                let h_hi = &heights[base + cells..base + cells + len];
                if remaining == len {
                    let mut first_block = len;
                    let mut block = 0;
                    while block < len {
                        let block_end = (block + SCAN_BLOCK).min(len);
                        let mut any = false;
                        for i in block..block_end {
                            let t = target_tile[i];
                            let low = f64::from(h_lo[i]);
                            let high = f64::from(h_hi[i]);
                            any |= (low <= t) & (t <= high) & (high > low);
                        }
                        if any {
                            first_block = block;
                            break;
                        }
                        block = block_end;
                    }
                    if first_block == len {
                        continue;
                    }
                    let v_lo = &values[base..base + len];
                    let v_hi = &values[base + cells..base + cells + len];
                    for i in first_block..len {
                        let t = target_tile[i];
                        let low = f64::from(h_lo[i]);
                        let high = f64::from(h_hi[i]);
                        if low <= t && t <= high && high > low {
                            let depth = f64::from(h_hi[i] - h_lo[i]);
                            let weight = (t - low) / depth;
                            let delta = f64::from(v_hi[i] - v_lo[i]);
                            let candidate = f64::from(v_lo[i]) + delta * weight;
                            if candidate.is_finite() {
                                out_tile[i] = candidate;
                                resolved[i] = true;
                                remaining -= 1;
                            }
                        }
                    }
                } else {
                    let v_lo = &values[base..base + len];
                    let v_hi = &values[base + cells..base + cells + len];
                    for i in 0..len {
                        if resolved[i] {
                            continue;
                        }
                        let t = target_tile[i];
                        let low = f64::from(h_lo[i]);
                        let high = f64::from(h_hi[i]);
                        if low <= t && t <= high && high > low {
                            let depth = f64::from(h_hi[i] - h_lo[i]);
                            let weight = (t - low) / depth;
                            let delta = f64::from(v_hi[i] - v_lo[i]);
                            let candidate = f64::from(v_lo[i]) + delta * weight;
                            if candidate.is_finite() {
                                out_tile[i] = candidate;
                                resolved[i] = true;
                                remaining -= 1;
                            }
                        }
                    }
                }
                if remaining == 0 {
                    break;
                }
            }
            finalize_missing(out_tile, &resolved, remaining, missing_val);
        }),
    }
}

#[cfg(test)]
mod tests;
