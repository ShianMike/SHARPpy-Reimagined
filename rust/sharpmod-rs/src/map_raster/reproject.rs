//! Resample native model grids to map pixel centres.

use std::sync::atomic::{AtomicUsize, Ordering};

use numpy::ndarray::{Array2, ArrayView1, ArrayView2};
use rayon::prelude::*;

/// Failure modes for map frame bicubic reprojection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReprojectError {
    InvalidInput(&'static str),
    OutOfMemory,
}

impl std::fmt::Display for ReprojectError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(message) => formatter.write_str(message),
            Self::OutOfMemory => formatter.write_str("cannot allocate reprojected map frame"),
        }
    }
}

impl std::error::Error for ReprojectError {}

impl From<ReprojectError> for String {
    fn from(error: ReprojectError) -> Self {
        error.to_string()
    }
}

/// Value encoding bounds for precipitation-type bicubic reprojection.
#[derive(Clone, Copy)]
pub(crate) struct PtypeScale {
    pub stride: f64,
    pub floor: f64,
    pub clamp: f64,
}

impl PtypeScale {
    fn validate(self) -> Result<(), ReprojectError> {
        if !(self.stride.is_finite()
            && self.floor.is_finite()
            && self.clamp.is_finite()
            && self.stride > 0.0
            && self.floor >= 0.0
            && self.clamp > self.floor
            && self.clamp < self.stride)
        {
            return Err(ReprojectError::InvalidInput(
                "invalid precipitation-type reprojection bounds",
            ));
        }
        Ok(())
    }
}

/// Cap precomputed global column stencils (`4_096 * 80 B = 320 KiB`).
/// Single-row, ultra-wide, or memory-constrained calls fall back to
/// zero-allocation per-column evaluation without failing the call.
const MAX_PRECOMPUTED_GLOBAL_COLUMNS: usize = 4_096;

/// Cap per-worker vertical collapse scratch (`col_y`) to 128 KiB (`16_384 * 8 B`).
const MAX_SEPARABLE_COLUMNS: usize = 16_384;

/// Process-wide cap (`8 MiB`) across optional reprojection column-stencil
/// caches, separable column-run lists, and per-worker row scratch buffers.
const MAX_GLOBAL_OPTIONAL_BYTES: usize = 8 * 1024 * 1024;

static GLOBAL_OPTIONAL_BYTES_IN_USE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy)]
struct OptionalMemoryBudget<'a> {
    in_use: &'a AtomicUsize,
    limit: usize,
}

impl<'a> OptionalMemoryBudget<'a> {
    fn global() -> Self {
        Self {
            in_use: &GLOBAL_OPTIONAL_BYTES_IN_USE,
            limit: MAX_GLOBAL_OPTIONAL_BYTES,
        }
    }

    fn try_acquire(self, bytes: usize) -> Option<OptionalMemoryPermit<'a>> {
        let mut current = self.in_use.load(Ordering::Acquire);
        loop {
            let next = current
                .checked_add(bytes)
                .filter(|&next| next <= self.limit)?;
            match self.in_use.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(OptionalMemoryPermit {
                        in_use: self.in_use,
                        bytes,
                    });
                }
                Err(actual) => current = actual,
            }
        }
    }
}

struct OptionalMemoryPermit<'a> {
    in_use: &'a AtomicUsize,
    bytes: usize,
}

impl Drop for OptionalMemoryPermit<'_> {
    fn drop(&mut self) {
        self.in_use.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

#[derive(Clone, Copy)]
struct GlobalColumn {
    xs: [usize; 4],
    tx: f64,
    wx: [f64; 4],
    near_x: usize,
}

enum GlobalColumns<'a> {
    Cached {
        cols: Vec<GlobalColumn>,
        _permit: OptionalMemoryPermit<'a>,
    },
    OnTheFly {
        width: usize,
        west: f64,
        span: f64,
        columns: usize,
    },
}

impl<'a> GlobalColumns<'a> {
    fn new(
        width: usize,
        height: usize,
        west: f64,
        span: f64,
        columns: usize,
        budget: OptionalMemoryBudget<'a>,
    ) -> Self {
        if height >= 4 && width <= MAX_PRECOMPUTED_GLOBAL_COLUMNS {
            if let Some(bytes) = width.checked_mul(size_of::<GlobalColumn>()) {
                if let Some(permit) = budget.try_acquire(bytes) {
                    let mut cols = Vec::new();
                    if cols.try_reserve_exact(width).is_ok() {
                        for x in 0..width {
                            cols.push(global_column(x, width, west, span, columns));
                        }
                        return Self::Cached {
                            cols,
                            _permit: permit,
                        };
                    }
                }
            }
        }
        Self::OnTheFly {
            width,
            west,
            span,
            columns,
        }
    }

    fn cached(&self) -> Option<&[GlobalColumn]> {
        match self {
            Self::Cached { cols, .. } => Some(cols),
            Self::OnTheFly { .. } => None,
        }
    }
}

struct SeparableRuns<'a> {
    runs: Vec<(usize, usize)>,
    _permit: OptionalMemoryPermit<'a>,
}

struct SeparableScratch<'a> {
    buf: Vec<f64>,
    _permit: OptionalMemoryPermit<'a>,
}

fn try_separable_runs<'a>(
    columns_map: &GlobalColumns<'_>,
    width: usize,
    cells: usize,
    columns: usize,
    budget: OptionalMemoryBudget<'a>,
) -> Option<SeparableRuns<'a>> {
    let cols = columns_map.cached()?;
    if columns > MAX_SEPARABLE_COLUMNS || columns > cells {
        return None;
    }
    let _used_permit = budget.try_acquire(columns.checked_mul(size_of::<bool>())?)?;
    let mut used = Vec::new();
    used.try_reserve_exact(columns).ok()?;
    used.resize(columns, false);
    for col in cols {
        for &x in &col.xs {
            used[x] = true;
        }
    }
    let max_touched = width.saturating_mul(3);
    let mut touched_count = 0usize;
    let mut run_count = 0usize;
    let mut i = 0usize;
    while i < columns {
        if !used[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < columns && used[i] {
            i += 1;
        }
        touched_count += i - start;
        if touched_count >= max_touched {
            return None;
        }
        run_count += 1;
    }
    let runs_permit = budget.try_acquire(run_count.checked_mul(size_of::<(usize, usize)>())?)?;
    let mut runs = Vec::new();
    runs.try_reserve_exact(run_count).ok()?;
    let mut i = 0usize;
    while i < columns {
        if !used[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < columns && used[i] {
            i += 1;
        }
        runs.push((start, i));
    }
    Some(SeparableRuns {
        runs,
        _permit: runs_permit,
    })
}

#[inline]
fn bilinear_scalar_fallback(inner: [f32; 4], tx: f64, ty: f64) -> f32 {
    let weights = [
        (1.0 - tx) * (1.0 - ty),
        tx * (1.0 - ty),
        (1.0 - tx) * ty,
        tx * ty,
    ];
    let mut value = 0.0;
    let mut weight = 0.0;
    for (sample_v, w) in inner.into_iter().zip(weights) {
        if sample_v.is_finite() {
            let v = f64::from(sample_v);
            value += v * w;
            weight += w;
        }
    }
    (value / weight) as f32
}

#[inline]
fn finish_bicubic_scalar(inner: [f32; 4], tx: f64, ty: f64, cubic: f64) -> f32 {
    // Even extrapolated f32 values cannot overflow this f64 sum. Any
    // non-finite sample propagates to it, including at zero weight.
    if cubic.is_finite() {
        let [a, b, c, d] = inner.map(f64::from);
        return cubic.clamp(a.min(b).min(c).min(d), a.max(b).max(c).max(d)) as f32;
    }
    bilinear_scalar_fallback(inner, tx, ty)
}

#[inline]
fn finish_bicubic_ptype(
    decoded: [(Option<usize>, f64); 4],
    low: f64,
    high: f64,
    tx: f64,
    ty: f64,
    scale: PtypeScale,
    cubic: f64,
) -> f32 {
    let rate = cubic.clamp(low, high);
    if rate < scale.floor {
        return f32::NAN;
    }
    let weights = [
        (1.0 - tx) * (1.0 - ty),
        tx * (1.0 - ty),
        (1.0 - tx) * ty,
        tx * ty,
    ];
    let mut support = [0.0_f64; 4];
    for ((cat, _), w) in decoded.into_iter().zip(weights) {
        if let Some(c) = cat {
            support[c] += w;
        }
    }
    // Hazard precedence on ties: Frzr (2) > Sleet (3) > Snow (1) > Rain (0).
    let mut best_cat = None;
    let mut best_support = 0.0;
    for cat in [2usize, 3, 1, 0] {
        if support[cat] > best_support {
            best_support = support[cat];
            best_cat = Some(cat);
        }
    }
    let Some(cat) = best_cat else {
        return f32::NAN;
    };
    (cat as f64 * scale.stride + rate.min(scale.clamp)) as f32
}

#[inline]
fn constant_ptype_cell(value: f32, scale: PtypeScale) -> f32 {
    if let (Some(cat), rate) = decode_ptype(value, scale.stride) {
        if rate >= scale.floor {
            return (cat as f64 * scale.stride + rate.min(scale.clamp)) as f32;
        }
    }
    f32::NAN
}

fn sample_global_scalar_row_direct(
    flat: &[f32],
    rows: usize,
    columns: usize,
    (top, ty): (usize, f64),
    cols: impl Iterator<Item = GlobalColumn>,
    row: &mut [f32],
) {
    let bottom = (top + 1).min(rows - 1);
    let near_y = usize::from(ty >= 0.5);
    let wy = catmull_rom_weights(ty);
    let r1 = &flat[top * columns..(top + 1) * columns];
    let r2 = &flat[bottom * columns..(bottom + 1) * columns];
    if top > 0 && top + 2 < rows {
        let r0 = &flat[(top - 1) * columns..top * columns];
        let r3 = &flat[(top + 2) * columns..(top + 3) * columns];
        let src_rows = [r0, r1, r2, r3];
        for (cell, col) in row.iter_mut().zip(cols) {
            let [_, left, right, _] = col.xs;
            let inner = [r1[left], r1[right], r2[left], r2[right]];
            if !inner[2 * near_y + col.near_x].is_finite() {
                *cell = f32::NAN;
                continue;
            }
            let mut cubic = 0.0;
            for (&src_row, &wy_val) in src_rows.iter().zip(&wy) {
                for (&x, &wx_val) in col.xs.iter().zip(&col.wx) {
                    cubic += f64::from(src_row[x]) * wx_val * wy_val;
                }
            }
            *cell = finish_bicubic_scalar(inner, col.tx, ty, cubic);
        }
    } else {
        for (cell, col) in row.iter_mut().zip(cols) {
            let [_, left, right, _] = col.xs;
            let inner = [r1[left], r1[right], r2[left], r2[right]];
            *cell = bicubic_scalar_weights(
                inner,
                (col.tx, ty),
                col.wx,
                wy,
                (col.near_x, near_y),
                |sx, oy| {
                    let iy = top as isize + oy;
                    let c = col.xs[sx];
                    extrap_axis(iy, rows, |ry| f64::from(flat[ry * columns + c]))
                },
            );
        }
    }
}

fn sample_global_scalar_row_strided(
    field: ArrayView2<'_, f32>,
    rows: usize,
    (top, ty): (usize, f64),
    cols: impl Iterator<Item = GlobalColumn>,
    row: &mut [f32],
) {
    let bottom = (top + 1).min(rows - 1);
    let near_y = usize::from(ty >= 0.5);
    let wy = catmull_rom_weights(ty);
    for (cell, col) in row.iter_mut().zip(cols) {
        let [_, left, right, _] = col.xs;
        let inner = [
            field[[top, left]],
            field[[top, right]],
            field[[bottom, left]],
            field[[bottom, right]],
        ];
        if top > 0 && top + 2 < rows {
            *cell = bicubic_scalar_weights(
                inner,
                (col.tx, ty),
                col.wx,
                wy,
                (col.near_x, near_y),
                |sx, oy| f64::from(field[[(top as isize + oy) as usize, col.xs[sx]]]),
            );
            continue;
        }
        *cell = bicubic_scalar_weights(
            inner,
            (col.tx, ty),
            col.wx,
            wy,
            (col.near_x, near_y),
            |sx, oy| {
                let iy = top as isize + oy;
                let c = col.xs[sx];
                extrap_axis(iy, rows, |ry| f64::from(field[[ry, c]]))
            },
        );
    }
}

fn sample_global_scalar_output_row(
    flat: &[f32],
    (rows, columns): (usize, usize),
    (top, ty): (usize, f64),
    cols: &[GlobalColumn],
    runs: &[(usize, usize)],
    col_y: Option<&mut [f64]>,
    row: &mut [f32],
) {
    let Some(col_y) = col_y else {
        sample_global_scalar_row_direct(flat, rows, columns, (top, ty), cols.iter().copied(), row);
        return;
    };
    let bottom = (top + 1).min(rows - 1);
    let near_y = usize::from(ty >= 0.5);
    let wy = catmull_rom_weights(ty);
    let r1 = &flat[top * columns..(top + 1) * columns];
    let r2 = &flat[bottom * columns..(bottom + 1) * columns];
    let interior = top > 0 && top + 2 < rows;
    let (r0, r3) = if interior {
        (
            &flat[(top - 1) * columns..top * columns],
            &flat[(top + 2) * columns..(top + 3) * columns],
        )
    } else {
        (r1, r2)
    };
    let mut row_max_abs = 0.0_f64;
    if interior {
        let (wy0, wy1, wy2, wy3) = (wy[0], wy[1], wy[2], wy[3]);
        let mut max_abs_f32 = 0.0_f32;
        for &(lo, hi) in runs {
            let dst = &mut col_y[lo..hi];
            let (s0, s1, s2, s3) = (&r0[lo..hi], &r1[lo..hi], &r2[lo..hi], &r3[lo..hi]);
            for i in 0..dst.len() {
                for s in [s0[i], s1[i], s2[i], s3[i]] {
                    if s.is_finite() {
                        max_abs_f32 = max_abs_f32.max(s.abs());
                    }
                }
                dst[i] = f64::from(s0[i]) * wy0
                    + f64::from(s1[i]) * wy1
                    + f64::from(s2[i]) * wy2
                    + f64::from(s3[i]) * wy3;
            }
        }
        row_max_abs = f64::from(max_abs_f32);
    } else {
        let (wy0, wy1, wy2, wy3) = (wy[0], wy[1], wy[2], wy[3]);
        let row_slice = |ry: usize| &flat[ry * columns..(ry + 1) * columns];
        let r_first = row_slice(0);
        let r_second = row_slice(1);
        let r_prev = row_slice(rows - 2);
        let r_last = row_slice(rows - 1);
        let iys = [
            top as isize - 1,
            top as isize,
            top as isize + 1,
            top as isize + 2,
        ];
        let sample_row = |iy: isize, c: usize| -> f64 {
            if iy < 0 {
                2.0 * f64::from(r_first[c]) - f64::from(r_second[c])
            } else if iy >= rows as isize {
                2.0 * f64::from(r_last[c]) - f64::from(r_prev[c])
            } else {
                f64::from(flat[iy as usize * columns + c])
            }
        };
        for &(lo, hi) in runs {
            for (offset, dst) in col_y[lo..hi].iter_mut().enumerate() {
                let c = lo + offset;
                let samples = [
                    sample_row(iys[0], c),
                    sample_row(iys[1], c),
                    sample_row(iys[2], c),
                    sample_row(iys[3], c),
                ];
                for v in samples {
                    if v.is_finite() {
                        row_max_abs = row_max_abs.max(v.abs());
                    }
                }
                *dst = samples[0] * wy0 + samples[1] * wy1 + samples[2] * wy2 + samples[3] * wy3;
            }
        }
    }
    // Conservative error bound across the 16 binary64 operations separating the
    // column-collapsed sum from the 16-term row-outer sum (< 20 * eps * M).
    // Recomputing whenever `[cubic - bound, cubic + bound]` straddles zero (including
    // `-0.0` when `bound == 0.0`) or any `f32` rounding midpoint guarantees 0-ULP
    // bit-exact `f32` parity across contiguous-with-scratch, direct, and strided paths.
    let bound = 64.0 * f64::EPSILON * row_max_abs;
    let src_rows = [r0, r1, r2, r3];
    for (cell, col) in row.iter_mut().zip(cols) {
        let [x0, left, right, x3] = col.xs;
        let inner = [r1[left], r1[right], r2[left], r2[right]];
        if !inner[2 * near_y + col.near_x].is_finite() {
            *cell = f32::NAN;
            continue;
        }
        let [wx0, wx1, wx2, wx3] = col.wx;
        let mut cubic = col_y[x0] * wx0 + col_y[left] * wx1 + col_y[right] * wx2 + col_y[x3] * wx3;
        if cubic.is_finite()
            && ((cubic - bound) as f32).to_bits() != ((cubic + bound) as f32).to_bits()
        {
            cubic = 0.0;
            if interior {
                for (&src_row, &wy_val) in src_rows.iter().zip(&wy) {
                    for (&x, &wx_val) in col.xs.iter().zip(&col.wx) {
                        cubic += f64::from(src_row[x]) * wx_val * wy_val;
                    }
                }
            } else {
                for (uy, &wy_val) in wy.iter().enumerate() {
                    let iy = top as isize + uy as isize - 1;
                    for (&x, &wx_val) in col.xs.iter().zip(&col.wx) {
                        let val = extrap_axis(iy, rows, |ry| f64::from(flat[ry * columns + x]));
                        cubic += val * wx_val * wy_val;
                    }
                }
            }
        }
        *cell = finish_bicubic_scalar(inner, col.tx, ty, cubic);
    }
}

pub(crate) fn regular_global(
    field: ArrayView2<'_, f32>,
    size: (usize, usize),
    bounds: (f64, f64, f64, f64),
) -> Result<Array2<f32>, ReprojectError> {
    regular_global_with_budget(field, size, bounds, OptionalMemoryBudget::global())
}

fn regular_global_with_budget(
    field: ArrayView2<'_, f32>,
    (width, height): (usize, usize),
    (west, east, south, north): (f64, f64, f64, f64),
    budget: OptionalMemoryBudget<'_>,
) -> Result<Array2<f32>, ReprojectError> {
    let (rows, columns) = field.dim();
    let cells = frame_cells(width, height)?;
    if rows < 2 || columns < 2 {
        return Err(ReprojectError::InvalidInput(
            "expected a regular global grid with at least two rows and columns",
        ));
    }
    let span = east - west;
    if !(span > 0.0 && span <= 360.0 && south >= -90.0 && north <= 90.0 && north > south) {
        return Err(ReprojectError::InvalidInput("invalid map frame bounds"));
    }

    let mut values = allocate_output_frame(cells)?;
    let columns_map = GlobalColumns::new(width, height, west, span, columns, budget);
    if let Some(flat) = field.as_slice() {
        if let (Some(sep_runs), Some(cols)) = (
            try_separable_runs(&columns_map, width, cells, columns, budget),
            columns_map.cached(),
        ) {
            let runs = sep_runs.runs.as_slice();
            values.par_chunks_mut(width).enumerate().for_each_init(
                || {
                    let bytes = columns.checked_mul(size_of::<f64>())?;
                    let permit = budget.try_acquire(bytes)?;
                    let mut buf = Vec::new();
                    buf.try_reserve_exact(columns).ok()?;
                    buf.resize(columns, 0.0_f64);
                    Some(SeparableScratch {
                        buf,
                        _permit: permit,
                    })
                },
                |scratch, (y, row)| {
                    sample_global_scalar_output_row(
                        flat,
                        (rows, columns),
                        global_row(y, height, south, north, rows),
                        cols,
                        runs,
                        scratch.as_mut().map(|s| s.buf.as_mut_slice()),
                        row,
                    );
                },
            );
        } else {
            values
                .par_chunks_mut(width)
                .enumerate()
                .for_each(|(y, row)| {
                    let row_pos = global_row(y, height, south, north, rows);
                    match &columns_map {
                        GlobalColumns::Cached { cols, .. } => sample_global_scalar_row_direct(
                            flat,
                            rows,
                            columns,
                            row_pos,
                            cols.iter().copied(),
                            row,
                        ),
                        &GlobalColumns::OnTheFly {
                            width,
                            west,
                            span,
                            columns: src_cols,
                        } => sample_global_scalar_row_direct(
                            flat,
                            rows,
                            columns,
                            row_pos,
                            (0..width).map(|x| global_column(x, width, west, span, src_cols)),
                            row,
                        ),
                    }
                });
        }
    } else {
        values
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| {
                let row_pos = global_row(y, height, south, north, rows);
                match &columns_map {
                    GlobalColumns::Cached { cols, .. } => sample_global_scalar_row_strided(
                        field,
                        rows,
                        row_pos,
                        cols.iter().copied(),
                        row,
                    ),
                    &GlobalColumns::OnTheFly {
                        width,
                        west,
                        span,
                        columns: src_cols,
                    } => sample_global_scalar_row_strided(
                        field,
                        rows,
                        row_pos,
                        (0..width).map(|x| global_column(x, width, west, span, src_cols)),
                        row,
                    ),
                }
            });
    }
    Array2::from_shape_vec((height, width), values)
        .map_err(|_| ReprojectError::InvalidInput("invalid map frame dimensions"))
}

pub(crate) fn regional(
    field: ArrayView2<'_, f32>,
    x: ArrayView1<'_, f64>,
    y: ArrayView1<'_, f64>,
    (width, height): (usize, usize),
) -> Result<Array2<f32>, ReprojectError> {
    let cells = frame_cells(width, height)?;
    let (rows, columns) = field.dim();
    if rows == 0 || columns == 0 || x.len() != cells || y.len() != cells {
        return Err(ReprojectError::InvalidInput(
            "projected cell coordinates do not match the map frame",
        ));
    }
    let mut values = allocate_output_frame(cells)?;
    let max_col = (columns - 1) as f64;
    let max_row = (rows - 1) as f64;
    let cols_f64 = columns as f64;
    let rows_f64 = rows as f64;
    if let (Some(flat), Some(xs), Some(ys)) = (field.as_slice(), x.as_slice(), y.as_slice()) {
        const CHUNK: usize = 4096;
        values
            .par_chunks_mut(CHUNK)
            .zip(xs.par_chunks(CHUNK))
            .zip(ys.par_chunks(CHUNK))
            .for_each(|((out_chunk, x_chunk), y_chunk)| {
                for ((cell, &px), &py) in out_chunk.iter_mut().zip(x_chunk).zip(y_chunk) {
                    // Match the original projected domain, including the outer half cells.
                    let (nearest_x, nearest_y) = (px.round_ties_even(), py.round_ties_even());
                    if !(0.0 <= nearest_x
                        && nearest_x < cols_f64
                        && 0.0 <= nearest_y
                        && nearest_y < rows_f64)
                    {
                        *cell = f32::NAN;
                        continue;
                    }
                    let px = px.clamp(0.0, max_col);
                    let py = py.clamp(0.0, max_row);
                    let (left, top) = (px as usize, py as usize);
                    let (tx, ty) = (px - left as f64, py - top as f64);
                    let nearest = (nearest_x as usize - left, nearest_y as usize - top);
                    if left > 0 && top > 0 && left + 2 < columns && top + 2 < rows {
                        let base1 = top * columns + (left - 1);
                        let base2 = base1 + columns;
                        let s1 = &flat[base1..base1 + 4];
                        let s2 = &flat[base2..base2 + 4];
                        let inner = [s1[1], s1[2], s2[1], s2[2]];
                        if !inner[2 * nearest.1 + nearest.0].is_finite() {
                            *cell = f32::NAN;
                            continue;
                        }
                        let s0 = &flat[base1 - columns..base1 - columns + 4];
                        let s3 = &flat[base2 + columns..base2 + columns + 4];
                        let wx = catmull_rom_weights(tx);
                        let wy = catmull_rom_weights(ty);
                        let mut cubic = 0.0;
                        for (src_row, &wy_val) in [s0, s1, s2, s3].into_iter().zip(&wy) {
                            for (&sample_v, &wx_val) in src_row.iter().zip(&wx) {
                                cubic += f64::from(sample_v) * wx_val * wy_val;
                            }
                        }
                        *cell = finish_bicubic_scalar(inner, tx, ty, cubic);
                        continue;
                    }
                    let (right, bottom) = ((left + 1).min(columns - 1), (top + 1).min(rows - 1));
                    let inner = [
                        flat[top * columns + left],
                        flat[top * columns + right],
                        flat[bottom * columns + left],
                        flat[bottom * columns + right],
                    ];
                    *cell = bicubic_scalar(inner, (tx, ty), nearest, |sx, oy| {
                        let ix = left as isize + (sx as isize - 1);
                        let iy = top as isize + oy;
                        extrap_axis(ix, columns, |rx| {
                            extrap_axis(iy, rows, |ry| f64::from(flat[ry * columns + rx]))
                        })
                    });
                }
            });
    } else {
        values.par_iter_mut().enumerate().for_each(|(index, cell)| {
            let (px, py) = (x[index], y[index]);
            // Match the original projected domain, including the outer half cells.
            let (nearest_x, nearest_y) = (px.round_ties_even(), py.round_ties_even());
            if !(0.0 <= nearest_x
                && nearest_x < cols_f64
                && 0.0 <= nearest_y
                && nearest_y < rows_f64)
            {
                *cell = f32::NAN;
                return;
            }
            let px = px.clamp(0.0, max_col);
            let py = py.clamp(0.0, max_row);
            let (left, top) = (px as usize, py as usize);
            let (right, bottom) = ((left + 1).min(columns - 1), (top + 1).min(rows - 1));
            let (tx, ty) = (px - left as f64, py - top as f64);
            let inner = [
                field[[top, left]],
                field[[top, right]],
                field[[bottom, left]],
                field[[bottom, right]],
            ];
            let nearest = (nearest_x as usize - left, nearest_y as usize - top);
            if left > 0 && top > 0 && left + 2 < columns && top + 2 < rows {
                *cell = bicubic_scalar(inner, (tx, ty), nearest, |sx, oy| {
                    f64::from(field[[(top as isize + oy) as usize, left - 1 + sx]])
                });
                return;
            }
            *cell = bicubic_scalar(inner, (tx, ty), nearest, |sx, oy| {
                let ix = left as isize + (sx as isize - 1);
                let iy = top as isize + oy;
                extrap_axis(ix, columns, |rx| {
                    extrap_axis(iy, rows, |ry| f64::from(field[[ry, rx]]))
                })
            });
        });
    }
    Array2::from_shape_vec((height, width), values)
        .map_err(|_| ReprojectError::InvalidInput("invalid map frame dimensions"))
}

fn sample_global_ptype_row_contiguous(
    flat: &[f32],
    rows: usize,
    columns: usize,
    (top, ty): (usize, f64),
    scale: PtypeScale,
    cols: impl Iterator<Item = GlobalColumn>,
    row: &mut [f32],
) {
    let bottom = (top + 1).min(rows - 1);
    let wy = catmull_rom_weights(ty);
    let r1 = &flat[top * columns..(top + 1) * columns];
    let r2 = &flat[bottom * columns..(bottom + 1) * columns];
    let interior = top > 0 && top + 2 < rows;
    let (r0, r3) = if interior {
        (
            &flat[(top - 1) * columns..top * columns],
            &flat[(top + 2) * columns..(top + 3) * columns],
        )
    } else {
        (r1, r2)
    };
    let col_rates = |c: usize| -> [f64; 4] {
        if interior {
            [
                decode_ptype(r0[c], scale.stride).1,
                decode_ptype(r1[c], scale.stride).1,
                decode_ptype(r2[c], scale.stride).1,
                decode_ptype(r3[c], scale.stride).1,
            ]
        } else {
            [-1, 0, 1, 2].map(|oy| {
                extrap_axis(top as isize + oy, rows, |ry| {
                    decode_ptype(flat[ry * columns + c], scale.stride).1
                })
                .max(0.0)
            })
        }
    };
    // Each wet non-constant pixel reuses the decoded 4x4 rate stencil, advances
    // it one column across adjacent pixels, or reloads after a dry/constant gap,
    // while accumulating in exact row-outer order to preserve floor decisions.
    let mut previous = None;
    let mut stencil = [[0.0_f64; 4]; 4];
    for (cell, col) in row.iter_mut().zip(cols) {
        let [x0, left, right, x3] = col.xs;
        let inner = [r1[left], r1[right], r2[left], r2[right]];
        if inner.iter().all(|v| !v.is_finite()) {
            *cell = f32::NAN;
            continue;
        }
        // A constant inner square fixes both the clamped rate
        // and the winning category regardless of the outer ring.
        if inner[1..].iter().all(|&v| v == inner[0]) {
            *cell = constant_ptype_cell(inner[0], scale);
            continue;
        }
        let decoded = inner.map(|value| decode_ptype(value, scale.stride));
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for (_, rate) in decoded {
            low = low.min(rate);
            high = high.max(rate);
        }
        if high < scale.floor {
            *cell = f32::NAN;
            continue;
        }
        if previous != Some(left) {
            if previous == Some(x0) {
                stencil.rotate_left(1);
                stencil[3] = col_rates(x3);
            } else if interior {
                stencil = [
                    col_rates(x0),
                    [
                        decode_ptype(r0[left], scale.stride).1,
                        decoded[0].1,
                        decoded[2].1,
                        decode_ptype(r3[left], scale.stride).1,
                    ],
                    [
                        decode_ptype(r0[right], scale.stride).1,
                        decoded[1].1,
                        decoded[3].1,
                        decode_ptype(r3[right], scale.stride).1,
                    ],
                    col_rates(x3),
                ];
            } else {
                stencil = [
                    col_rates(x0),
                    col_rates(left),
                    col_rates(right),
                    col_rates(x3),
                ];
            }
            previous = Some(left);
        }
        let mut cubic = 0.0;
        for (uy, &wy_val) in wy.iter().enumerate() {
            for (ux, &wx_val) in col.wx.iter().enumerate() {
                cubic += stencil[ux][uy] * wx_val * wy_val;
            }
        }
        *cell = finish_bicubic_ptype(decoded, low, high, col.tx, ty, scale, cubic);
    }
}

fn sample_global_ptype_row_strided(
    field: ArrayView2<'_, f32>,
    rows: usize,
    (top, ty): (usize, f64),
    scale: PtypeScale,
    cols: impl Iterator<Item = GlobalColumn>,
    row: &mut [f32],
) {
    let bottom = (top + 1).min(rows - 1);
    let wy = catmull_rom_weights(ty);
    for (cell, col) in row.iter_mut().zip(cols) {
        let [_, left, right, _] = col.xs;
        let inner = [
            field[[top, left]],
            field[[top, right]],
            field[[bottom, left]],
            field[[bottom, right]],
        ];
        if inner.iter().all(|v| !v.is_finite()) {
            *cell = f32::NAN;
            continue;
        }
        if inner[1..].iter().all(|&v| v == inner[0]) {
            *cell = constant_ptype_cell(inner[0], scale);
            continue;
        }
        if top > 0 && top + 2 < rows {
            *cell = bicubic_ptype_weights(inner, (col.tx, ty), col.wx, wy, scale, |sx, oy| {
                decode_ptype(
                    field[[(top as isize + oy) as usize, col.xs[sx]]],
                    scale.stride,
                )
                .1
            });
            continue;
        }
        *cell = bicubic_ptype_weights(inner, (col.tx, ty), col.wx, wy, scale, |sx, oy| {
            let iy = top as isize + oy;
            let c = col.xs[sx];
            extrap_axis(iy, rows, |ry| decode_ptype(field[[ry, c]], scale.stride).1).max(0.0)
        });
    }
}

pub(crate) fn regular_global_ptype(
    field: ArrayView2<'_, f32>,
    size: (usize, usize),
    bounds: (f64, f64, f64, f64),
    scale: PtypeScale,
) -> Result<Array2<f32>, ReprojectError> {
    regular_global_ptype_with_budget(field, size, bounds, scale, OptionalMemoryBudget::global())
}

fn regular_global_ptype_with_budget(
    field: ArrayView2<'_, f32>,
    (width, height): (usize, usize),
    (west, east, south, north): (f64, f64, f64, f64),
    scale: PtypeScale,
    budget: OptionalMemoryBudget<'_>,
) -> Result<Array2<f32>, ReprojectError> {
    scale.validate()?;
    let (rows, columns) = field.dim();
    let cells = frame_cells(width, height)?;
    if rows < 2 || columns < 2 {
        return Err(ReprojectError::InvalidInput(
            "expected a regular global grid with at least two rows and columns",
        ));
    }
    let span = east - west;
    if !(span > 0.0 && span <= 360.0 && south >= -90.0 && north <= 90.0 && north > south) {
        return Err(ReprojectError::InvalidInput("invalid map frame bounds"));
    }

    let mut values = allocate_output_frame(cells)?;
    let columns_map = GlobalColumns::new(width, height, west, span, columns, budget);
    if let Some(flat) = field.as_slice() {
        values
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| {
                let row_pos = global_row(y, height, south, north, rows);
                match &columns_map {
                    GlobalColumns::Cached { cols, .. } => sample_global_ptype_row_contiguous(
                        flat,
                        rows,
                        columns,
                        row_pos,
                        scale,
                        cols.iter().copied(),
                        row,
                    ),
                    &GlobalColumns::OnTheFly {
                        width,
                        west,
                        span,
                        columns: src_cols,
                    } => sample_global_ptype_row_contiguous(
                        flat,
                        rows,
                        columns,
                        row_pos,
                        scale,
                        (0..width).map(|x| global_column(x, width, west, span, src_cols)),
                        row,
                    ),
                }
            });
    } else {
        values
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| {
                let row_pos = global_row(y, height, south, north, rows);
                match &columns_map {
                    GlobalColumns::Cached { cols, .. } => sample_global_ptype_row_strided(
                        field,
                        rows,
                        row_pos,
                        scale,
                        cols.iter().copied(),
                        row,
                    ),
                    &GlobalColumns::OnTheFly {
                        width,
                        west,
                        span,
                        columns: src_cols,
                    } => sample_global_ptype_row_strided(
                        field,
                        rows,
                        row_pos,
                        scale,
                        (0..width).map(|x| global_column(x, width, west, span, src_cols)),
                        row,
                    ),
                }
            });
    }
    Array2::from_shape_vec((height, width), values)
        .map_err(|_| ReprojectError::InvalidInput("invalid map frame dimensions"))
}

pub(crate) fn regional_ptype(
    field: ArrayView2<'_, f32>,
    x: ArrayView1<'_, f64>,
    y: ArrayView1<'_, f64>,
    (width, height): (usize, usize),
    scale: PtypeScale,
) -> Result<Array2<f32>, ReprojectError> {
    scale.validate()?;
    let cells = frame_cells(width, height)?;
    let (rows, columns) = field.dim();
    if rows == 0 || columns == 0 || x.len() != cells || y.len() != cells {
        return Err(ReprojectError::InvalidInput(
            "projected cell coordinates do not match the map frame",
        ));
    }
    let mut values = allocate_output_frame(cells)?;
    let max_col = (columns - 1) as f64;
    let max_row = (rows - 1) as f64;
    let cols_f64 = columns as f64;
    let rows_f64 = rows as f64;
    if let (Some(flat), Some(xs), Some(ys)) = (field.as_slice(), x.as_slice(), y.as_slice()) {
        const CHUNK: usize = 4096;
        values
            .par_chunks_mut(CHUNK)
            .zip(xs.par_chunks(CHUNK))
            .zip(ys.par_chunks(CHUNK))
            .for_each(|((out_chunk, x_chunk), y_chunk)| {
                for ((cell, &px), &py) in out_chunk.iter_mut().zip(x_chunk).zip(y_chunk) {
                    let (nearest_x, nearest_y) = (px.round_ties_even(), py.round_ties_even());
                    if !(0.0 <= nearest_x
                        && nearest_x < cols_f64
                        && 0.0 <= nearest_y
                        && nearest_y < rows_f64)
                    {
                        *cell = f32::NAN;
                        continue;
                    }
                    let px = px.clamp(0.0, max_col);
                    let py = py.clamp(0.0, max_row);
                    let (left, top) = (px as usize, py as usize);
                    let (tx, ty) = (px - left as f64, py - top as f64);
                    if left > 0 && top > 0 && left + 2 < columns && top + 2 < rows {
                        let base1 = top * columns + (left - 1);
                        let base2 = base1 + columns;
                        let s1 = &flat[base1..base1 + 4];
                        let s2 = &flat[base2..base2 + 4];
                        let inner = [s1[1], s1[2], s2[1], s2[2]];
                        if inner.iter().all(|v| !v.is_finite()) {
                            *cell = f32::NAN;
                            continue;
                        }
                        if inner[1..].iter().all(|&v| v == inner[0]) {
                            *cell = constant_ptype_cell(inner[0], scale);
                            continue;
                        }
                        let decoded = inner.map(|value| decode_ptype(value, scale.stride));
                        let mut low = f64::INFINITY;
                        let mut high = f64::NEG_INFINITY;
                        for (_, rate) in decoded {
                            low = low.min(rate);
                            high = high.max(rate);
                        }
                        if high < scale.floor {
                            *cell = f32::NAN;
                            continue;
                        }
                        let s0 = &flat[base1 - columns..base1 - columns + 4];
                        let s3 = &flat[base2 + columns..base2 + columns + 4];
                        let wx = catmull_rom_weights(tx);
                        let wy = catmull_rom_weights(ty);
                        let rates = [
                            [
                                decode_ptype(s0[0], scale.stride).1,
                                decode_ptype(s0[1], scale.stride).1,
                                decode_ptype(s0[2], scale.stride).1,
                                decode_ptype(s0[3], scale.stride).1,
                            ],
                            [
                                decode_ptype(s1[0], scale.stride).1,
                                decoded[0].1,
                                decoded[1].1,
                                decode_ptype(s1[3], scale.stride).1,
                            ],
                            [
                                decode_ptype(s2[0], scale.stride).1,
                                decoded[2].1,
                                decoded[3].1,
                                decode_ptype(s2[3], scale.stride).1,
                            ],
                            [
                                decode_ptype(s3[0], scale.stride).1,
                                decode_ptype(s3[1], scale.stride).1,
                                decode_ptype(s3[2], scale.stride).1,
                                decode_ptype(s3[3], scale.stride).1,
                            ],
                        ];
                        let mut cubic = 0.0;
                        for (row_rates, &wy_val) in rates.iter().zip(&wy) {
                            for (&rate, &wx_val) in row_rates.iter().zip(&wx) {
                                cubic += rate * wx_val * wy_val;
                            }
                        }
                        *cell = finish_bicubic_ptype(decoded, low, high, tx, ty, scale, cubic);
                        continue;
                    }
                    let (right, bottom) = ((left + 1).min(columns - 1), (top + 1).min(rows - 1));
                    let inner = [
                        flat[top * columns + left],
                        flat[top * columns + right],
                        flat[bottom * columns + left],
                        flat[bottom * columns + right],
                    ];
                    if inner.iter().all(|v| !v.is_finite()) {
                        *cell = f32::NAN;
                        continue;
                    }
                    if inner[1..].iter().all(|&v| v == inner[0]) {
                        *cell = constant_ptype_cell(inner[0], scale);
                        continue;
                    }
                    *cell = bicubic_ptype(inner, (tx, ty), scale, |sx, oy| {
                        let ix = left as isize + (sx as isize - 1);
                        let iy = top as isize + oy;
                        extrap_axis(ix, columns, |rx| {
                            extrap_axis(iy, rows, |ry| {
                                decode_ptype(flat[ry * columns + rx], scale.stride).1
                            })
                        })
                        .max(0.0)
                    });
                }
            });
    } else {
        values.par_iter_mut().enumerate().for_each(|(index, cell)| {
            let (px, py) = (x[index], y[index]);
            let (nearest_x, nearest_y) = (px.round_ties_even(), py.round_ties_even());
            if !(0.0 <= nearest_x
                && nearest_x < cols_f64
                && 0.0 <= nearest_y
                && nearest_y < rows_f64)
            {
                *cell = f32::NAN;
                return;
            }
            let px = px.clamp(0.0, max_col);
            let py = py.clamp(0.0, max_row);
            let (left, top) = (px as usize, py as usize);
            let (right, bottom) = ((left + 1).min(columns - 1), (top + 1).min(rows - 1));
            let (tx, ty) = (px - left as f64, py - top as f64);
            let inner = [
                field[[top, left]],
                field[[top, right]],
                field[[bottom, left]],
                field[[bottom, right]],
            ];
            if inner.iter().all(|v| !v.is_finite()) {
                *cell = f32::NAN;
                return;
            }
            if inner[1..].iter().all(|&v| v == inner[0]) {
                *cell = constant_ptype_cell(inner[0], scale);
                return;
            }
            if left > 0 && top > 0 && left + 2 < columns && top + 2 < rows {
                *cell = bicubic_ptype(inner, (tx, ty), scale, |sx, oy| {
                    decode_ptype(
                        field[[(top as isize + oy) as usize, left - 1 + sx]],
                        scale.stride,
                    )
                    .1
                });
                return;
            }
            *cell = bicubic_ptype(inner, (tx, ty), scale, |sx, oy| {
                let ix = left as isize + (sx as isize - 1);
                let iy = top as isize + oy;
                extrap_axis(ix, columns, |rx| {
                    extrap_axis(iy, rows, |ry| decode_ptype(field[[ry, rx]], scale.stride).1)
                })
                .max(0.0)
            });
        });
    }
    Array2::from_shape_vec((height, width), values)
        .map_err(|_| ReprojectError::InvalidInput("invalid map frame dimensions"))
}

#[inline]
fn global_column(x: usize, width: usize, west: f64, span: f64, columns: usize) -> GlobalColumn {
    // The source has a row at each pole and starts at -180° without a duplicate
    // longitude column. The output has half-cell insets at all four edges.
    let longitude = west + (x as f64 + 0.5) * span / width as f64;
    let column = (longitude + 180.0).rem_euclid(360.0) * columns as f64 / 360.0;
    let left = column.floor() as usize % columns;
    let right = (left + 1) % columns;
    let tx = column.fract();
    GlobalColumn {
        xs: [
            (left + columns - 1) % columns,
            left,
            right,
            (left + 2) % columns,
        ],
        tx,
        wx: catmull_rom_weights(tx),
        near_x: usize::from(tx >= 0.5),
    }
}

fn global_row(y: usize, height: usize, south: f64, north: f64, rows: usize) -> (usize, f64) {
    let latitude = north - (y as f64 + 0.5) * (north - south) / height as f64;
    let source_y = (90.0 - latitude) * (rows - 1) as f64 / 180.0;
    (source_y.floor() as usize, source_y.fract())
}

fn frame_cells(width: usize, height: usize) -> Result<usize, ReprojectError> {
    width
        .checked_mul(height)
        .filter(|&cells| cells > 0 && cells <= isize::MAX as usize / size_of::<f32>())
        .ok_or(ReprojectError::InvalidInput("invalid map frame dimensions"))
}

fn allocate_output_frame(cells: usize) -> Result<Vec<f32>, ReprojectError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(cells)
        .map_err(|_| ReprojectError::OutOfMemory)?;
    values.resize(cells, 0.0_f32);
    Ok(values)
}

fn extrap_axis(i: isize, len: usize, read: impl Fn(usize) -> f64) -> f64 {
    if len == 1 {
        read(0)
    } else if i < 0 {
        2.0 * read(0) - read(1)
    } else if i >= len as isize {
        2.0 * read(len - 1) - read(len - 2)
    } else {
        read(i as usize)
    }
}

#[inline]
fn catmull_rom_weights(t: f64) -> [f64; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

fn bicubic_scalar_weights(
    inner: [f32; 4],
    (tx, ty): (f64, f64),
    wx: [f64; 4],
    wy: [f64; 4],
    (near_x, near_y): (usize, usize),
    sample: impl Fn(usize, isize) -> f64,
) -> f32 {
    if !inner[2 * near_y + near_x].is_finite() {
        // Keep the missing footprint of the source cell.
        return f32::NAN;
    }
    let mut cubic = 0.0;
    for (uy, &wy_val) in wy.iter().enumerate() {
        let oy = uy as isize - 1;
        for (ux, &wx_val) in wx.iter().enumerate() {
            cubic += sample(ux, oy) * wx_val * wy_val;
        }
    }
    finish_bicubic_scalar(inner, tx, ty, cubic)
}

fn bicubic_scalar(
    inner: [f32; 4],
    (tx, ty): (f64, f64),
    (near_x, near_y): (usize, usize),
    sample: impl Fn(usize, isize) -> f64,
) -> f32 {
    if !inner[2 * near_y + near_x].is_finite() {
        // Keep the missing footprint of the source cell.
        return f32::NAN;
    }
    bicubic_scalar_weights(
        inner,
        (tx, ty),
        catmull_rom_weights(tx),
        catmull_rom_weights(ty),
        (near_x, near_y),
        sample,
    )
}

fn decode_ptype(value: f32, stride: f64) -> (Option<usize>, f64) {
    if !value.is_finite() {
        return (None, 0.0);
    }
    let v = f64::from(value);
    // The two product encodings have exact integer band edges. Every
    // neighboring f32 is far enough away to stay on its side after division.
    if stride == 10.0 || stride == 100.0 {
        return if v >= 3.0 * stride {
            (Some(3), v - 3.0 * stride)
        } else if v >= 2.0 * stride {
            (Some(2), v - 2.0 * stride)
        } else if v >= stride {
            (Some(1), v - stride)
        } else {
            (Some(0), v.max(0.0))
        };
    }
    let cat = ((v / stride).floor() as i32).clamp(0, 3) as usize;
    (Some(cat), (v - cat as f64 * stride).max(0.0))
}

fn bicubic_ptype_weights(
    inner: [f32; 4],
    (tx, ty): (f64, f64),
    wx: [f64; 4],
    wy: [f64; 4],
    scale: PtypeScale,
    mut rate_at: impl FnMut(usize, isize) -> f64,
) -> f32 {
    let decoded = inner.map(|value| decode_ptype(value, scale.stride));
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for (_, rate) in decoded {
        low = low.min(rate);
        high = high.max(rate);
    }
    // The interpolated rate is clamped to these corners, so even a wet outer
    // sample cannot make this cell visible when all four rates are below the floor.
    if high < scale.floor {
        return f32::NAN;
    }

    let mut cubic = 0.0;
    for (uy, &wy_val) in wy.iter().enumerate() {
        let oy = uy as isize - 1;
        for (ux, &wx_val) in wx.iter().enumerate() {
            cubic += rate_at(ux, oy) * wx_val * wy_val;
        }
    }
    finish_bicubic_ptype(decoded, low, high, tx, ty, scale, cubic)
}

fn bicubic_ptype(
    inner: [f32; 4],
    (tx, ty): (f64, f64),
    scale: PtypeScale,
    rate_at: impl FnMut(usize, isize) -> f64,
) -> f32 {
    bicubic_ptype_weights(
        inner,
        (tx, ty),
        catmull_rom_weights(tx),
        catmull_rom_weights(ty),
        scale,
        rate_at,
    )
}

#[cfg(test)]
mod tests;
