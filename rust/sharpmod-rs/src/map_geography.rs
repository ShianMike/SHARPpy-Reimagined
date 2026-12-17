//! Map geography presentation: boundaries, label declutter, scale, contrast.
//!
//! Rust mirror of `sharpmod.maps.map_geography`: the boundary paint
//! hierarchy and stroke widths, the adaptive place-label density tiers, the
//! importance-ordered declutter pass with its deterministic viewport
//! round-robin, the projection-aware scale bar arithmetic, and the WCAG
//! luminance/contrast helpers.  Everything here is UI-free and total.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyTuple};
use std::collections::HashMap;
use std::sync::LazyLock;

const BOUNDARY_ZORDER: [&str; 4] = ["states", "countries", "lakes", "coastline"];
const LABEL_SPAN_STANDARD: f64 = 30.0;
const LABEL_SPAN_DENSE: f64 = 12.0;
const LABEL_MIN_SEPARATION_PX: f64 = 48.0;
const LABEL_MAX_COUNT: i64 = 40;
const SCALE_BAR_STEPS_KM: [f64; 10] = [
    10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0,
];
const SCALE_BAR_TARGET_PX: f64 = 120.0;
const KM_PER_MILE: f64 = 1.609344;

/// Bounds for a float that converts to i64 without overflow.
const I64_SAFE_MIN: f64 = -9.2e18;
const I64_SAFE_MAX: f64 = 9.2e18;

/// One `(importance, x, y, label)` label candidate.
#[derive(Clone, Debug)]
struct Candidate {
    importance: i64,
    x: f64,
    y: f64,
    label: String,
}

/// CPython's two-argument `max` keeps NaN when it comes first and the other
/// operand otherwise; this reproduces that ordering.
fn py_max(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

fn parse_integer(value: &Bound<'_, PyAny>) -> Option<i64> {
    if let Ok(small) = value.extract::<i64>() {
        return Some(small);
    }
    let wide = value.extract::<f64>().ok()?;
    if !wide.is_finite() || !(I64_SAFE_MIN..=I64_SAFE_MAX).contains(&wide) {
        return None;
    }
    Some(wide.trunc() as i64)
}

fn boundary_draw_order_core(names: &[String]) -> Vec<String> {
    let mut ordered = Vec::with_capacity(names.len());
    for known in BOUNDARY_ZORDER {
        if names.iter().any(|name| name == known) {
            ordered.push(known.to_string());
        }
    }
    for name in names {
        if !BOUNDARY_ZORDER.contains(&name.as_str()) {
            ordered.push(name.clone());
        }
    }
    ordered
}

fn boundary_base_width(family: &str) -> f64 {
    match family {
        "states" => 1.0,
        "countries" => 1.2,
        "lakes" => 1.1,
        "coastline" => 1.4,
        _ => 1.0,
    }
}

fn boundary_width_core(base: f64, scale: f64) -> f64 {
    let clamped = scale.clamp(0.5, 2.0);
    (base * clamped * 1000.0).round_ties_even() / 1000.0
}

/// The caller has already applied the `value or "standard"` truthiness rule;
/// this works on the resulting text.
fn normalise_label_density_core(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("off") {
        "off".to_string()
    } else if trimmed.eq_ignore_ascii_case("sparse") {
        "sparse".to_string()
    } else if trimmed.eq_ignore_ascii_case("dense") {
        "dense".to_string()
    } else {
        "standard".to_string()
    }
}

fn normalise_density(value: &Bound<'_, PyAny>) -> PyResult<String> {
    if !value.is_truthy()? {
        return Ok("standard".to_string());
    }
    Ok(normalise_label_density_core(value.str()?.to_str()?))
}

fn labels_visible_core(density: &str, lon_span: f64) -> (bool, bool, bool) {
    if density == "off" {
        return (false, false, false);
    }
    let span = lon_span.abs();
    let span = if span.is_finite() {
        span
    } else {
        f64::INFINITY
    };
    if density == "sparse" {
        return (true, false, false);
    }
    if density == "dense" {
        return (true, span <= LABEL_SPAN_STANDARD, span <= LABEL_SPAN_DENSE);
    }
    (true, span <= LABEL_SPAN_STANDARD, false)
}

/// Centre-out y/x order over `valid` indices for callers without a viewport.
fn push_spread_without_viewport(
    valid: &[Candidate],
    slice: &[(i64, usize)],
    ordered_indices: &mut Vec<usize>,
) {
    if slice.is_empty() {
        return;
    }
    let centre_y = slice.iter().map(|&(_, idx)| valid[idx].y).sum::<f64>() / slice.len() as f64;
    let start = ordered_indices.len();
    ordered_indices.extend(slice.iter().map(|&(_, idx)| idx));
    ordered_indices[start..].sort_by(|&ia, &ib| {
        let a = &valid[ia];
        let b = &valid[ib];
        (a.y - centre_y)
            .abs()
            .total_cmp(&(b.y - centre_y).abs())
            .then_with(|| a.x.total_cmp(&b.x))
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.label.cmp(&b.label))
    });
}

fn cell_index(value: f64, cell_size: f64, cells: i64) -> i64 {
    let position = (value / cell_size) as i64;
    if position < 0 {
        return 0;
    }
    position.min(cells - 1)
}

/// Deterministic viewport grid round-robin over `valid` indices: one
/// candidate from each occupied screen cell before a second from any cell,
/// checkerboard phase first.
#[allow(clippy::too_many_arguments)]
fn push_spread_with_viewport(
    valid: &[Candidate],
    slice: &[(i64, usize)],
    minimum: f64,
    cap: i64,
    viewport: (f64, f64),
    ordered_indices: &mut Vec<usize>,
    tagged_scratch: &mut Vec<(u8, i64, i64, usize)>,
    cell_runs: &mut Vec<(usize, usize)>,
) {
    if slice.is_empty() {
        return;
    }
    let (viewport_w, viewport_h) = viewport;
    let aspect = viewport_w / viewport_h;
    let rounded = (cap.max(1) as f64 * aspect).sqrt().round_ties_even() as i64;
    let mut columns = rounded.max(1);
    let mut rows = (cap.max(1) / columns).max(1);
    columns = columns.min(((viewport_w / (minimum * 2.5).max(1.0)) as i64).max(1));
    rows = rows.min(((viewport_h / (minimum * 1.6).max(1.0)) as i64).max(1));
    while columns.saturating_mul(rows) > cap.max(1) {
        if columns >= rows && columns > 1 {
            columns -= 1;
        } else if rows > 1 {
            rows -= 1;
        } else {
            break;
        }
    }
    let cell_w = viewport_w / columns as f64;
    let cell_h = viewport_h / rows as f64;
    tagged_scratch.clear();
    for &(_, idx) in slice {
        let item = &valid[idx];
        let col = cell_index(item.x, cell_w, columns);
        let row = cell_index(item.y, cell_h, rows);
        let phase = ((row + col) & 1) as u8;
        tagged_scratch.push((phase, row, col, idx));
    }
    let mid_row = (rows - 1) as f64 / 2.0;
    let mid_col = (columns - 1) as f64 / 2.0;
    tagged_scratch.sort_by(|&(p1, r1, c1, i1), &(p2, r2, c2, i2)| {
        p1.cmp(&p2)
            .then_with(|| {
                (r1 as f64 - mid_row)
                    .abs()
                    .total_cmp(&(r2 as f64 - mid_row).abs())
            })
            .then_with(|| {
                (c1 as f64 - mid_col)
                    .abs()
                    .total_cmp(&(c2 as f64 - mid_col).abs())
            })
            .then_with(|| r1.cmp(&r2))
            .then_with(|| c1.cmp(&c2))
            .then_with(|| {
                let a = &valid[i1];
                let b = &valid[i2];
                a.label
                    .cmp(&b.label)
                    .then_with(|| a.y.total_cmp(&b.y))
                    .then_with(|| a.x.total_cmp(&b.x))
            })
    });
    cell_runs.clear();
    let mut start = 0usize;
    let mut max_depth = 0usize;
    while start < tagged_scratch.len() {
        let (_, row, col, _) = tagged_scratch[start];
        let mut end = start + 1;
        while end < tagged_scratch.len()
            && tagged_scratch[end].1 == row
            && tagged_scratch[end].2 == col
        {
            end += 1;
        }
        cell_runs.push((start, end));
        max_depth = max_depth.max(end - start);
        start = end;
    }
    for depth in 0..max_depth {
        for &(run_start, run_end) in cell_runs.iter() {
            if run_start + depth < run_end {
                ordered_indices.push(tagged_scratch[run_start + depth].3);
            }
        }
    }
}

#[inline]
fn within_min_distance(x: f64, y: f64, px: f64, py: f64, minimum: f64) -> bool {
    if !minimum.is_finite() {
        return (x - px).hypot(y - py) < minimum;
    }
    let dx = (x - px).abs();
    dx < minimum && {
        let dy = (y - py).abs();
        dy < minimum && dx.hypot(dy) < minimum
    }
}

fn within_reserved_rects(
    candidate_rect: (f64, f64, f64, f64),
    reserved: &[(f64, f64, f64, f64)],
) -> bool {
    reserved.iter().any(|&(rx, ry, rw, rh)| {
        candidate_rect.0 < rx + rw + 4.0
            && candidate_rect.0 + candidate_rect.2 + 4.0 > rx
            && candidate_rect.1 < ry + rh + 2.0
            && candidate_rect.1 + candidate_rect.3 + 2.0 > ry
    })
}

fn push_candidate_if_finite_point(x: f64, y: f64, placed: &mut Vec<(f64, f64)>) {
    if x.is_finite() && y.is_finite() {
        placed.push((x, y));
    }
}

fn push_rect_from_fields(fields: [&Bound<'_, PyAny>; 4], reserved: &mut Vec<(f64, f64, f64, f64)>) {
    let mut values = [0.0f64; 4];
    for (slot, field) in values.iter_mut().zip(fields) {
        match field.extract::<f64>() {
            Ok(value) if value.is_finite() => *slot = value,
            _ => return,
        }
    }
    let [rx, ry, rw, rh] = values;
    if rw >= 0.0 && rh >= 0.0 {
        reserved.push((rx, ry, rw, rh));
    }
}

struct PlacedGrid {
    cols: isize,
    rows: isize,
    minimum: f64,
    heads: Vec<u32>,
    next: Vec<u32>,
    overflow: Vec<(f64, f64)>,
}

impl PlacedGrid {
    fn try_new(
        placed: &[(f64, f64)],
        viewport: Option<(f64, f64)>,
        minimum: f64,
        candidate_count: usize,
        cap_usize: usize,
    ) -> Option<Self> {
        let (vw, vh) = viewport?;
        if !minimum.is_finite()
            || minimum <= 0.0
            || candidate_count < 128
            || (cap_usize < 64 && placed.len() < 64)
            || !vw.is_finite()
            || !vh.is_finite()
            || ((vw / minimum) + 3.0) * ((vh / minimum) + 3.0) > 16_384.0
        {
            return None;
        }
        let cols = ((vw / minimum).ceil() as isize).max(1) + 3;
        let rows = ((vh / minimum).ceil() as isize).max(1) + 3;
        let mut grid = Self {
            cols,
            rows,
            minimum,
            heads: vec![u32::MAX; (cols * rows) as usize],
            next: Vec::with_capacity(placed.len()),
            overflow: Vec::new(),
        };
        for &(px, py) in placed {
            grid.insert(px, py);
        }
        Some(grid)
    }

    fn cell_of(&self, px: f64, py: f64) -> Option<(isize, isize)> {
        if !px.is_finite() || !py.is_finite() {
            return None;
        }
        let cx = (px / self.minimum).floor() + 1.0;
        let cy = (py / self.minimum).floor() + 1.0;
        if cx >= 0.0 && cx < self.cols as f64 && cy >= 0.0 && cy < self.rows as f64 {
            Some((cx as isize, cy as isize))
        } else {
            None
        }
    }

    fn insert(&mut self, px: f64, py: f64) {
        let slot = self.next.len() as u32;
        if let Some((cx, cy)) = self.cell_of(px, py) {
            let bucket = (cy * self.cols + cx) as usize;
            self.next.push(self.heads[bucket]);
            self.heads[bucket] = slot;
        } else {
            self.next.push(u32::MAX);
            self.overflow.push((px, py));
        }
    }

    fn has_near(&self, x: f64, y: f64, placed: &[(f64, f64)]) -> bool {
        if self
            .overflow
            .iter()
            .any(|&(px, py)| within_min_distance(x, y, px, py, self.minimum))
        {
            return true;
        }
        let Some((cx, cy)) = self.cell_of(x, y) else {
            return placed
                .iter()
                .any(|&(px, py)| within_min_distance(x, y, px, py, self.minimum));
        };
        let min_cx = (cx - 1).max(0);
        let max_cx = (cx + 1).min(self.cols - 1);
        let min_cy = (cy - 1).max(0);
        let max_cy = (cy + 1).min(self.rows - 1);
        for ny in min_cy..=max_cy {
            let row_base = ny * self.cols;
            for nx in min_cx..=max_cx {
                let mut cur = self.heads[(row_base + nx) as usize];
                while cur != u32::MAX {
                    let (px, py) = placed[cur as usize];
                    if within_min_distance(x, y, px, py, self.minimum) {
                        return true;
                    }
                    cur = self.next[cur as usize];
                }
            }
        }
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn declutter_core(
    mut valid: Vec<Candidate>,
    protected: &[(f64, f64)],
    protected_rects: &[(f64, f64, f64, f64)],
    minimum: f64,
    cap: i64,
    widths: &HashMap<String, f64>,
    always_keep: Option<i64>,
    viewport: Option<(f64, f64)>,
) -> Vec<(i64, f64, f64, String)> {
    if cap <= 0 || valid.is_empty() {
        return Vec::new();
    }
    let mut tier_indices: Vec<(i64, usize)> = valid
        .iter()
        .enumerate()
        .map(|(idx, candidate)| (candidate.importance, idx))
        .collect();
    tier_indices.sort_by_key(|&(importance, _)| importance);

    let mut ordered_indices: Vec<usize> = Vec::with_capacity(valid.len());
    let mut tagged_scratch: Vec<(u8, i64, i64, usize)> = Vec::new();
    let mut cell_runs: Vec<(usize, usize)> = Vec::new();
    for slice in tier_indices.chunk_by(|a, b| a.0 == b.0) {
        if slice[0].0 == 1 {
            // Curated population order is the continental tie-break.
            ordered_indices.extend(slice.iter().map(|&(_, idx)| idx));
            continue;
        }
        match viewport {
            Some(size) => push_spread_with_viewport(
                &valid,
                slice,
                minimum,
                cap,
                size,
                &mut ordered_indices,
                &mut tagged_scratch,
                &mut cell_runs,
            ),
            None => push_spread_without_viewport(&valid, slice, &mut ordered_indices),
        }
    }

    let cap_usize = cap as usize;
    let mut kept: Vec<(i64, f64, f64, String)> =
        Vec::with_capacity(cap_usize.min(ordered_indices.len()));
    let mut placed: Vec<(f64, f64)> = Vec::with_capacity(
        protected
            .len()
            .saturating_add(cap_usize.min(ordered_indices.len())),
    );
    placed.extend_from_slice(protected);
    let mut reserved: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(
        protected_rects
            .len()
            .saturating_add(cap_usize.min(ordered_indices.len())),
    );
    reserved.extend_from_slice(protected_rects);
    let mut grid =
        PlacedGrid::try_new(&placed, viewport, minimum, ordered_indices.len(), cap_usize);

    for idx in ordered_indices {
        let (importance, x, y, label) = {
            let c = &valid[idx];
            (c.importance, c.x, c.y, c.label.as_str())
        };
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let force_keep = always_keep == Some(importance);
        if !force_keep {
            let too_close = match &grid {
                Some(g) => g.has_near(x, y, &placed),
                None => placed
                    .iter()
                    .any(|&(px, py)| within_min_distance(x, y, px, py, minimum)),
            };
            if too_close {
                continue;
            }
        }
        let stored = widths.get(label).copied().unwrap_or(0.0);
        let extent = if stored.is_finite() && stored >= 0.0 {
            stored
        } else {
            0.0
        };
        let mut draw_x = x + 5.0;
        if let Some((viewport_w, _)) = viewport {
            draw_x = draw_x.min((viewport_w - extent - 4.0).max(0.0));
        }
        let candidate_rect = (draw_x, y - 13.0, extent + 8.0, 14.0);
        if !force_keep && within_reserved_rects(candidate_rect, &reserved) {
            continue;
        }
        let owned_label = std::mem::take(&mut valid[idx].label);
        kept.push((importance, x, y, owned_label));
        if let Some(g) = &mut grid {
            g.insert(x, y);
        }
        placed.push((x, y));
        reserved.push(candidate_rect);
        if kept.len() >= cap_usize {
            break;
        }
    }
    kept
}

fn push_candidate_from_four(
    f0: &Bound<'_, PyAny>,
    f1: &Bound<'_, PyAny>,
    f2: &Bound<'_, PyAny>,
    f3: &Bound<'_, PyAny>,
    valid: &mut Vec<Candidate>,
) -> PyResult<()> {
    let label_py = f3.str()?;
    let label = label_py.to_str()?;
    if label.trim().is_empty() {
        return Ok(());
    }
    let Some(importance) = parse_integer(f0) else {
        return Ok(());
    };
    let x = f1.extract::<f64>().unwrap_or(f64::NAN);
    let y = f2.extract::<f64>().unwrap_or(f64::NAN);
    valid.push(Candidate {
        importance,
        x,
        y,
        label: label.to_owned(),
    });
    Ok(())
}

fn collect_candidates(candidates: &Bound<'_, PyAny>) -> PyResult<Vec<Candidate>> {
    let mut valid: Vec<Candidate> = Vec::new();
    if !candidates.is_truthy()? {
        return Ok(valid);
    }
    if let Ok(list) = candidates.cast_exact::<PyList>() {
        valid.reserve(list.len());
    } else if let Ok(tuple) = candidates.cast_exact::<PyTuple>() {
        valid.reserve(tuple.len());
    }
    for entry in candidates.try_iter()? {
        let entry = entry?;
        if let Ok(t) = entry.cast_exact::<PyTuple>() {
            if t.len() == 4 {
                push_candidate_from_four(
                    &t.get_item(0)?,
                    &t.get_item(1)?,
                    &t.get_item(2)?,
                    &t.get_item(3)?,
                    &mut valid,
                )?;
            }
            continue;
        }
        if let Ok(l) = entry.cast_exact::<PyList>() {
            if l.len() == 4 {
                let f0 = l.get_item(0)?;
                let f1 = l.get_item(1)?;
                let f2 = l.get_item(2)?;
                let f3 = l.get_item(3)?;
                push_candidate_from_four(&f0, &f1, &f2, &f3, &mut valid)?;
            }
            continue;
        }
        let fields: Vec<Bound<'_, PyAny>> = entry.try_iter()?.collect::<PyResult<Vec<_>>>()?;
        if fields.len() == 4 {
            push_candidate_from_four(&fields[0], &fields[1], &fields[2], &fields[3], &mut valid)?;
        }
    }
    Ok(valid)
}

fn collect_widths(mapping: &Bound<'_, PyAny>, widths: &mut HashMap<String, f64>) -> PyResult<()> {
    if let Ok(dict) = mapping.cast::<PyDict>() {
        widths.reserve(dict.len());
        for (key, value) in dict.iter() {
            if let (Ok(label), Ok(width)) = (key.extract::<String>(), value.extract::<f64>()) {
                widths.insert(label, width);
            }
        }
        return Ok(());
    }
    for entry in mapping.try_iter()? {
        let entry = entry?;
        if let Ok(t) = entry.cast_exact::<PyTuple>() {
            if t.len() == 2 {
                if let (Ok(label), Ok(width)) = (
                    t.get_item(0)?.extract::<String>(),
                    t.get_item(1)?.extract::<f64>(),
                ) {
                    widths.insert(label, width);
                }
            }
            continue;
        }
        if let Ok(l) = entry.cast_exact::<PyList>() {
            if l.len() == 2 {
                let k = l.get_item(0)?;
                let v = l.get_item(1)?;
                if let (Ok(label), Ok(width)) = (k.extract::<String>(), v.extract::<f64>()) {
                    widths.insert(label, width);
                }
            }
            continue;
        }
        let fields: Vec<Bound<'_, PyAny>> = entry.try_iter()?.collect::<PyResult<Vec<_>>>()?;
        if fields.len() != 2 {
            continue;
        }
        if let (Ok(label), Ok(width)) = (fields[0].extract::<String>(), fields[1].extract::<f64>())
        {
            widths.insert(label, width);
        }
    }
    Ok(())
}

fn parse_viewport(viewport_size: Option<&Bound<'_, PyAny>>) -> PyResult<Option<(f64, f64)>> {
    let Some(value) = viewport_size else {
        return Ok(None);
    };
    let (Some(first), Some(second)) = (value.get_item(0).ok(), value.get_item(1).ok()) else {
        return Ok(None);
    };
    let (Ok(w), Ok(h)) = (first.extract::<f64>(), second.extract::<f64>()) else {
        return Ok(None);
    };
    let viewport_w = py_max(1.0, w);
    let viewport_h = py_max(1.0, h);
    if viewport_w.is_finite() && viewport_h.is_finite() {
        Ok(Some((viewport_w, viewport_h)))
    } else {
        Ok(None)
    }
}

fn km_per_pixel_core(span: f64, width: f64, latitude: f64, cos_adjusted: bool) -> f64 {
    if !span.is_finite() || !width.is_finite() || width <= 0.0 {
        return f64::NAN;
    }
    if !latitude.is_finite() {
        return f64::NAN;
    }
    let clamped = latitude.clamp(-89.0, 89.0);
    let mut squeeze = if cos_adjusted {
        (clamped * (std::f64::consts::PI / 180.0)).cos()
    } else {
        1.0
    };
    squeeze = squeeze.max(0.05);
    span / width * squeeze * 111.195
}

fn pick_scale_length_core(scale: f64, target: f64, imperial: bool) -> (f64, f64, String) {
    if !scale.is_finite() || scale <= 0.0 || !target.is_finite() || target <= 0.0 {
        return (0.0, 0.0, if imperial { "mi" } else { "km" }.to_string());
    }
    let unit = if imperial { "mi" } else { "km" };
    let mut best = 0.0f64;
    let mut best_gap = f64::INFINITY;
    for &step in SCALE_BAR_STEPS_KM.iter() {
        let length = if imperial { step / KM_PER_MILE } else { step };
        let gap = (length / scale - target).abs();
        if gap < best_gap {
            best = length;
            best_gap = gap;
        }
    }
    (best, best / scale, unit.to_string())
}

fn format_scale_length_core(value: f64, unit: &str) -> String {
    if !value.is_finite() || value <= 0.0 {
        return format!("Unknown {unit}");
    }
    let text = if value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    };
    format!("{text} {unit}")
}

static SRGB_LINEAR_LUT: LazyLock<[f64; 256]> = LazyLock::new(|| {
    std::array::from_fn(|byte| {
        let channel = byte as f64 / 255.0;
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    })
});

#[inline]
fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn parse_hex_byte(hi: u8, lo: u8) -> Option<usize> {
    match (hex_nibble(hi), hex_nibble(lo)) {
        (Some(h), Some(l)) => Some(((h << 4) | l) as usize),
        _ if hi == b'+' => hex_nibble(lo).map(usize::from),
        _ => None,
    }
}

fn luminance_core(text: &str) -> f64 {
    let bytes = text.trim().trim_start_matches('#').as_bytes();
    if bytes.len() != 6 {
        return f64::NAN;
    }
    let (Some(r), Some(g), Some(b)) = (
        parse_hex_byte(bytes[0], bytes[1]),
        parse_hex_byte(bytes[2], bytes[3]),
        parse_hex_byte(bytes[4], bytes[5]),
    ) else {
        return f64::NAN;
    };
    let lut = &*SRGB_LINEAR_LUT;
    0.2126 * lut[r] + 0.7152 * lut[g] + 0.0722 * lut[b]
}

fn luminance_of(hex_colour: &Bound<'_, PyAny>) -> PyResult<f64> {
    if !hex_colour.is_truthy()? {
        return Ok(luminance_core(""));
    }
    Ok(luminance_core(hex_colour.str()?.to_str()?))
}

fn contrast_core(first: f64, second: f64) -> f64 {
    if !first.is_finite() || !second.is_finite() {
        return f64::NAN;
    }
    let lighter = first.max(second);
    let darker = first.min(second);
    (lighter + 0.05) / (darker + 0.05)
}

/// Return known boundary families dimmest-first, unknowns last in place.
#[pyfunction]
fn geo_boundary_draw_order<'py>(
    py: Python<'py>,
    names: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let mut items: Vec<String> = Vec::new();
    for name in names.try_iter()? {
        items.push(name?.str()?.to_str()?.to_owned());
    }
    PyTuple::new(py, boundary_draw_order_core(&items))
}

/// Return the stroke width for one boundary family.
#[pyfunction]
#[pyo3(signature = (family, density_scale = None))]
fn geo_boundary_width(family: &str, density_scale: Option<&Bound<'_, PyAny>>) -> f64 {
    let scale = density_scale
        .and_then(|value| value.extract::<f64>().ok())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0);
    boundary_width_core(boundary_base_width(family), scale)
}

/// Return a valid label-density key, defaulting to `standard`.
#[pyfunction]
fn geo_normalise_label_density(value: &Bound<'_, PyAny>) -> PyResult<String> {
    normalise_density(value)
}

/// Return `(major, towns, smalls)` visibility for a view span.
#[pyfunction]
fn geo_labels_visible_for_span(
    density: &Bound<'_, PyAny>,
    lon_span: &Bound<'_, PyAny>,
) -> PyResult<(bool, bool, bool)> {
    let density = normalise_density(density)?;
    let span = lon_span.extract::<f64>().unwrap_or(f64::INFINITY);
    Ok(labels_visible_core(&density, span))
}

/// Select non-overlapping labels, most important first.
///
/// Candidates are `(importance, x, y, label)` with lower importance meaning
/// more important.  Placement honours the minimum pixel separation, the
/// protected marker positions and rectangles, optional drawn-label pixel
/// extents, and an optional exempt tier, stopping at the cap.
#[pyfunction]
#[pyo3(signature = (candidates, protected = None, protected_rects = None, min_separation_px = None, limit = None, label_widths = None, always_keep_importance = None, viewport_size = None))]
#[allow(clippy::too_many_arguments)]
fn geo_declutter_labels(
    candidates: &Bound<'_, PyAny>,
    protected: Option<&Bound<'_, PyAny>>,
    protected_rects: Option<&Bound<'_, PyAny>>,
    min_separation_px: Option<&Bound<'_, PyAny>>,
    limit: Option<&Bound<'_, PyAny>>,
    label_widths: Option<&Bound<'_, PyAny>>,
    always_keep_importance: Option<i64>,
    viewport_size: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<(i64, f64, f64, String)>> {
    let minimum = min_separation_px
        .and_then(|value| value.extract::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap_or(LABEL_MIN_SEPARATION_PX);
    let cap = limit
        .and_then(parse_integer)
        .unwrap_or(LABEL_MAX_COUNT)
        .max(0);
    let mut widths: HashMap<String, f64> = HashMap::new();
    if let Some(mapping) = label_widths {
        if mapping.is_truthy()? {
            collect_widths(mapping, &mut widths)?;
        }
    }
    let valid = collect_candidates(candidates)?;
    let mut placed: Vec<(f64, f64)> = Vec::new();
    if let Some(entries) = protected {
        if entries.is_truthy()? {
            for entry in entries.try_iter()? {
                let entry = entry?;
                if let Ok(t) = entry.cast_exact::<PyTuple>() {
                    if t.len() == 2 {
                        if let (Ok(x), Ok(y)) = (
                            t.get_item(0)?.extract::<f64>(),
                            t.get_item(1)?.extract::<f64>(),
                        ) {
                            push_candidate_if_finite_point(x, y, &mut placed);
                        }
                    }
                    continue;
                }
                if let Ok(l) = entry.cast_exact::<PyList>() {
                    if l.len() == 2 {
                        let f0 = l.get_item(0)?;
                        let f1 = l.get_item(1)?;
                        if let (Ok(x), Ok(y)) = (f0.extract::<f64>(), f1.extract::<f64>()) {
                            push_candidate_if_finite_point(x, y, &mut placed);
                        }
                    }
                    continue;
                }
                let fields: Vec<Bound<'_, PyAny>> =
                    entry.try_iter()?.collect::<PyResult<Vec<_>>>()?;
                if fields.len() == 2 {
                    if let (Ok(x), Ok(y)) = (fields[0].extract::<f64>(), fields[1].extract::<f64>())
                    {
                        push_candidate_if_finite_point(x, y, &mut placed);
                    }
                }
            }
        }
    }
    let mut reserved: Vec<(f64, f64, f64, f64)> = Vec::new();
    if let Some(rects) = protected_rects {
        if rects.is_truthy()? {
            for rect in rects.try_iter()? {
                let rect = rect?;
                if let Ok(t) = rect.cast_exact::<PyTuple>() {
                    if t.len() >= 4 {
                        let f0 = t.get_item(0)?;
                        let f1 = t.get_item(1)?;
                        let f2 = t.get_item(2)?;
                        let f3 = t.get_item(3)?;
                        push_rect_from_fields([&f0, &f1, &f2, &f3], &mut reserved);
                    }
                    continue;
                }
                if let Ok(l) = rect.cast_exact::<PyList>() {
                    if l.len() >= 4 {
                        let f0 = l.get_item(0)?;
                        let f1 = l.get_item(1)?;
                        let f2 = l.get_item(2)?;
                        let f3 = l.get_item(3)?;
                        push_rect_from_fields([&f0, &f1, &f2, &f3], &mut reserved);
                    }
                    continue;
                }
                let fields: Vec<Bound<'_, PyAny>> =
                    rect.try_iter()?.collect::<PyResult<Vec<_>>>()?;
                if fields.len() >= 4 {
                    push_rect_from_fields(
                        [&fields[0], &fields[1], &fields[2], &fields[3]],
                        &mut reserved,
                    );
                }
            }
        }
    }
    let viewport = parse_viewport(viewport_size)?;
    Ok(declutter_core(
        valid,
        &placed,
        &reserved,
        minimum,
        cap,
        &widths,
        always_keep_importance,
        viewport,
    ))
}

/// Return kilometres per screen pixel at one latitude on a flat view.
#[pyfunction]
#[pyo3(signature = (lon_span, widget_width_px, latitude, cos_adjusted = true))]
fn geo_km_per_pixel_at_latitude(
    lon_span: &Bound<'_, PyAny>,
    widget_width_px: &Bound<'_, PyAny>,
    latitude: &Bound<'_, PyAny>,
    cos_adjusted: bool,
) -> f64 {
    let (Ok(span), Ok(width), Ok(lat)) = (
        lon_span.extract::<f64>(),
        widget_width_px.extract::<f64>(),
        latitude.extract::<f64>(),
    ) else {
        return f64::NAN;
    };
    km_per_pixel_core(span.abs(), width, lat, cos_adjusted)
}

/// Return `(length_value, length_px, unit_label)` for the scale bar.
#[pyfunction]
#[pyo3(signature = (km_per_pixel, target_px = None, imperial = false))]
fn geo_pick_scale_length(
    km_per_pixel: &Bound<'_, PyAny>,
    target_px: Option<&Bound<'_, PyAny>>,
    imperial: bool,
) -> (f64, f64, String) {
    // A bad target invalidates the scale too, matching the reference's
    // all-or-nothing coercion.
    let parsed_target = match target_px {
        Some(value) => value.extract::<f64>(),
        None => Ok(SCALE_BAR_TARGET_PX),
    };
    let (scale, target) = match (km_per_pixel.extract::<f64>(), parsed_target) {
        (Ok(scale), Ok(target)) => (scale, target),
        _ => (f64::NAN, SCALE_BAR_TARGET_PX),
    };
    pick_scale_length_core(scale, target, imperial)
}

/// Format a scale-bar length without trailing noise.
#[pyfunction]
fn geo_format_scale_length(length: &Bound<'_, PyAny>, unit: &str) -> String {
    match length.extract::<f64>() {
        Ok(value) => format_scale_length_core(value, unit),
        Err(_) => format!("Unknown {unit}"),
    }
}

/// Return the relative luminance of a `#rrggbb` colour, 0 to 1.
#[pyfunction]
fn geo_luminance(hex_colour: &Bound<'_, PyAny>) -> PyResult<f64> {
    luminance_of(hex_colour)
}

/// Return the WCAG contrast ratio between two `#rrggbb` colours.
#[pyfunction]
fn geo_contrast_ratio(first: &Bound<'_, PyAny>, second: &Bound<'_, PyAny>) -> PyResult<f64> {
    let first_luminance = luminance_of(first)?;
    let second_luminance = luminance_of(second)?;
    Ok(contrast_core(first_luminance, second_luminance))
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(geo_boundary_draw_order, module)?)?;
    module.add_function(wrap_pyfunction!(geo_boundary_width, module)?)?;
    module.add_function(wrap_pyfunction!(geo_normalise_label_density, module)?)?;
    module.add_function(wrap_pyfunction!(geo_labels_visible_for_span, module)?)?;
    module.add_function(wrap_pyfunction!(geo_declutter_labels, module)?)?;
    module.add_function(wrap_pyfunction!(geo_km_per_pixel_at_latitude, module)?)?;
    module.add_function(wrap_pyfunction!(geo_pick_scale_length, module)?)?;
    module.add_function(wrap_pyfunction!(geo_format_scale_length, module)?)?;
    module.add_function(wrap_pyfunction!(geo_luminance, module)?)?;
    module.add_function(wrap_pyfunction!(geo_contrast_ratio, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(importance: i64, x: f64, y: f64, label: &str) -> Candidate {
        Candidate {
            importance,
            x,
            y,
            label: label.to_string(),
        }
    }

    fn label_names(rows: &[(i64, f64, f64, String)]) -> Vec<&str> {
        rows.iter().map(|(_, _, _, label)| label.as_str()).collect()
    }

    #[test]
    fn boundary_draw_order_keeps_the_paint_hierarchy() {
        assert_eq!(
            boundary_draw_order_core(&[
                "coastline".to_string(),
                "states".to_string(),
                "countries".to_string(),
                "lakes".to_string(),
            ]),
            vec![
                "states".to_string(),
                "countries".to_string(),
                "lakes".to_string(),
                "coastline".to_string(),
            ]
        );
        assert_eq!(
            boundary_draw_order_core(&["states".to_string(), "future-layer".to_string()]),
            vec!["states".to_string(), "future-layer".to_string()]
        );
        assert_eq!(
            boundary_draw_order_core(&["states".to_string(), "states".to_string()]),
            vec!["states".to_string()]
        );
        assert_eq!(boundary_draw_order_core(&[]), Vec::<String>::new());
    }

    #[test]
    fn boundary_widths_keep_coastline_heaviest() {
        assert_eq!(boundary_base_width("coastline"), 1.4);
        assert!(boundary_base_width("coastline") > boundary_base_width("countries"));
        assert!(boundary_base_width("countries") >= boundary_base_width("lakes"));
        assert!(boundary_base_width("lakes") >= boundary_base_width("states"));
        assert_eq!(boundary_base_width("unknown-family"), 1.0);
        // Density scale clamps to [0.5, 2.0] and rounds to three decimals.
        assert_eq!(boundary_width_core(1.4, 0.25), 0.7);
        assert_eq!(boundary_width_core(1.4, 5.0), 2.8);
        assert_eq!(boundary_width_core(1.2, 1.0), 1.2);
        assert_eq!(boundary_width_core(1.1, 0.44), 0.55);
        assert_eq!(boundary_width_core(1.0, 1.0), 1.0);
    }

    #[test]
    fn label_density_normalises_to_standard_by_default() {
        assert_eq!(normalise_label_density_core("Dense "), "dense");
        assert_eq!(normalise_label_density_core("  OFF "), "off");
        assert_eq!(normalise_label_density_core("bogus"), "standard");
        assert_eq!(normalise_label_density_core("standard"), "standard");
        assert_eq!(normalise_label_density_core("42"), "standard");
    }

    #[test]
    fn label_tiers_appear_as_the_view_closes_in() {
        assert_eq!(labels_visible_core("standard", 60.0), (true, false, false));
        assert_eq!(labels_visible_core("standard", 20.0), (true, true, false));
        assert_eq!(labels_visible_core("standard", 8.0), (true, true, false));
        assert_eq!(labels_visible_core("dense", 20.0), (true, true, false));
        assert_eq!(labels_visible_core("dense", 8.0), (true, true, true));
        assert_eq!(labels_visible_core("sparse", 8.0), (true, false, false));
        assert_eq!(labels_visible_core("off", 8.0), (false, false, false));
        assert_eq!(
            labels_visible_core("dense", f64::INFINITY),
            (true, false, false)
        );
        assert_eq!(labels_visible_core("dense", f64::NAN), (true, false, false));
        assert_eq!(
            labels_visible_core("standard", -20.0),
            (true, true, false),
            "an absolute span ignores the sign"
        );
    }

    #[test]
    fn declutter_keeps_important_labels_and_protects_markers() {
        let candidates = vec![
            candidate(1, 100.0, 100.0, "Town A"),
            candidate(1, 110.0, 105.0, "Town B"),
            candidate(2, 300.0, 300.0, "Town C"),
            candidate(0, 500.0, 100.0, "Selected place"),
        ];
        let kept = declutter_core(
            candidates,
            &[(505.0, 105.0)],
            &[],
            48.0,
            40,
            &HashMap::new(),
            None,
            None,
        );
        assert_eq!(label_names(&kept), ["Town A", "Town C"]);
    }

    #[test]
    fn declutter_is_bounded_and_skips_nonfinite_positions() {
        let mut candidates = vec![candidate(0, f64::NAN, 0.0, "Nowhere")];
        for index in 0..60 {
            candidates.push(candidate(
                1,
                index as f64 * 100.0,
                0.0,
                &format!("Place {index}"),
            ));
        }
        let kept = declutter_core(
            candidates.clone(),
            &[],
            &[],
            48.0,
            40,
            &HashMap::new(),
            None,
            None,
        );
        assert_eq!(kept.len(), 40);
        assert_eq!(kept[0], (1, 0.0, 0.0, "Place 0".to_string()));
        assert!(kept.iter().all(|(_, _, _, label)| !label.trim().is_empty()));
        assert!(
            declutter_core(candidates, &[], &[], 48.0, 0, &HashMap::new(), None, None).is_empty()
        );
    }

    #[test]
    fn declutter_tier_one_keeps_curated_input_order() {
        let candidates: Vec<Candidate> = (0..10)
            .map(|index| candidate(1, index as f64 * 100.0, 0.0, &format!("L{index}")))
            .collect();
        let kept = declutter_core(candidates, &[], &[], 48.0, 3, &HashMap::new(), None, None);
        assert_eq!(label_names(&kept), ["L0", "L1", "L2"]);
    }

    #[test]
    fn declutter_grid_visits_cells_checkerboard_first() {
        let candidates = vec![
            candidate(2, 100.0, 300.0, "A"),
            candidate(2, 500.0, 300.0, "B"),
            candidate(2, 150.0, 450.0, "C"),
            candidate(2, 550.0, 200.0, "D"),
        ];
        let kept = declutter_core(
            candidates,
            &[],
            &[],
            48.0,
            4,
            &HashMap::new(),
            None,
            Some((800.0, 600.0)),
        );
        // A 2x2 grid on the 800x600 viewport: cells (1,1), (0,1), (1,0) in
        // checkerboard order, one candidate per occupied cell per depth.
        assert_eq!(label_names(&kept), ["B", "D", "A", "C"]);
    }

    #[test]
    fn declutter_without_viewport_spreads_from_the_centre() {
        let candidates = vec![
            candidate(2, 10.0, 10.0, "E"),
            candidate(2, 50.0, 500.0, "F"),
            candidate(2, 100.0, -300.0, "G"),
            candidate(2, 150.0, 100.0, "H"),
        ];
        let kept = declutter_core(candidates, &[], &[], 48.0, 4, &HashMap::new(), None, None);
        // centre_y = 77.5, so the y-ordered spread is H, E, G, F.
        assert_eq!(label_names(&kept), ["H", "E", "G", "F"]);
    }

    #[test]
    fn declutter_centre_out_ties_break_on_x_then_drop_close_pairs() {
        let candidates = vec![
            candidate(2, 50.0, 0.0, "Right"),
            candidate(2, 10.0, 0.0, "Left"),
            candidate(2, 30.0, 0.0, "Middle"),
        ];
        let kept = declutter_core(candidates, &[], &[], 48.0, 40, &HashMap::new(), None, None);
        // Equal dy keys order by x (Left, Middle, Right), then only Left
        // survives the 48 px minimum separation.
        assert_eq!(label_names(&kept), ["Left"]);
    }

    #[test]
    fn declutter_force_keeps_the_exempt_tier() {
        let candidates = vec![
            candidate(0, 500.0, 100.0, "Selected place"),
            candidate(1, 100.0, 100.0, "Town A"),
        ];
        let kept = declutter_core(
            candidates.clone(),
            &[(505.0, 105.0)],
            &[],
            48.0,
            40,
            &HashMap::new(),
            None,
            None,
        );
        assert_eq!(label_names(&kept), ["Town A"]);
        // The exempt tier bypasses both the point separation and the
        // protected rectangles; "Town A" is now blocked by the rectangle.
        let kept = declutter_core(
            candidates,
            &[(505.0, 105.0)],
            &[(110.0, 92.0, 400.0, 16.0)],
            48.0,
            40,
            &HashMap::new(),
            Some(0),
            None,
        );
        assert_eq!(label_names(&kept), ["Selected place"]);
    }

    #[test]
    fn declutter_label_extents_block_eastern_neighbours_in_viewport() {
        let mut widths = HashMap::new();
        widths.insert("A".to_string(), 300.0);
        let candidates = vec![
            candidate(2, 10.0, 50.0, "A"),
            candidate(2, 100.0, 50.0, "B"),
        ];
        let kept = declutter_core(
            candidates.clone(),
            &[],
            &[],
            48.0,
            40,
            &widths,
            None,
            Some((400.0, 300.0)),
        );
        assert_eq!(label_names(&kept), ["A"], "B starts inside A's extent");
        let kept = declutter_core(
            candidates,
            &[],
            &[],
            48.0,
            40,
            &HashMap::new(),
            None,
            Some((400.0, 300.0)),
        );
        assert_eq!(label_names(&kept), ["A", "B"]);
    }

    #[test]
    fn declutter_extents_do_not_block_across_draw_bands() {
        let mut widths = HashMap::new();
        widths.insert("A".to_string(), 300.0);
        let candidates = vec![
            candidate(2, 10.0, 50.0, "A"),
            candidate(2, 100.0, 100.0, "B"),
        ];
        let kept = declutter_core(candidates, &[], &[], 48.0, 40, &widths, None, None);
        assert_eq!(label_names(&kept), ["A", "B"]);
    }

    #[test]
    fn declutter_protected_rects_block_flat_overlaps() {
        let candidates = vec![
            candidate(2, 120.0, 110.0, "Inside"),
            candidate(2, 60.0, 110.0, "Clear"),
        ];
        let kept = declutter_core(
            candidates,
            &[],
            &[(100.0, 100.0, 50.0, 20.0)],
            48.0,
            40,
            &HashMap::new(),
            None,
            None,
        );
        assert_eq!(label_names(&kept), ["Clear"]);
    }

    #[test]
    fn grid_cells_clamp_like_integer_truncation() {
        assert_eq!(cell_index(10.0, 133.33, 3), 0);
        assert_eq!(cell_index(300.0, 133.33, 3), 2);
        assert_eq!(cell_index(9999.0, 133.33, 3), 2);
        assert_eq!(cell_index(-40.5, 133.33, 3), 0);
        assert_eq!(cell_index(f64::NAN, 133.33, 3), 0);
    }

    #[test]
    fn flat_scale_uses_cosine_squeeze_not_constant_distance() {
        let equatorial = km_per_pixel_core(59.0, 800.0, 0.0, true);
        let northern = km_per_pixel_core(59.0, 800.0, 60.0, true);
        assert!((equatorial - 8.20).abs() < 0.05);
        assert!((northern - equatorial / 2.0).abs() < 1e-9);
        assert!(km_per_pixel_core(59.0, 0.0, 35.0, true).is_nan());
        assert!(km_per_pixel_core(f64::NAN, 800.0, 0.0, true).is_nan());
        assert!(km_per_pixel_core(59.0, 800.0, f64::INFINITY, true).is_nan());
        // The cosine squeeze floors at 0.05 and ignores the sign.
        let edge = km_per_pixel_core(59.0, 800.0, 89.0, true);
        assert!((edge - 59.0 / 800.0 * 0.05 * 111.195).abs() < 1e-9);
        let unadjusted = km_per_pixel_core(59.0, 800.0, -60.0, false);
        assert!((unadjusted - 59.0 / 800.0 * 111.195).abs() < 1e-12);
    }

    #[test]
    fn scale_bar_snaps_to_a_nice_length_near_the_target() {
        let (length, pixels, unit) = pick_scale_length_core(8.2, 120.0, false);
        assert_eq!((length, unit), (1000.0, "km".to_string()));
        assert!((pixels - 1000.0 / 8.2).abs() < 1e-9);
        let (length, pixels, unit) = pick_scale_length_core(8.2, 120.0, true);
        assert_eq!(unit, "mi");
        let expected = 2000.0 / KM_PER_MILE;
        assert!((length - expected).abs() < 1e-9);
        assert!((pixels - length / 8.2).abs() < 1e-12);
        assert_eq!(
            pick_scale_length_core(f64::NAN, 120.0, false),
            (0.0, 0.0, "km".to_string())
        );
        assert_eq!(
            pick_scale_length_core(f64::NAN, 120.0, true),
            (0.0, 0.0, "mi".to_string())
        );
        assert_eq!(pick_scale_length_core(0.0, 120.0, false).0, 0.0);
        assert_eq!(pick_scale_length_core(8.2, 0.0, false).0, 0.0);
    }

    #[test]
    fn scale_lengths_format_without_trailing_noise() {
        assert_eq!(format_scale_length_core(1000.0, "km"), "1000 km");
        assert_eq!(format_scale_length_core(50.0, "km"), "50 km");
        assert_eq!(format_scale_length_core(100.0, "km"), "100 km");
        assert_eq!(format_scale_length_core(2.5, "km"), "2.5 km");
        assert_eq!(format_scale_length_core(1.0, "km"), "1 km");
        assert_eq!(format_scale_length_core(f64::NAN, "km"), "Unknown km");
        assert_eq!(format_scale_length_core(0.0, "mi"), "Unknown mi");
        assert_eq!(format_scale_length_core(-5.0, "km"), "Unknown km");
    }

    #[test]
    fn luminance_matches_the_wcag_channel_curves() {
        assert!((luminance_core("#ffffff") - 1.0).abs() < 1e-12);
        assert!((luminance_core("FFFFFF") - 1.0).abs() < 1e-12);
        assert_eq!(luminance_core("#000000"), 0.0);
        assert_eq!(luminance_core("##000000"), 0.0);
        assert!((luminance_core("#808080") - 0.2158).abs() < 0.001);
        assert!(luminance_core("#fff").is_nan());
        assert!(luminance_core("zzzzzz").is_nan());
        assert!(luminance_core("").is_nan());
    }

    #[test]
    fn contrast_ratios_match_the_wcag_formula() {
        let white = luminance_core("#ffffff");
        let black = luminance_core("#000000");
        assert!((contrast_core(black, white) - 21.0).abs() < 1e-9);
        let grey = luminance_core("#808080");
        assert!((contrast_core(grey, grey) - 1.0).abs() < 1e-12);
        assert!(contrast_core(f64::NAN, black).is_nan());
        assert!(contrast_core(black, f64::NAN).is_nan());
    }

    #[test]
    fn declutter_grid_path_matches_linear_with_overflow_protected_points() {
        #[allow(clippy::too_many_arguments)]
        fn declutter_linear_ref(
            valid: &[Candidate],
            protected: &[(f64, f64)],
            protected_rects: &[(f64, f64, f64, f64)],
            minimum: f64,
            cap: i64,
            widths: &HashMap<String, f64>,
            always_keep: Option<i64>,
            viewport: (f64, f64),
        ) -> Vec<(i64, f64, f64, String)> {
            let tiers: std::collections::BTreeSet<i64> =
                valid.iter().map(|c| c.importance).collect();
            let mut ordered = Vec::with_capacity(valid.len());
            for tier in tiers {
                let tier_items: Vec<(i64, usize)> = valid
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.importance == tier)
                    .map(|(i, c)| (c.importance, i))
                    .collect();
                let mut idx_buf = Vec::new();
                if tier == 1 {
                    idx_buf.extend(tier_items.iter().map(|&(_, i)| i));
                } else {
                    let mut tagged = Vec::new();
                    let mut runs = Vec::new();
                    push_spread_with_viewport(
                        valid,
                        &tier_items,
                        minimum,
                        cap,
                        viewport,
                        &mut idx_buf,
                        &mut tagged,
                        &mut runs,
                    );
                }
                for idx in idx_buf {
                    ordered.push(&valid[idx]);
                }
            }
            let mut kept = Vec::new();
            let mut placed = protected.to_vec();
            let mut reserved = protected_rects.to_vec();
            for candidate in ordered {
                if !candidate.x.is_finite() || !candidate.y.is_finite() {
                    continue;
                }
                let force_keep = always_keep == Some(candidate.importance);
                if !force_keep
                    && placed
                        .iter()
                        .any(|&(px, py)| (candidate.x - px).hypot(candidate.y - py) < minimum)
                {
                    continue;
                }
                let stored = widths.get(candidate.label.as_str()).copied().unwrap_or(0.0);
                let extent = if stored.is_finite() && stored >= 0.0 {
                    stored
                } else {
                    0.0
                };
                let draw_x = (candidate.x + 5.0).min((viewport.0 - extent - 4.0).max(0.0));
                let rect = (draw_x, candidate.y - 13.0, extent + 8.0, 14.0);
                if !force_keep && within_reserved_rects(rect, &reserved) {
                    continue;
                }
                kept.push((
                    candidate.importance,
                    candidate.x,
                    candidate.y,
                    candidate.label.clone(),
                ));
                placed.push((candidate.x, candidate.y));
                reserved.push(rect);
                if kept.len() >= cap as usize {
                    break;
                }
            }
            kept
        }

        let mut candidates = Vec::new();
        let mut widths = HashMap::new();
        for i in 0..240usize {
            let imp = ((i % 4) + 1) as i64;
            let x = ((i * 197 + 31) % 1260) as f64 + 10.0;
            let y = ((i * 131 + 17) % 700) as f64 + 10.0;
            let lbl = format!("Town_{i:03}");
            if i % 4 == 0 {
                widths.insert(lbl.clone(), 45.0);
            }
            candidates.push(candidate(imp, x, y, &lbl));
        }
        // Include out-of-viewport, negative, NaN, and margin protected points.
        let protected = vec![
            (-200.0, 50.0),
            (-10.0, 200.0),
            (1300.0, 350.0),
            (600.0, 400.0),
            (f64::NAN, 100.0),
        ];
        let rects = vec![(100.0, 100.0, 60.0, 20.0)];
        assert!(
            PlacedGrid::try_new(
                &protected,
                Some((1280.0, 720.0)),
                24.0,
                candidates.len(),
                120
            )
            .is_some(),
            "parity fixture must select PlacedGrid rather than linear fallback"
        );
        let actual = declutter_core(
            candidates.clone(),
            &protected,
            &rects,
            24.0,
            120,
            &widths,
            Some(1),
            Some((1280.0, 720.0)),
        );
        let expected = declutter_linear_ref(
            &candidates,
            &protected,
            &rects,
            24.0,
            120,
            &widths,
            Some(1),
            (1280.0, 720.0),
        );
        assert_eq!(actual, expected);
        assert!(actual.len() > 40);
        // Verify separation invariant against all protected & kept points for non-exempt tiers.
        let mut seen: Vec<(f64, f64)> = protected.clone();
        for &(imp, x, y, _) in &actual {
            if imp != 1 {
                for &(px, py) in &seen {
                    assert!(
                        px.is_nan() || py.is_nan() || (x - px).hypot(y - py) >= 24.0,
                        "kept point ({x},{y}) violates separation from ({px},{py})"
                    );
                }
            }
            seen.push((x, y));
        }

        // Regression tests for binade-boundary ULP rounding in grid quantization.
        let mut binade_cands_1 = vec![candidate(1, 47.99999999999999, 100.0, "Edge48")];
        for i in 0..140usize {
            binade_cands_1.push(candidate(
                2,
                200.0 + (i % 15) as f64 * 60.0,
                50.0 + (i / 15) as f64 * 60.0,
                &format!("B1_{i}"),
            ));
        }
        let prot_1 = [(-2.930988785010413e-15, 100.0)];
        let empty_widths = HashMap::new();
        assert!(
            PlacedGrid::try_new(
                &prot_1,
                Some((1280.0, 720.0)),
                48.0,
                binade_cands_1.len(),
                80
            )
            .is_some(),
            "binade_cands_1 fixture must select PlacedGrid"
        );
        let actual_b1 = declutter_core(
            binade_cands_1.clone(),
            &prot_1,
            &[],
            48.0,
            80,
            &empty_widths,
            None,
            Some((1280.0, 720.0)),
        );
        let expected_b1 = declutter_linear_ref(
            &binade_cands_1,
            &prot_1,
            &[],
            48.0,
            80,
            &empty_widths,
            None,
            (1280.0, 720.0),
        );
        assert_eq!(actual_b1, expected_b1);
        assert!(!label_names(&actual_b1).contains(&"Edge48"));

        let mut binade_cands_2 = vec![candidate(1, 49.199999999999996, 100.0, "Edge12_3")];
        for i in 0..140usize {
            binade_cands_2.push(candidate(
                2,
                150.0 + (i % 20) as f64 * 25.0,
                40.0 + (i / 20) as f64 * 25.0,
                &format!("B2_{i}"),
            ));
        }
        let prot_2 = [(36.9, 100.0)];
        assert!(
            PlacedGrid::try_new(
                &prot_2,
                Some((800.0, 600.0)),
                12.3,
                binade_cands_2.len(),
                80
            )
            .is_some(),
            "binade_cands_2 fixture must select PlacedGrid"
        );
        let actual_b2 = declutter_core(
            binade_cands_2.clone(),
            &prot_2,
            &[],
            12.3,
            80,
            &empty_widths,
            None,
            Some((800.0, 600.0)),
        );
        let expected_b2 = declutter_linear_ref(
            &binade_cands_2,
            &prot_2,
            &[],
            12.3,
            80,
            &empty_widths,
            None,
            (800.0, 600.0),
        );
        assert_eq!(actual_b2, expected_b2);
        assert!(!label_names(&actual_b2).contains(&"Edge12_3"));

        assert_eq!(
            luminance_core("#+f+0+a").to_bits(),
            luminance_core("#0f000a").to_bits()
        );
        assert!(luminance_core("#+g+0+a").is_nan());
        assert!(luminance_core("#++0000").is_nan());
        // Exact bitwise match across all 256 gray levels vs powf(2.4) formula.
        for v in 0u8..=255 {
            let hex = format!("#{v:02x}{v:02X}{v:02x}");
            let ch = f64::from(v) / 255.0;
            let lin = if ch <= 0.03928 {
                ch / 12.92
            } else {
                ((ch + 0.055) / 1.055).powf(2.4)
            };
            let expected = 0.2126 * lin + 0.7152 * lin + 0.0722 * lin;
            assert_eq!(luminance_core(&hex).to_bits(), expected.to_bits());
        }
        assert_eq!(normalise_label_density_core("\u{00a0}DeNsE\t"), "dense");
        assert_eq!(normalise_label_density_core("d\u{0130}nse"), "standard");
    }

    #[test]
    fn declutter_preserves_subclass_iteration_list_capture_and_rect_short_circuit() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let locals = PyDict::new(py);
            py.run(
                pyo3::ffi::c_str!(
                    r#"
class TupleIterRow(tuple):
    def __iter__(self):
        return iter(reversed(tuple(tuple.__iter__(self))))

class TupleIterRect(tuple):
    def __new__(cls, stored, yielded):
        return tuple.__new__(cls, stored)
    def __init__(self, stored, yielded):
        self._yielded = yielded
    def __iter__(self):
        return iter(self._yielded)

class ListIterRow(list):
    def __init__(self, stored, yielded):
        super().__init__(stored)
        self._yielded = yielded
    def __iter__(self):
        return iter(self._yielded)

class WidthTuple(tuple):
    def __iter__(self):
        return iter(("IterLabel", 200.0))

class WidthList(list):
    def __iter__(self):
        return iter(("ListIterLabel", 200.0))

class ClearingFloat:
    def __init__(self, row, value):
        self._row = row
        self._value = value
    def __float__(self):
        self._row.clear()
        return self._value

class ClearingLabel:
    def __init__(self, row, value):
        self._row = row
        self._value = value
    def __str__(self):
        self._row.clear()
        return self._value

class AbortIfCalled:
    def __init__(self, outer):
        self._outer = outer
    def __float__(self):
        self._outer.clear()
        raise AssertionError("later rect field must not convert after NaN")

class CustomIterRect:
    def __init__(self, outer):
        self._outer = outer
    def __iter__(self):
        return iter((float("nan"), AbortIfCalled(self._outer), 20.0, 20.0))

# 1. Subclass __iter__ for candidate tuples/lists, widths, protected points, and rects
tuple_cand = TupleIterRow(("Yielded", 420.0, 300.0, 2))
list_cand = ListIterRow([2, 10.0, 10.0, "Stored"], [2, 100.0, 100.0, "Iterated"])
widths = [WidthTuple(("StoredLabel", 1.0)), WidthList(["StoredList", 1.0])]
prot_sub = [
    ListIterRow([999.0, 999.0], [100.0, 100.0]),
    TupleIterRow((420.0, 300.0)),
]
rect_sub = [
    ListIterRow([10.0, 10.0, 20.0, 20.0], [900.0, 900.0, 20.0, 20.0]),
    TupleIterRect((10.0, 10.0, 10.0, 10.0), (950.0, 950.0, 20.0, 20.0)),
]

# 2. Protected & candidate list rows that clear themselves during first field conversion
cand_clear = []
cand_clear.extend([2, 800.0, 800.0, ClearingLabel(cand_clear, "ClearedCand")])

prot_clear_pt = []
prot_clear_pt.extend([ClearingFloat(prot_clear_pt, 200.0), 200.0])

prot_clear_rect = []
prot_clear_rect.extend([ClearingFloat(prot_clear_rect, 400.0), 400.0, 30.0, 30.0])

# 3. Rect paths short-circuit on non-finite first field across tuple, list, and iterable
rects_tuple = []
rects_tuple.extend([(float("nan"), AbortIfCalled(rects_tuple), 20.0, 20.0), (500.0, 500.0, 20.0, 20.0)])

rects_list = []
rects_list.extend([[float("nan"), AbortIfCalled(rects_list), 20.0, 20.0], (550.0, 550.0, 20.0, 20.0)])

rects_iter = []
rects_iter.extend([CustomIterRect(rects_iter), (600.0, 600.0, 20.0, 20.0)])
"#
                ),
                Some(&locals),
                Some(&locals),
            )?;

            // Subclass iteration keeps yielded coords/labels even before protection
            let cands_sub = PyList::new(
                py,
                [
                    &locals.get_item("list_cand")?.unwrap(),
                    &locals.get_item("tuple_cand")?.unwrap(),
                ],
            )?;
            let unblocked_sub = geo_declutter_labels(
                &cands_sub,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )?;
            assert_eq!(
                unblocked_sub,
                vec![
                    (2, 100.0, 100.0, "Iterated".to_owned()),
                    (2, 300.0, 420.0, "Yielded".to_owned()),
                ]
            );
            let kept_sub = geo_declutter_labels(
                &cands_sub,
                Some(&locals.get_item("prot_sub")?.unwrap()),
                None,
                None,
                None,
                None,
                None,
                None,
            )?;
            assert!(kept_sub.is_empty());

            let kept_sub_rects = geo_declutter_labels(
                PyList::new(
                    py,
                    [
                        (2_i64, 15.0_f64, 15.0_f64, "UnblockedInsideStoredRect"),
                        (2_i64, 905.0_f64, 905.0_f64, "BlockedListRectSub"),
                        (2_i64, 955.0_f64, 955.0_f64, "BlockedTupleRectSub"),
                    ],
                )?
                .as_any(),
                None,
                Some(&locals.get_item("rect_sub")?.unwrap()),
                None,
                None,
                None,
                None,
                None,
            )?;
            assert_eq!(
                kept_sub_rects,
                vec![(2, 15.0, 15.0, "UnblockedInsideStoredRect".to_owned())]
            );

            // Width subclass overrides key so rect overlapping at (55..263) / (355..563) blocks neighbor
            let cands_width = PyList::new(
                py,
                [
                    (2_i64, 50.0_f64, 100.0_f64, "IterLabel"),
                    (2_i64, 150.0_f64, 100.0_f64, "BlockedLater"),
                    (2_i64, 350.0_f64, 300.0_f64, "ListIterLabel"),
                    (2_i64, 450.0_f64, 300.0_f64, "BlockedByListWidth"),
                ],
            )?;
            let kept_w = geo_declutter_labels(
                &cands_width,
                None,
                None,
                None,
                None,
                Some(&locals.get_item("widths")?.unwrap()),
                None,
                None,
            )?;
            assert_eq!(
                kept_w,
                vec![
                    (2, 50.0, 100.0, "IterLabel".to_owned()),
                    (2, 350.0, 300.0, "ListIterLabel".to_owned()),
                ]
            );

            // Clearing list entries retain captured sibling items (candidates, points, rects) without IndexError
            let cands_clear = PyList::new(
                py,
                [
                    (2_i64, 200.0_f64, 200.0_f64, "BlockedPt"),
                    (2_i64, 405.0_f64, 405.0_f64, "BlockedRect"),
                    (2_i64, 700.0_f64, 700.0_f64, "Allowed"),
                ],
            )?;
            cands_clear.append(locals.get_item("cand_clear")?.unwrap())?;
            let prot_clear_pt = PyList::new(py, [&locals.get_item("prot_clear_pt")?.unwrap()])?;
            let prot_clear_rect =
                PyList::new(py, [&locals.get_item("prot_clear_rect")?.unwrap()])?;
            let kept_clear = geo_declutter_labels(
                cands_clear.as_any(),
                Some(prot_clear_pt.as_any()),
                Some(prot_clear_rect.as_any()),
                None,
                None,
                None,
                None,
                None,
            )?;
            assert_eq!(
                kept_clear,
                vec![
                    (2, 700.0, 700.0, "Allowed".to_owned()),
                    (2, 800.0, 800.0, "ClearedCand".to_owned()),
                ]
            );

            // Short-circuiting after NaN first coord leaves subsequent rect intact
            for (name, x, y) in [
                ("rects_tuple", 505.0_f64, 505.0_f64),
                ("rects_list", 555.0_f64, 555.0_f64),
                ("rects_iter", 605.0_f64, 605.0_f64),
            ] {
                let cands_rect = PyList::new(py, [(2_i64, x, y, "BlockedByNext")])?;
                let kept_rect = geo_declutter_labels(
                    &cands_rect,
                    None,
                    Some(&locals.get_item(name)?.unwrap()),
                    None,
                    None,
                    None,
                    None,
                    None,
                )?;
                assert!(kept_rect.is_empty(), "{name}: second rect should block candidate");
            }
            Ok(())
        })
        .unwrap();
    }
}
