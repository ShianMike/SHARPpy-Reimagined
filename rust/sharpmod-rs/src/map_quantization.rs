//! Browser numeric field encoding with the existing uint16 missing-cell sentinel.

#[cfg(test)]
use crate::numeric_grid::Buffer;
use crate::numeric_grid::BufferView;
use rayon::prelude::*;

#[cfg(test)]
pub(crate) fn quantize(values: &Buffer, count: usize) -> (Vec<u8>, f64, f64, f64) {
    quantize_view(values.as_view(), count)
}

#[inline]
fn encode_cell(value: f64, low: f64, scale: f64) -> [u8; 2] {
    let cell = if !value.is_finite() {
        u16::MAX
    } else {
        let rounded = ((value - low) / scale).round_ties_even();
        // NumPy's float-to-uint16 assignment maps invalid arithmetic to zero.
        if rounded.is_finite() {
            (rounded as u64 & 65535) as u16
        } else {
            0
        }
    };
    cell.to_le_bytes()
}

pub(crate) fn quantize_view(values: BufferView<'_>, count: usize) -> (Vec<u8>, f64, f64, f64) {
    if count == 0 {
        return (Vec::new(), 1.0, 0.0, 0.0);
    }
    if values.len() == 1 {
        let value = values.value(0);
        return if value.is_finite() {
            (vec![0; count * 2], 1.0, value, value)
        } else {
            (vec![255; count * 2], 1.0, 0.0, 0.0)
        };
    }

    const LIMIT_CHUNK: usize = 16384;
    const QUANT_CHUNK: usize = 4096;

    let limits = match values {
        BufferView::Single(slice) => slice[..count]
            .par_chunks(LIMIT_CHUNK)
            .filter_map(|chunk| {
                let mut acc: Option<(f32, f32)> = None;
                for &v in chunk {
                    if v.is_finite() {
                        acc = Some(match acc {
                            Some((low, high)) => (v.min(low), v.max(high)),
                            None => (v, v),
                        });
                    }
                }
                acc.map(|(low, high)| (f64::from(low), f64::from(high)))
            })
            .reduce_with(|(low, high), (next_low, next_high)| {
                (next_low.min(low), next_high.max(high))
            }),
        BufferView::Double(slice) => slice[..count]
            .par_chunks(LIMIT_CHUNK)
            .filter_map(|chunk| {
                let mut acc: Option<(f64, f64)> = None;
                for &v in chunk {
                    if v.is_finite() {
                        acc = Some(match acc {
                            Some((low, high)) => (v.min(low), v.max(high)),
                            None => (v, v),
                        });
                    }
                }
                acc
            })
            .reduce_with(|(low, high), (next_low, next_high)| {
                (next_low.min(low), next_high.max(high))
            }),
    };
    let Some((low, high)) = limits else {
        return (vec![255; count * 2], 1.0, 0.0, 0.0);
    };
    let scale = if high > low {
        (high - low) / 65534.0
    } else {
        1.0
    };
    let mut bytes = vec![0; count * 2];
    let dst_cells = bytes.as_chunks_mut::<2>().0;
    if high == low {
        match values {
            BufferView::Single(slice) => {
                dst_cells
                    .par_chunks_mut(QUANT_CHUNK)
                    .zip(slice[..count].par_chunks(QUANT_CHUNK))
                    .for_each(|(dst_chunk, src_chunk)| {
                        for (dst, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                            if !v.is_finite() {
                                *dst = [255, 255];
                            }
                        }
                    });
            }
            BufferView::Double(slice) => {
                dst_cells
                    .par_chunks_mut(QUANT_CHUNK)
                    .zip(slice[..count].par_chunks(QUANT_CHUNK))
                    .for_each(|(dst_chunk, src_chunk)| {
                        for (dst, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                            if !v.is_finite() {
                                *dst = [255, 255];
                            }
                        }
                    });
            }
        }
        return (bytes, scale, low, high);
    }

    match values {
        BufferView::Single(slice) => {
            dst_cells
                .par_chunks_mut(QUANT_CHUNK)
                .zip(slice[..count].par_chunks(QUANT_CHUNK))
                .for_each(|(dst_chunk, src_chunk)| {
                    for (dst, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                        *dst = encode_cell(f64::from(v), low, scale);
                    }
                });
        }
        BufferView::Double(slice) => {
            dst_cells
                .par_chunks_mut(QUANT_CHUNK)
                .zip(slice[..count].par_chunks(QUANT_CHUNK))
                .for_each(|(dst_chunk, src_chunk)| {
                    for (dst, &v) in dst_chunk.iter_mut().zip(src_chunk) {
                        *dst = encode_cell(v, low, scale);
                    }
                });
        }
    }
    (bytes, scale, low, high)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cells_keep_little_endian_range_missing_values_and_constant_fields() {
        let values = Buffer::Single(vec![-10.0, 30.0, 70.0, f32::NAN, f32::INFINITY]);
        let (bytes, scale, low, high) = quantize(&values, 5);
        assert_eq!(bytes, [0, 0, 255, 127, 254, 255, 255, 255, 255, 255]);
        assert_eq!((scale, low, high), (80.0 / 65534.0, -10.0, 70.0));
        assert_eq!(
            quantize(&Buffer::Double(vec![42.0; 3]), 3),
            (vec![0; 6], 1.0, 42.0, 42.0)
        );
        assert_eq!(
            quantize(&Buffer::Double(vec![f64::NAN; 2]), 2),
            (vec![255; 4], 1.0, 0.0, 0.0)
        );
        assert_eq!(
            quantize(&Buffer::Single(Vec::new()), 0),
            (Vec::new(), 1.0, 0.0, 0.0)
        );
    }
    #[test]
    fn quantization_uses_even_ties_and_bounds_ordinary_reconstruction_error() {
        let values = Buffer::Double(vec![0.0, 0.5, 1.5, 2.5, 3.5, 65534.0]);
        let (bytes, scale, low, _) = quantize(&values, 6);
        let cells = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        assert_eq!(cells, [0, 0, 2, 2, 4, 65534]);
        for (i, cell) in cells.into_iter().enumerate() {
            assert!((f64::from(cell) * scale + low - values.value(i)).abs() <= scale / 2.0);
        }
    }
    #[test]
    fn limits_span_chunks_and_preserve_the_serial_zero_tie_order() {
        let n = 131_073;
        let mut samples = vec![f64::NAN; n];
        samples[0] = -10.0;
        samples[n / 2] = 30.0;
        samples[n - 1] = 70.0;
        let (bytes, scale, low, high) = quantize(&Buffer::Double(samples), n);
        assert_eq!((low, high, scale), (-10.0, 70.0, 80.0 / 65534.0));
        assert_eq!(&bytes[..4], &[0, 0, 255, 255]);
        assert_eq!(&bytes[n - 1..=n], &[255, 127]);
        assert_eq!(&bytes[2 * n - 2..], &[254, 255]);

        for sign in [0.0_f64, -0.0] {
            let mut zeros = vec![sign; n];
            zeros[n - 1] = -sign;
            let expected = zeros
                .iter()
                .fold((sign, sign), |(low, high), &v| (v.min(low), v.max(high)));
            let (_, _, low, high) = quantize(&Buffer::Double(zeros), n);
            assert_eq!(low.to_bits(), expected.0.to_bits());
            assert_eq!(high.to_bits(), expected.1.to_bits());
        }
    }

    #[test]
    fn single_precision_grid_reconstructs_within_half_step() {
        let values = Buffer::Single(vec![-5.0_f32, 12.345_67_f32, 48.123_45_f32, 56.191_692_f32]);
        let (bytes, scale, low, _) = quantize(&values, 4);
        let cells: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        for (i, cell) in cells.into_iter().enumerate() {
            assert!((f64::from(cell) * scale + low - values.value(i)).abs() <= scale / 2.0 + 1e-12);
        }
    }

    #[test]
    fn specialized_quantize_matches_reference_bit_for_bit_across_constant_scalar_and_masked() {
        let ref_quantize = |values: &Buffer, count: usize| -> (Vec<u8>, f64, f64, f64) {
            let limits = (0..count)
                .map(|index| values.value(index))
                .filter(|v| v.is_finite())
                .map(|v| (v, v))
                .reduce(|(low, high), (nl, nh)| (nl.min(low), nh.max(high)));
            let Some((low, high)) = limits else {
                return (vec![255; count * 2], 1.0, 0.0, 0.0);
            };
            let scale = if high > low {
                (high - low) / 65534.0
            } else {
                1.0
            };
            let mut bytes = vec![0; count * 2];
            for (i, slot) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                *slot = encode_cell(values.value(i), low, scale);
            }
            (bytes, scale, low, high)
        };

        let mixed_f32 = Buffer::Single(
            (0..20_000)
                .map(|i| match i % 17 {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    2 => f32::NEG_INFINITY,
                    _ => -50.0 + (i as f32) * 0.013,
                })
                .collect(),
        );
        let const_with_nan = Buffer::Double(
            (0..9_000)
                .map(|i| if i % 11 == 0 { f64::NAN } else { 1013.25 })
                .collect(),
        );
        let scalar_valid = Buffer::Single(vec![12.5]);
        let scalar_nan = Buffer::Double(vec![f64::NAN]);
        for (buf, count) in [
            (&mixed_f32, 20_000),
            (&const_with_nan, 9_000),
            (&scalar_valid, 5_000),
            (&scalar_nan, 5_000),
        ] {
            let got = quantize(buf, count);
            let want = ref_quantize(buf, count);
            assert_eq!(got.0, want.0);
            assert_eq!(got.1.to_bits(), want.1.to_bits());
            assert_eq!(got.2.to_bits(), want.2.to_bits());
            assert_eq!(got.3.to_bits(), want.3.to_bits());
        }
    }
}
