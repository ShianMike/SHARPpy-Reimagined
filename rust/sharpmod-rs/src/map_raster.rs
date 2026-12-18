//! Model-overlay colors and raster contours, independent of Python rendering.

use crate::numeric_grid::{Buffer, BufferView};
use rayon::prelude::*;

pub(crate) mod reproject;

pub(crate) struct Palette {
    edges: Vec<f64>,
    colors: Vec<[u8; 3]>,
    stepped: bool,
    floor: Option<f64>,
    ceiling: Option<f64>,
}

pub(crate) fn rgb(hex: &str) -> Result<[u8; 3], String> {
    let bytes = hex.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return Err("expected a #rrggbb color".into());
    }
    let mut output = [0; 3];
    for (channel, pair) in bytes[1..].as_chunks::<2>().0.iter().enumerate() {
        let digit = |byte: u8| (byte as char).to_digit(16).ok_or("invalid hex color");
        output[channel] = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Ok(output)
}

impl Palette {
    pub fn new(
        stops: Vec<(f64, String)>,
        stepped: bool,
        floor: Option<f64>,
        ceiling: Option<f64>,
    ) -> Result<Self, String> {
        if stops.len() < 2
            || stops.iter().any(|(value, _)| !value.is_finite())
            || stops.windows(2).any(|pair| pair[1].0 <= pair[0].0)
        {
            return Err("palette stops must be finite and strictly ascending".into());
        }
        let mut edges = Vec::with_capacity(stops.len());
        let mut colors = Vec::with_capacity(stops.len());
        for (value, color) in stops {
            edges.push(value);
            colors.push(rgb(&color)?);
        }
        Ok(Self {
            edges,
            colors,
            stepped,
            floor,
            ceiling,
        })
    }

    pub fn limits(&self) -> (f64, f64) {
        (self.edges[0], self.edges[self.edges.len() - 1])
    }

    #[inline]
    fn band(&self, value: f64) -> [u8; 3] {
        let index = if value.is_nan() {
            self.edges.len() - 1
        } else {
            self.edges
                .partition_point(|&edge| edge <= value)
                .saturating_sub(1)
        };
        self.colors[index]
    }

    pub fn lut(&self, size: usize) -> Result<Vec<u8>, String> {
        if !(2..=65536).contains(&size) {
            return Err("color lookup size must be between 2 and 65536".into());
        }
        let (low, high) = self.limits();
        let step = (high - low) / (size - 1) as f64;
        let denom = (size - 1) as f64;
        let mut output = vec![0u8; size * 4];
        let pixels = output.as_chunks_mut::<4>().0;
        if self.stepped {
            let mut seg = 0usize;
            let last_seg = self.edges.len() - 1;
            for (index, pixel) in pixels.iter_mut().enumerate() {
                let value = if index == size - 1 {
                    high
                } else if step == 0.0 {
                    index as f64 / denom * (high - low) + low
                } else {
                    index as f64 * step + low
                };
                let color = if value.is_nan() {
                    self.colors[last_seg]
                } else {
                    while seg < last_seg && self.edges[seg + 1] <= value {
                        seg += 1;
                    }
                    self.colors[seg]
                };
                *pixel = [color[0], color[1], color[2], 255];
            }
            return Ok(output);
        }

        // Continuous LUT: walk segments monotonically and cache per-segment slopes.
        let mut seg = 0usize;
        let last_idx = self.edges.len() - 1;
        let slopes_for = |i: usize| -> (f64, [f64; 3], [f64; 3]) {
            let a = self.edges[i];
            let b = self.edges[i + 1];
            let first = self.colors[i];
            let last = self.colors[i + 1];
            let inv_span = b - a;
            let base = [
                f64::from(first[0]),
                f64::from(first[1]),
                f64::from(first[2]),
            ];
            let slopes = [
                (f64::from(last[0]) - base[0]) / inv_span,
                (f64::from(last[1]) - base[1]) / inv_span,
                (f64::from(last[2]) - base[2]) / inv_span,
            ];
            (a, base, slopes)
        };
        let (mut a, mut base, mut slopes) = slopes_for(0);
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let value = if index == size - 1 {
                high
            } else if step == 0.0 {
                index as f64 / denom * (high - low) + low
            } else {
                index as f64 * step + low
            };
            let color = if value.is_nan() || value < self.edges[0] {
                self.colors[0]
            } else if value >= self.edges[last_idx] {
                self.colors[last_idx]
            } else {
                if self.edges[seg + 1] <= value {
                    while seg + 1 < last_idx && self.edges[seg + 1] <= value {
                        seg += 1;
                    }
                    let next = slopes_for(seg);
                    a = next.0;
                    base = next.1;
                    slopes = next.2;
                }
                let dx = value - a;
                [
                    (slopes[0] * dx + base[0]).clamp(0.0, 255.0) as u8,
                    (slopes[1] * dx + base[1]).clamp(0.0, 255.0) as u8,
                    (slopes[2] * dx + base[2]).clamp(0.0, 255.0) as u8,
                ]
            };
            *pixel = [color[0], color[1], color[2], 255];
        }
        Ok(output)
    }

    #[cfg(test)]
    pub fn colorize(&self, values: &Buffer, cells: usize, size: usize) -> Result<Vec<u8>, String> {
        self.colorize_view(values.as_view(), cells, size)
    }

    pub fn colorize_view(
        &self,
        values: BufferView<'_>,
        cells: usize,
        size: usize,
    ) -> Result<Vec<u8>, String> {
        let table = if self.stepped {
            Vec::new()
        } else {
            self.lut(size)?
        };
        let out_bytes = cells.checked_mul(4).ok_or("raster dimensions overflow")?;
        if cells == 0 {
            return Ok(Vec::new());
        }
        let (low, high) = self.limits();
        let span = if high > low { high - low } else { 1.0 };
        let floor = self.floor.unwrap_or(low);
        let table = table.as_chunks::<4>().0;
        let mut output = vec![0u8; out_bytes];
        let pixels = output.as_chunks_mut::<4>().0;

        // Broadcast scalar fast path: compute one RGBA pixel and fill.
        if values.len() == 1 {
            let color = match values {
                BufferView::Single(slice) => {
                    let v = slice[0];
                    let mut c = if self.stepped {
                        let [r, g, b] = self.band(f64::from(v));
                        [r, g, b, 255]
                    } else {
                        let idx = (((v - low as f32) / span as f32).clamp(0.0, 1.0)
                            * (size - 1) as f32) as usize;
                        table[idx]
                    };
                    let ceil_f = self.ceiling.map_or(f32::INFINITY, |limit| limit as f32);
                    if !v.is_finite() || v < floor as f32 || v > ceil_f {
                        c[3] = 0;
                    }
                    c
                }
                BufferView::Double(slice) => {
                    let v = slice[0];
                    let mut c = if self.stepped {
                        let [r, g, b] = self.band(v);
                        [r, g, b, 255]
                    } else {
                        let idx = (((v - low) / span).clamp(0.0, 1.0) * (size - 1) as f64) as usize;
                        table[idx]
                    };
                    let ceil_d = self.ceiling.unwrap_or(f64::INFINITY);
                    if !v.is_finite() || v < floor || v > ceil_d {
                        c[3] = 0;
                    }
                    c
                }
            };
            pixels.fill(color);
            return Ok(output);
        }

        const CHUNK: usize = 4096;
        match (values, self.stepped) {
            (BufferView::Single(slice), false) => {
                let low_f = low as f32;
                let span_f = span as f32;
                let scale_f = (size - 1) as f32;
                let floor_f = floor as f32;
                let ceil_f = self.ceiling.map_or(f32::INFINITY, |limit| limit as f32);
                pixels
                    .par_chunks_mut(CHUNK)
                    .zip(slice[..cells].par_chunks(CHUNK))
                    .for_each(|(dst_chunk, src_chunk)| {
                        for (pixel, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                            let normalized = ((v - low_f) / span_f).clamp(0.0, 1.0) * scale_f;
                            // A NaN casts to slot zero. Keep its RGB even when alpha is zero.
                            let mut color = table[normalized as usize];
                            if !v.is_finite() || v < floor_f || v > ceil_f {
                                color[3] = 0;
                            }
                            *pixel = color;
                        }
                    });
            }
            (BufferView::Double(slice), false) => {
                let scale = (size - 1) as f64;
                let ceil_d = self.ceiling.unwrap_or(f64::INFINITY);
                pixels
                    .par_chunks_mut(CHUNK)
                    .zip(slice[..cells].par_chunks(CHUNK))
                    .for_each(|(dst_chunk, src_chunk)| {
                        for (pixel, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                            let normalized = ((v - low) / span).clamp(0.0, 1.0) * scale;
                            let mut color = table[normalized as usize];
                            if !v.is_finite() || v < floor || v > ceil_d {
                                color[3] = 0;
                            }
                            *pixel = color;
                        }
                    });
            }
            (BufferView::Single(slice), true) => {
                let floor_f = floor as f32;
                let ceil_f = self.ceiling.map_or(f32::INFINITY, |limit| limit as f32);
                pixels
                    .par_chunks_mut(CHUNK)
                    .zip(slice[..cells].par_chunks(CHUNK))
                    .for_each(|(dst_chunk, src_chunk)| {
                        for (pixel, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                            let [r, g, b] = self.band(f64::from(v));
                            let alpha = if !v.is_finite() || v < floor_f || v > ceil_f {
                                0
                            } else {
                                255
                            };
                            *pixel = [r, g, b, alpha];
                        }
                    });
            }
            (BufferView::Double(slice), true) => {
                let ceil_d = self.ceiling.unwrap_or(f64::INFINITY);
                pixels
                    .par_chunks_mut(CHUNK)
                    .zip(slice[..cells].par_chunks(CHUNK))
                    .for_each(|(dst_chunk, src_chunk)| {
                        for (pixel, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                            let [r, g, b] = self.band(v);
                            let alpha = if !v.is_finite() || v < floor || v > ceil_d {
                                0
                            } else {
                                255
                            };
                            *pixel = [r, g, b, alpha];
                        }
                    });
            }
        }
        Ok(output)
    }
}

pub(crate) fn draw_contours(
    rgba: &mut [u8],
    values: &Buffer,
    height: usize,
    width: usize,
    interval: f64,
    color: [u8; 3],
    thickness: f64,
) {
    draw_contours_view(
        rgba,
        values.as_view(),
        height,
        width,
        interval,
        color,
        thickness,
    );
}

#[derive(Clone, Copy)]
struct ContourRow {
    width: usize,
    y: usize,
    start: usize,
    end: usize,
    ink: [u8; 4],
    thick: bool,
}

#[inline]
fn mark_contour_row(pixels: &mut [[u8; 4]], curr: &[f64], below: &[f64], row: ContourRow) {
    for x in 0..row.width {
        let current = curr[x];
        if current.is_nan() {
            continue;
        }
        let right = if x + 1 < row.width {
            curr[x + 1]
        } else {
            f64::NAN
        };
        let down = below[x];
        if (!right.is_nan() && right != current) || (!down.is_nan() && down != current) {
            if row.y >= row.start {
                let local = (row.y - row.start) * row.width + x;
                pixels[local] = row.ink;
                if row.thick && x + 1 < row.width {
                    pixels[local + 1] = row.ink;
                }
            }
            if row.thick && row.y + 1 < row.end {
                pixels[(row.y + 1 - row.start) * row.width + x] = row.ink;
            }
        }
    }
}

#[inline]
fn mark_contour_row_f32(pixels: &mut [[u8; 4]], curr: &[f32], below: &[f32], row: ContourRow) {
    for x in 0..row.width {
        let current = curr[x];
        if current.is_nan() {
            continue;
        }
        let right = if x + 1 < row.width {
            curr[x + 1]
        } else {
            f32::NAN
        };
        let down = below[x];
        if (!right.is_nan() && right != current) || (!down.is_nan() && down != current) {
            if row.y >= row.start {
                let local = (row.y - row.start) * row.width + x;
                pixels[local] = row.ink;
                if row.thick && x + 1 < row.width {
                    pixels[local + 1] = row.ink;
                }
            }
            if row.thick && row.y + 1 < row.end {
                pixels[(row.y + 1 - row.start) * row.width + x] = row.ink;
            }
        }
    }
}

pub(crate) fn draw_contours_view(
    rgba: &mut [u8],
    values: BufferView<'_>,
    height: usize,
    width: usize,
    interval: f64,
    color: [u8; 3],
    thickness: f64,
) {
    let cells = height * width;
    if cells == 0 {
        return;
    }
    let thick = thickness >= 2.0;
    let ink = [color[0], color[1], color[2], 255];
    let band_height = height.min(32);

    match values {
        BufferView::Single(slice) if (interval as f32) > 0.0 && (interval as f32).is_finite() => {
            if slice.len() == 1 {
                return;
            }
            let interval_f = interval as f32;
            let fill_levels = |dst: &mut [f32], src: &[f32]| {
                for (out, &v) in dst.iter_mut().zip(src) {
                    *out = if v.is_finite() {
                        (v / interval_f).floor()
                    } else {
                        f32::NAN
                    };
                }
            };
            rgba.as_chunks_mut::<4>()
                .0
                .par_chunks_mut(width * band_height)
                .enumerate()
                .for_each(|(i, pixels)| {
                    let start = i * band_height;
                    let end = start + pixels.len() / width;
                    let mut below = vec![f32::NAN; width];
                    let mut curr = vec![f32::NAN; width];
                    if end < height {
                        fill_levels(&mut below, &slice[end * width..(end + 1) * width]);
                    }
                    for y in (start.saturating_sub(usize::from(thick))..end).rev() {
                        fill_levels(&mut curr, &slice[y * width..(y + 1) * width]);
                        mark_contour_row_f32(
                            pixels,
                            &curr,
                            &below,
                            ContourRow {
                                width,
                                y,
                                start,
                                end,
                                ink,
                                thick,
                            },
                        );
                        std::mem::swap(&mut below, &mut curr);
                    }
                });
            return;
        }
        BufferView::Double(slice) if interval > 0.0 && interval.is_finite() => {
            if slice.len() == 1 {
                return;
            }
            let fill_levels = |dst: &mut [f64], src: &[f64]| {
                for (out, &v) in dst.iter_mut().zip(src) {
                    *out = if v.is_finite() {
                        (v / interval).floor()
                    } else {
                        f64::NAN
                    };
                }
            };
            rgba.as_chunks_mut::<4>()
                .0
                .par_chunks_mut(width * band_height)
                .enumerate()
                .for_each(|(i, pixels)| {
                    let start = i * band_height;
                    let end = start + pixels.len() / width;
                    let mut below = vec![f64::NAN; width];
                    let mut curr = vec![f64::NAN; width];
                    if end < height {
                        fill_levels(&mut below, &slice[end * width..(end + 1) * width]);
                    }
                    for y in (start.saturating_sub(usize::from(thick))..end).rev() {
                        fill_levels(&mut curr, &slice[y * width..(y + 1) * width]);
                        mark_contour_row(
                            pixels,
                            &curr,
                            &below,
                            ContourRow {
                                width,
                                y,
                                start,
                                end,
                                ink,
                                thick,
                            },
                        );
                        std::mem::swap(&mut below, &mut curr);
                    }
                });
            return;
        }
        _ => {}
    }

    // Fallback for subnormal/non-positive intervals where `v / interval` can produce NaN.
    let level = |index| {
        let value = values.value(index);
        if !value.is_finite() {
            None
        } else if values.single() {
            Some(f64::from((value as f32 / interval as f32).floor()))
        } else {
            Some((value / interval).floor())
        }
    };
    rgba.as_chunks_mut::<4>()
        .0
        .par_chunks_mut(width * band_height)
        .enumerate()
        .for_each(|(i, pixels)| {
            let start = i * band_height;
            let end = start + pixels.len() / width;
            let mut below = vec![None; width];
            if end < height {
                for (x, entry) in below.iter_mut().enumerate() {
                    *entry = level(end * width + x);
                }
            }
            for y in (start.saturating_sub(usize::from(thick))..end).rev() {
                let mut right = None;
                for (x, down) in below.iter_mut().enumerate().rev() {
                    let current = level(y * width + x);
                    let edge = current.is_some_and(|v| {
                        right.is_some_and(|r| r != v) || down.is_some_and(|d| d != v)
                    });
                    *down = current;
                    right = current;
                    if !edge {
                        continue;
                    }
                    if y >= start {
                        let local = (y - start) * width + x;
                        pixels[local] = ink;
                        if thick && x + 1 < width {
                            pixels[local + 1] = ink;
                        }
                    }
                    if thick && y + 1 < end {
                        pixels[(y + 1 - start) * width + x] = ink;
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests;
