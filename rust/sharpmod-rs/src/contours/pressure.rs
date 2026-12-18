//! Grid-scale smoothing for displayed mean sea-level pressure.

use super::Projection;
use rayon::prelude::*;

// Target roughly 11 km wherever the map grid resolves it. Bound the kernel
// at high latitudes and on very fine grids to keep the work per cell bounded.
const SIGMA_DEGREES: f64 = 0.10;
const MAX_SIGMA_SAMPLES: f64 = 4.0;
const MAX_KERNEL_RADIUS: usize = (3.0 * MAX_SIGMA_SAMPLES) as usize;
const MAX_KERNEL_LEN: usize = 2 * MAX_KERNEL_RADIUS + 1;
const REFERENCE_HPA: f64 = 1000.0;

struct Kernel {
    weights: [f64; MAX_KERNEL_LEN],
    len: usize,
}

impl Kernel {
    #[inline]
    fn as_slice(&self) -> &[f64] {
        &self.weights[..self.len]
    }
}

fn weights(degrees_per_sample: f64, samples: usize) -> Kernel {
    let sigma = (SIGMA_DEGREES / degrees_per_sample).min(MAX_SIGMA_SAMPLES);
    let radius = ((3.0 * sigma) as usize).min(samples - 1);
    let len = 2 * radius + 1;
    let mut buf = [0.0; MAX_KERNEL_LEN];
    let mut sum = 0.0;
    for (i, offset) in (-(radius as isize)..=radius as isize).enumerate() {
        let w = (-0.5 * (offset as f64 / sigma).powi(2)).exp();
        buf[i] = w;
        sum += w;
    }
    for w in &mut buf[..len] {
        *w /= sum;
    }
    Kernel { weights: buf, len }
}

// Separate sum and coverage slices let LLVM vectorize each tap across contiguous
// `f64` lanes while keeping exact tap-by-tap summation order.
#[inline]
fn accumulate_slice(output: &mut [f64], samples: &[f64], weight: f64) {
    for (dst, &src) in output.iter_mut().zip(samples) {
        *dst += src * weight;
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn accumulate_4_slices(
    output: &mut [f64],
    s0: &[f64],
    w0: f64,
    s1: &[f64],
    w1: f64,
    s2: &[f64],
    w2: f64,
    s3: &[f64],
    w3: f64,
) {
    let n = output.len();
    let s0 = &s0[..n];
    let s1 = &s1[..n];
    let s2 = &s2[..n];
    let s3 = &s3[..n];
    for i in 0..n {
        let mut v = output[i];
        v += s0[i] * w0;
        v += s1[i] * w1;
        v += s2[i] * w2;
        v += s3[i] * w3;
        output[i] = v;
    }
}

#[inline]
fn accumulate_taps_1d(output: &mut [f64], padded: &[f64], kernel: &[f64]) {
    let mut tap = 0;
    while tap + 4 <= kernel.len() {
        accumulate_4_slices(
            output,
            &padded[tap..],
            kernel[tap],
            &padded[tap + 1..],
            kernel[tap + 1],
            &padded[tap + 2..],
            kernel[tap + 2],
            &padded[tap + 3..],
            kernel[tap + 3],
        );
        tap += 4;
    }
    while tap < kernel.len() {
        accumulate_slice(output, &padded[tap..], kernel[tap]);
        tap += 1;
    }
}

#[inline]
fn accumulate_vertical_rows(output: &mut [f64], rows: &[f64], width: usize, weights: &[f64]) {
    let mut i = 0;
    while i + 4 <= weights.len() {
        let r0 = &rows[i * width..(i + 1) * width];
        let r1 = &rows[(i + 1) * width..(i + 2) * width];
        let r2 = &rows[(i + 2) * width..(i + 3) * width];
        let r3 = &rows[(i + 3) * width..(i + 4) * width];
        accumulate_4_slices(
            output,
            r0,
            weights[i],
            r1,
            weights[i + 1],
            r2,
            weights[i + 2],
            r3,
            weights[i + 3],
        );
        i += 4;
    }
    while i < weights.len() {
        accumulate_slice(output, &rows[i * width..(i + 1) * width], weights[i]);
        i += 1;
    }
}

#[inline]
fn accumulate_uniform(output: &mut [f64], value: f64, weight: f64) {
    let delta = value * weight;
    for dst in output {
        *dst += delta;
    }
}

/// Filter the display grid before tracing contours. Carry weighted sums and
/// valid coverage through both axes so missing samples cannot dilute pressure.
/// The source mask is retained and full-width maps wrap at the date line.
pub(crate) fn smooth_grid(
    values: &[f64],
    height: usize,
    width: usize,
    projection: &Projection,
) -> Vec<f64> {
    let latitude_step = projection.latitude_span / projection.height;
    let longitude_step = projection.longitude_span / projection.width;
    let wraps = projection.longitude_span == 360.0;
    let vertical_kernel = weights(latitude_step, height);
    let vertical_weights = vertical_kernel.as_slice();
    let vertical_radius = vertical_weights.len() / 2;

    let mut result = vec![0.0; values.len()];
    // Keep the filtered rows for one band and its vertical neighbors local.
    const BAND_ROWS: usize = 64;
    result
        .par_chunks_mut(width * BAND_ROWS.min(height))
        .enumerate()
        .for_each(|(band, output)| {
            let first = band * BAND_ROWS;
            let last = first + output.len() / width;
            let base = first.saturating_sub(vertical_radius);
            let limit = (last + vertical_radius).min(height);
            let band_total_rows = limit - base;
            let mut hor_sum = vec![0.0; band_total_rows * width];
            let mut hor_cov: Vec<f64> = Vec::new();
            // `Some((margin, interior_cov))` when the row is all-finite: columns in
            // `margin..width - margin` all share `interior_cov` exactly.
            // For regional all-finite rows with `margin > 0`, edge column coverages
            // live in `edge_cov` so bands without NaNs never allocate a full `hor_cov`.
            let mut row_uniform_cov: Vec<Option<(usize, f64)>> = vec![None; band_total_rows];
            let mut edge_cov: Vec<[f64; 2 * MAX_KERNEL_RADIUS]> = Vec::new();
            let mut pad_val = Vec::with_capacity(width + 2 * MAX_KERNEL_RADIUS);
            let mut pad_cov = Vec::with_capacity(width + 2 * MAX_KERNEL_RADIUS);

            let ensure_hor_cov = |hor_cov: &mut Vec<f64>,
                                  row_uniform_cov: &[Option<(usize, f64)>],
                                  edge_cov: &[[f64; 2 * MAX_KERNEL_RADIUS]],
                                  filled_rows: usize| {
                if !hor_cov.is_empty() {
                    return;
                }
                hor_cov.resize(band_total_rows * width, 0.0);
                for r in 0..filled_rows {
                    if let Some((margin, full_cov)) = row_uniform_cov[r] {
                        if margin > 0 {
                            let dst = &mut hor_cov[r * width..(r + 1) * width];
                            dst[margin..width - margin].fill(full_cov);
                            let edges = &edge_cov[r];
                            dst[..margin].copy_from_slice(&edges[..margin]);
                            dst[width - margin..].copy_from_slice(&edges[margin..2 * margin]);
                        }
                    }
                }
            };

            for (offset, filtered_sum) in hor_sum.chunks_exact_mut(width).enumerate() {
                let row = base + offset;
                let source = &values[row * width..(row + 1) * width];
                let latitude = projection.north - (row as f64 + 0.5) * latitude_step;
                let kernel = weights(longitude_step * latitude.to_radians().cos(), width);
                let kslice = kernel.as_slice();
                let radius = kslice.len() / 2;

                let all_finite = source.iter().all(|v| v.is_finite());
                pad_val.clear();
                pad_val.resize(radius, 0.0);
                if all_finite {
                    pad_val.extend(source.iter().map(|&v| v - REFERENCE_HPA));
                    if wraps {
                        pad_val.copy_within(width..width + radius, 0);
                        pad_val.extend_from_within(radius..2 * radius);
                    } else {
                        pad_val.resize(width + 2 * radius, 0.0);
                    }
                    accumulate_taps_1d(filtered_sum, &pad_val, kslice);
                    let full_cov = kslice.iter().fold(0.0, |acc, &w| acc + w);
                    if wraps || radius == 0 {
                        row_uniform_cov[offset] = Some((0, full_cov));
                    } else {
                        let border = radius.min(width);
                        // Compute exact tap-order coverage on the edge columns only;
                        // interior columns `border..width - border` all equal `full_cov`.
                        if border * 2 < width {
                            if edge_cov.is_empty() {
                                edge_cov.resize(band_total_rows, [0.0; 2 * MAX_KERNEL_RADIUS]);
                            }
                            let edges = &mut edge_cov[offset];
                            for (col, edge) in edges[..border].iter_mut().enumerate() {
                                let mut cov = 0.0;
                                for (tap, &w) in kslice.iter().enumerate() {
                                    let idx = col + tap;
                                    let valid = if idx >= radius && idx < radius + width {
                                        1.0
                                    } else {
                                        0.0
                                    };
                                    cov += valid * w;
                                }
                                *edge = cov;
                            }
                            for i in 0..border {
                                let col = width - border + i;
                                let mut cov = 0.0;
                                for (tap, &w) in kslice.iter().enumerate() {
                                    let idx = col + tap;
                                    let valid = if idx >= radius && idx < radius + width {
                                        1.0
                                    } else {
                                        0.0
                                    };
                                    cov += valid * w;
                                }
                                edges[border + i] = cov;
                            }
                            if !hor_cov.is_empty() {
                                let filtered_cov =
                                    &mut hor_cov[offset * width..(offset + 1) * width];
                                filtered_cov[border..width - border].fill(full_cov);
                                filtered_cov[..border].copy_from_slice(&edges[..border]);
                                filtered_cov[width - border..]
                                    .copy_from_slice(&edges[border..2 * border]);
                            }
                            row_uniform_cov[offset] = Some((border, full_cov));
                        } else {
                            ensure_hor_cov(&mut hor_cov, &row_uniform_cov, &edge_cov, offset);
                            let filtered_cov = &mut hor_cov[offset * width..(offset + 1) * width];
                            for (col, dst) in filtered_cov.iter_mut().enumerate() {
                                let mut cov = 0.0;
                                for (tap, &w) in kslice.iter().enumerate() {
                                    let idx = col + tap;
                                    let valid = if idx >= radius && idx < radius + width {
                                        1.0
                                    } else {
                                        0.0
                                    };
                                    cov += valid * w;
                                }
                                *dst = cov;
                            }
                        }
                    }
                } else {
                    ensure_hor_cov(&mut hor_cov, &row_uniform_cov, &edge_cov, offset);
                    pad_cov.clear();
                    pad_cov.resize(radius, 0.0);
                    for &v in source {
                        if v.is_finite() {
                            pad_val.push(v - REFERENCE_HPA);
                            pad_cov.push(1.0);
                        } else {
                            pad_val.push(0.0);
                            pad_cov.push(0.0);
                        }
                    }
                    if wraps {
                        pad_val.copy_within(width..width + radius, 0);
                        pad_val.extend_from_within(radius..2 * radius);
                        pad_cov.copy_within(width..width + radius, 0);
                        pad_cov.extend_from_within(radius..2 * radius);
                    } else {
                        pad_val.resize(width + 2 * radius, 0.0);
                        pad_cov.resize(width + 2 * radius, 0.0);
                    }
                    let filtered_cov = &mut hor_cov[offset * width..(offset + 1) * width];
                    accumulate_taps_1d(filtered_sum, &pad_val, kslice);
                    accumulate_taps_1d(filtered_cov, &pad_cov, kslice);
                }
            }

            let mut tot_sum = vec![0.0; width];
            let mut tot_cov: Vec<f64> = Vec::new();
            for (offset, filtered) in output.chunks_exact_mut(width).enumerate() {
                let row = first + offset;
                tot_sum.fill(0.0);
                let top = row.saturating_sub(vertical_radius);
                let bottom = (row + vertical_radius + 1).min(height);
                let first_weight = vertical_radius - (row - top);
                let rel_top = top - base;
                let rel_bottom = bottom - base;
                let row_count = rel_bottom - rel_top;
                let vw = &vertical_weights[first_weight..first_weight + row_count];

                accumulate_vertical_rows(
                    &mut tot_sum,
                    &hor_sum[rel_top * width..rel_bottom * width],
                    width,
                    vw,
                );

                let max_margin = row_uniform_cov[rel_top..rel_bottom]
                    .iter()
                    .try_fold(0usize, |acc, opt| opt.map(|(m, _)| acc.max(m)));

                if let Some(margin) = max_margin {
                    // Every row in `rel_top..rel_bottom` (including `row`) is all-finite.
                    let mut scalar_cov = 0.0;
                    for (opt, &weight) in row_uniform_cov[rel_top..rel_bottom].iter().zip(vw) {
                        scalar_cov += opt.expect("checked Some").1 * weight;
                    }
                    if margin == 0 {
                        for (cell, &sum) in filtered.iter_mut().zip(&tot_sum) {
                            *cell = f64::from((REFERENCE_HPA + sum / scalar_cov) as f32);
                        }
                    } else {
                        // Interior columns share `scalar_cov`; compute exact vertical coverage
                        // only on the `margin` left/right border columns.
                        let right_start = width - margin;
                        for (cell, &sum) in filtered[margin..right_start]
                            .iter_mut()
                            .zip(&tot_sum[margin..right_start])
                        {
                            *cell = f64::from((REFERENCE_HPA + sum / scalar_cov) as f32);
                        }
                        for col in 0..margin {
                            let mut cov = 0.0;
                            for (r_rel, &weight) in (rel_top..rel_bottom).zip(vw) {
                                let (r_margin, r_full) =
                                    row_uniform_cov[r_rel].expect("checked Some");
                                let row_cov = if col < r_margin {
                                    edge_cov[r_rel][col]
                                } else {
                                    r_full
                                };
                                cov += row_cov * weight;
                            }
                            filtered[col] = f64::from((REFERENCE_HPA + tot_sum[col] / cov) as f32);
                        }
                        for col in right_start..width {
                            let mut cov = 0.0;
                            for (r_rel, &weight) in (rel_top..rel_bottom).zip(vw) {
                                let (r_margin, r_full) =
                                    row_uniform_cov[r_rel].expect("checked Some");
                                let r_right_start = width - r_margin;
                                let row_cov = if col >= r_right_start {
                                    edge_cov[r_rel][r_margin + (col - r_right_start)]
                                } else {
                                    r_full
                                };
                                cov += row_cov * weight;
                            }
                            filtered[col] = f64::from((REFERENCE_HPA + tot_sum[col] / cov) as f32);
                        }
                    }
                } else {
                    let source = &values[row * width..(row + 1) * width];
                    if tot_cov.is_empty() {
                        tot_cov.resize(width, 0.0);
                    } else {
                        tot_cov.fill(0.0);
                    }
                    for (r_rel, &weight) in (rel_top..rel_bottom).zip(vw) {
                        if let Some((0, ucov)) = row_uniform_cov[r_rel] {
                            accumulate_uniform(&mut tot_cov, ucov, weight);
                        } else {
                            let cov_row = &hor_cov[r_rel * width..(r_rel + 1) * width];
                            accumulate_slice(&mut tot_cov, cov_row, weight);
                        }
                    }
                    for (((cell, &raw), &sum), &coverage) in
                        filtered.iter_mut().zip(source).zip(&tot_sum).zip(&tot_cov)
                    {
                        *cell = if raw.is_finite() {
                            f64::from((REFERENCE_HPA + sum / coverage) as f32)
                        } else {
                            f64::NAN
                        };
                    }
                }
            }
        });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_regional_edges_and_wraps_global_longitude_without_filling_masked_samples() {
        let (height, width) = (3, 720);
        let mut source = vec![1000.0; height * width];
        source[width] = 1008.0;
        source[0] = f64::NAN;
        let global = Projection::new(height, width, (-180.0, 180.0, 75.0, 76.5)).unwrap();
        let regional = Projection::new(height, width, (-180.0, 179.0, 75.0, 76.5)).unwrap();
        let wrapped = smooth_grid(&source, height, width, &global);
        let clamped = smooth_grid(&source, height, width, &regional);
        assert!(wrapped[0].is_nan() && clamped[0].is_nan());
        assert!(wrapped[2 * width - 1] > 1000.0);
        assert_eq!(clamped[2 * width - 1], 1000.0);
        assert!(wrapped[width] < 1008.0);
        assert!(wrapped
            .iter()
            .filter(|v| v.is_finite())
            .all(|v| (1000.0..=1008.0).contains(v)));
    }

    #[test]
    fn pressure_crosses_band_boundaries_with_the_same_coverage() {
        let (height, width) = (131, 1);
        let projection = Projection::new(height, width, (-1., 1., 31., 34.)).unwrap();
        let mut field = vec![1000.0; height];
        for row in [32, 64, 96] {
            field[row] = 1017.;
            field[row + 1] = f64::NAN;
        }
        let filtered = smooth_grid(&field, height, width, &projection);
        assert!(filtered[63] > 1000.);
        for row in 52..=76 {
            assert_eq!(filtered[row].to_bits(), filtered[row - 32].to_bits());
            assert_eq!(filtered[row].to_bits(), filtered[row + 32].to_bits());
        }
    }

    #[test]
    fn keeps_flat_pressure_at_its_exact_level() {
        let (height, width) = (11, 13);
        let projection = Projection::new(height, width, (-88.0, -87.5, 31.0, 31.5)).unwrap();
        let mut source = vec![1018.0; height * width];
        source[3 * width + 5] = f64::NAN;
        let filtered = smooth_grid(&source, height, width, &projection);
        for (before, after) in source.into_iter().zip(filtered) {
            assert!((before.is_nan() && after.is_nan()) || before == after);
        }
    }

    fn reference_weights(degrees_per_sample: f64, samples: usize) -> Vec<f64> {
        let sigma = (SIGMA_DEGREES / degrees_per_sample).min(MAX_SIGMA_SAMPLES);
        let radius = ((3.0 * sigma) as usize).min(samples - 1) as isize;
        let mut weights: Vec<_> = (-radius..=radius)
            .map(|offset| (-0.5 * (offset as f64 / sigma).powi(2)).exp())
            .collect();
        let sum: f64 = weights.iter().sum();
        weights.iter_mut().for_each(|weight| *weight /= sum);
        weights
    }

    fn reference_smooth_grid(
        values: &[f64],
        height: usize,
        width: usize,
        projection: &Projection,
    ) -> Vec<f64> {
        let latitude_step = projection.latitude_span / projection.height;
        let longitude_step = projection.longitude_span / projection.width;
        let wraps = projection.longitude_span == 360.0;
        let vertical_weights = reference_weights(latitude_step, height);
        let vertical_radius = vertical_weights.len() / 2;
        let mut result = vec![f64::NAN; values.len()];
        const BAND_ROWS: usize = 64;
        result
            .par_chunks_mut(width * BAND_ROWS.min(height))
            .enumerate()
            .for_each(|(band, output)| {
                let first = band * BAND_ROWS;
                let last = first + output.len() / width;
                let base = first.saturating_sub(vertical_radius);
                let limit = (last + vertical_radius).min(height);
                let mut horizontal = vec![(0.0, 0.0); (limit - base) * width];
                let mut padded = Vec::new();
                for (offset, filtered) in horizontal.chunks_exact_mut(width).enumerate() {
                    let row = base + offset;
                    let source = &values[row * width..(row + 1) * width];
                    let latitude = projection.north - (row as f64 + 0.5) * latitude_step;
                    let kslice =
                        reference_weights(longitude_step * latitude.to_radians().cos(), width);
                    let radius = kslice.len() / 2;
                    padded.clear();
                    padded.resize(radius, (0.0, 0.0));
                    padded.extend(source.iter().map(|&v| {
                        if v.is_finite() {
                            (v - REFERENCE_HPA, 1.0)
                        } else {
                            (0.0, 0.0)
                        }
                    }));
                    if wraps {
                        padded.copy_within(width..width + radius, 0);
                        padded.extend_from_within(radius..2 * radius);
                    } else {
                        padded.resize(width + 2 * radius, (0.0, 0.0));
                    }
                    for (tap, &weight) in kslice.iter().enumerate() {
                        for ((sum, cov), &(v, valid)) in filtered.iter_mut().zip(&padded[tap..]) {
                            *sum += v * weight;
                            *cov += valid * weight;
                        }
                    }
                }
                let mut totals = vec![(0.0, 0.0); width];
                for (offset, filtered) in output.chunks_exact_mut(width).enumerate() {
                    let row = first + offset;
                    let source = &values[row * width..(row + 1) * width];
                    totals.fill((0.0, 0.0));
                    let top = row.saturating_sub(vertical_radius);
                    let bottom = (row + vertical_radius + 1).min(height);
                    let first_weight = vertical_radius - (row - top);
                    for (samples, &weight) in horizontal
                        [(top - base) * width..(bottom - base) * width]
                        .chunks_exact(width)
                        .zip(&vertical_weights[first_weight..])
                    {
                        for ((sum, cov), &(v, valid)) in totals.iter_mut().zip(samples) {
                            *sum += v * weight;
                            *cov += valid * weight;
                        }
                    }
                    for ((cell, &raw), &(sum, coverage)) in
                        filtered.iter_mut().zip(source).zip(totals.iter())
                    {
                        if raw.is_finite() {
                            *cell = f64::from((REFERENCE_HPA + sum / coverage) as f32);
                        }
                    }
                }
            });
        result
    }

    #[test]
    fn soa_smooth_grid_matches_reference_bit_for_bit_for_global_regional_and_masked_fields() {
        // Verify that the (-120, -70, 20, 55) regional fixture puts unequal horizontal
        // margins (2 and 1) inside the same radius-1 vertical window around row 44.
        let unequal_proj = Projection::new(140, 240, (-120.0, -70.0, 20.0, 55.0)).unwrap();
        let unequal_lat_step = unequal_proj.latitude_span / unequal_proj.height;
        let unequal_lon_step = unequal_proj.longitude_span / unequal_proj.width;
        assert_eq!(reference_weights(unequal_lat_step, 140).len() / 2, 1);
        let row_radius = |row: usize| {
            let lat = unequal_proj.north - (row as f64 + 0.5) * unequal_lat_step;
            reference_weights(unequal_lon_step * lat.to_radians().cos(), 240).len() / 2
        };
        assert_eq!(row_radius(43), 2);
        assert_eq!(row_radius(44), 1);

        for (h, w, bounds, with_nans) in [
            (140usize, 240usize, (-180.0, 180.0, -90.0, 90.0), false),
            (140, 240, (-180.0, 180.0, -90.0, 90.0), true),
            (140, 240, (-130.0, -60.0, 20.0, 55.0), false),
            (140, 240, (-130.0, -60.0, 20.0, 55.0), true),
            // Regional grid whose rows cross a horizontal radius boundary (`r_margin` 2 -> 1)
            // inside the same vertical window so `0..margin` and `right_start..width` mix
            // packed edge coverage and uniform coverage.
            (140, 240, (-120.0, -70.0, 20.0, 55.0), false),
            (140, 240, (-120.0, -70.0, 20.0, 55.0), true),
            // Regional grid whose rows cross `r_margin` 1 -> 0 inside the same vertical window.
            (140, 140, (-120.0, -60.0, 20.0, 60.0), false),
            (140, 140, (-120.0, -60.0, 20.0, 60.0), true),
            // Narrow high-latitude regional grid where `border * 2 >= width`
            (32, 8, (-10.0, -9.5, 70.0, 80.0), false),
            (32, 8, (-10.0, -9.5, 70.0, 80.0), true),
            // Coarse grid where `radius == 0` (`border == 0`)
            (20, 24, (-120.0, -60.0, 20.0, 60.0), false),
            (20, 24, (-120.0, -60.0, 20.0, 60.0), true),
        ] {
            let proj = Projection::new(h, w, bounds).unwrap();
            let mut field: Vec<f64> = (0..h * w)
                .map(|i| {
                    let r = i / w;
                    let c = i % w;
                    1012.0 + 12.0 * (r as f64 * 0.07).sin() * (c as f64 * 0.05).cos()
                })
                .collect();
            if with_nans {
                // Place NaNs mid-band so earlier all-finite rows trigger `ensure_hor_cov` backfill.
                for r in (5..h).step_by(29) {
                    field[r * w + (r * 7) % w] = f64::NAN;
                }
            }
            let got = smooth_grid(&field, h, w, &proj);
            let want = reference_smooth_grid(&field, h, w, &proj);
            assert_eq!(got.len(), want.len());
            for (i, (g, w_val)) in got.iter().zip(&want).enumerate() {
                assert_eq!(
                    g.is_nan(),
                    w_val.is_nan(),
                    "nan mismatch at {i} ({h}x{w}) bounds={bounds:?} with_nans={with_nans}"
                );
                if !g.is_nan() {
                    assert_eq!(
                        g.to_bits(),
                        w_val.to_bits(),
                        "bit mismatch at {i} ({h}x{w}) bounds={bounds:?} with_nans={with_nans}"
                    );
                }
            }
        }
    }
}
