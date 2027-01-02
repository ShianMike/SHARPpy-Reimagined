use super::*;

fn palette(stepped: bool) -> Palette {
    Palette::new(
        vec![
            (0.0, "#000000".into()),
            (1.0, "#808080".into()),
            (2.0, "#ffffff".into()),
        ],
        stepped,
        None,
        None,
    )
    .unwrap()
}

#[test]
fn band_boundaries_overflow_colors_and_transparency_preserve_source_classes() {
    let palette = palette(true);
    let values = Buffer::Double(vec![
        -1.0,
        0.0,
        0.9999,
        1.0,
        1.9999,
        2.0,
        3.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ]);
    let pixels = palette.colorize(&values, 10, 1024).unwrap();
    let pixel = |index: usize| &pixels[4 * index..4 * index + 4];
    assert_eq!(pixel(0), [0, 0, 0, 0]);
    assert_eq!(pixel(1), [0, 0, 0, 255]);
    assert_eq!(pixel(2), [0, 0, 0, 255]);
    assert_eq!(pixel(3), [128, 128, 128, 255]);
    assert_eq!(pixel(4), [128, 128, 128, 255]);
    assert_eq!(pixel(5), [255, 255, 255, 255]);
    assert_eq!(pixel(6), [255, 255, 255, 255]);
    assert_eq!(pixel(7), [255, 255, 255, 0]);
    assert_eq!(pixel(8), [255, 255, 255, 0]);
    assert_eq!(pixel(9), [0, 0, 0, 0]);
}

#[test]
fn continuous_color_preserves_transparent_rgb_and_broadcast_pixels() {
    let palette = Palette::new(
        vec![(0., "#123456".into()), (1., "#abcdef".into())],
        false,
        Some(0.25),
        Some(0.75),
    )
    .unwrap();
    let values = Buffer::Double(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0]);
    let pixels = palette.colorize(&values, 4, 3).unwrap();
    let low = [0x12, 0x34, 0x56, 0];
    let high = [0xab, 0xcd, 0xef, 0];
    assert_eq!(pixels, [low, high, low, high].concat());
    let mid = palette.lut(3).unwrap();
    assert_eq!(
        palette
            .colorize(&Buffer::Single(vec![0.5]), 4097, 3)
            .unwrap(),
        mid[4..8].repeat(4097)
    );
}

#[test]
fn continuous_tables_interpolate_channels_and_preserve_exact_endpoints() {
    let palette = palette(false);
    assert_eq!(
        palette.lut(5).unwrap(),
        [
            0, 0, 0, 255, 64, 64, 64, 255, 128, 128, 128, 255, 191, 191, 191, 255, 255, 255, 255,
            255
        ]
    );
    let values = Buffer::Single(vec![0.0, 0.5, 1.0, 1.5, 2.0]);
    assert_eq!(
        palette.colorize(&values, 5, 5).unwrap(),
        palette.lut(5).unwrap()
    );
    assert!(palette.lut(1).is_err());
    assert!(palette.lut(65537).is_err());
}

#[test]
fn floors_and_ceilings_are_inclusive_and_follow_float32_comparison_precision() {
    let mut palette = palette(true);
    palette.floor = Some(0.1);
    palette.ceiling = Some(1.8);
    let values = Buffer::Single(vec![0.09, 0.1, 1.8, 1.9]);
    let pixels = palette.colorize(&values, 4, 1024).unwrap();
    assert_eq!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect::<Vec<_>>(),
        [0, 255, 255, 0]
    );
    palette.floor = Some(0.1 + 1e-12);
    let pixels = palette.colorize(&values, 4, 1024).unwrap();
    assert_eq!(pixels[7], 255);
}

#[test]
fn contour_crossings_need_two_finite_neighbors_and_expand_once_when_thick() {
    let values = Buffer::Single(vec![0.0, 0.0, 2.0, 0.0, f32::NAN, 2.0]);
    let mut thin = vec![42; 24];
    draw_contours(&mut thin, &values, 2, 3, 1.0, [1, 2, 3], 1.2);
    assert_eq!(&thin[4..8], &[1, 2, 3, 255]);
    assert!(thin[..4].iter().all(|v| *v == 42));
    assert!(thin[12..].iter().all(|v| *v == 42));
    let mut thick = vec![42; 24];
    draw_contours(&mut thick, &values, 2, 3, 1.0, [1, 2, 3], 2.0);
    for index in [1, 2, 4] {
        assert_eq!(&thick[index * 4..index * 4 + 4], &[1, 2, 3, 255]);
    }
    assert!(thick[20..].iter().all(|v| *v == 42));
}

#[test]
fn contour_bins_use_the_field_precision_before_flooring() {
    // 0.7f32 / 0.1f32 rounds to 7, but widening the same sample before dividing gives < 7.
    let values = [0.7_f32, 0.75];
    let mut single = [0; 8];
    let mut double = [0; 8];
    draw_contours_view(
        &mut single,
        BufferView::Single(&values),
        1,
        2,
        0.1,
        [1, 2, 3],
        1.0,
    );
    draw_contours_view(
        &mut double,
        BufferView::Double(&values.map(f64::from)),
        1,
        2,
        0.1,
        [1, 2, 3],
        1.0,
    );
    assert_eq!(single, [0; 8]);
    assert_eq!(double, [1, 2, 3, 255, 0, 0, 0, 0]);
}

#[test]
fn thick_contours_cross_row_bands_once_without_wrapping_or_filling_diagonals() {
    let mut cells = vec![0.0; 3 * 65];
    cells[31 * 3 + 2] = 4.0;
    // Isolate a crossing on the right edge, just above a band boundary.
    cells[30 * 3 + 2] = f64::NAN;
    cells[31 * 3 + 1] = f64::NAN;
    let field = Buffer::Double(cells);
    for (thickness, expected) in [(1.0, vec![95]), (2.0, vec![95, 98])] {
        let mut rgba = vec![33; 4 * 3 * 65];
        draw_contours(&mut rgba, &field, 65, 3, 4., [1, 2, 3], thickness);
        let marked: Vec<_> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, &pixel)| (pixel == [1, 2, 3, 255]).then_some(i))
            .collect();
        assert_eq!(marked, expected);
    }
}

#[test]
fn empty_rasters_and_invalid_palette_inputs_are_handled_at_the_boundary() {
    let palette = palette(true);
    assert!(palette
        .colorize(&Buffer::Single(Vec::new()), 0, 1024)
        .unwrap()
        .is_empty());
    draw_contours(
        &mut [],
        &Buffer::Double(Vec::new()),
        0,
        0,
        1.0,
        [0, 0, 0],
        1.2,
    );
    assert!(Palette::new(vec![], true, None, None).is_err());
    assert!(Palette::new(
        vec![(1.0, "#000000".into()), (0.0, "#ffffff".into())],
        false,
        None,
        None
    )
    .is_err());
    assert!(rgb("#ffGG00").is_err());
    assert!(rgb("#fff").is_err());
}

#[test]
fn optimized_lut_colorize_and_contours_match_reference_bit_for_bit() {
    let stops: Vec<(f64, String)> = vec![
        (-20.0, "#102040".into()),
        (0.0, "#2080c0".into()),
        (10.0, "#40c060".into()),
        (25.0, "#f0d020".into()),
        (40.0, "#e04010".into()),
        (60.0, "#901080".into()),
    ];
    let ref_lut = |stops: &[(f64, [u8; 3])], stepped: bool, size: usize| -> Vec<u8> {
        let low = stops[0].0;
        let high = stops[stops.len() - 1].0;
        let step = (high - low) / (size - 1) as f64;
        let mut out = Vec::with_capacity(size * 4);
        for index in 0..size {
            let value = if index == size - 1 {
                high
            } else if step == 0.0 {
                index as f64 / (size - 1) as f64 * (high - low) + low
            } else {
                index as f64 * step + low
            };
            let c = if stepped {
                let idx = if value.is_nan() {
                    stops.len() - 1
                } else {
                    stops
                        .partition_point(|(e, _)| *e <= value)
                        .saturating_sub(1)
                };
                stops[idx].1
            } else {
                let hi = stops.partition_point(|(e, _)| *e <= value);
                if hi == 0 {
                    stops[0].1
                } else if hi == stops.len() {
                    stops[hi - 1].1
                } else {
                    let (a, first) = stops[hi - 1];
                    let (b, last) = stops[hi];
                    std::array::from_fn(|ch| {
                        let slope = (f64::from(last[ch]) - f64::from(first[ch])) / (b - a);
                        (slope * (value - a) + f64::from(first[ch])).clamp(0.0, 255.0) as u8
                    })
                }
            };
            out.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
        out
    };
    let parsed_stops: Vec<(f64, [u8; 3])> =
        stops.iter().map(|(v, s)| (*v, rgb(s).unwrap())).collect();
    for stepped in [false, true] {
        let pal = Palette::new(stops.clone(), stepped, Some(-5.0), Some(50.0)).unwrap();
        for size in [2, 256, 1024, 65536] {
            assert_eq!(
                pal.lut(size).unwrap(),
                ref_lut(&parsed_stops, stepped, size)
            );
        }
        // Extreme finite bounds overflow `high - low` to infinity, making sample 0 `0.0 * inf + low = NaN`.
        let extreme_stops: Vec<(f64, String)> = vec![
            (-f64::MAX, "#123456".into()),
            (0.0, "#654321".into()),
            (f64::MAX, "#abcdef".into()),
        ];
        let parsed_extreme: Vec<(f64, [u8; 3])> = extreme_stops
            .iter()
            .map(|(v, s)| (*v, rgb(s).unwrap()))
            .collect();
        let extreme_pal = Palette::new(extreme_stops, stepped, None, None).unwrap();
        for size in [2, 3, 256] {
            let table = extreme_pal.lut(size).unwrap();
            assert_eq!(table, ref_lut(&parsed_extreme, stepped, size));
            if stepped {
                assert_eq!(&table[..4], &[0xab, 0xcd, 0xef, 255]);
            } else {
                assert_eq!(&table[..4], &[0x12, 0x34, 0x56, 255]);
            }
        }
        if !stepped {
            let pixels = extreme_pal
                .colorize(&Buffer::Double(vec![f64::NAN, 0.0, f64::MAX]), 3, 2)
                .unwrap();
            assert_eq!(
                pixels,
                [
                    0x12, 0x34, 0x56, 0, // NaN keeps slot 0's first-stop RGB with alpha 0
                    0x12, 0x34, 0x56, 255, // finite sample with infinite span uses LUT slot 0
                    0x12, 0x34, 0x56,
                    255, // inf / inf -> NaN -> LUT slot 0 (first-stop RGB, not black)
                ]
            );
        }
    }

    // Verify draw_contours on multi-band f32 & f64 grids with NaNs, 0.0, sign crossings, thin & thick,
    // and positive f64 intervals below f32 subnormal precision that narrow to 0.0_f32 and hit the fallback.
    let (h, w) = (80, 96);
    let data_f32: Vec<f32> = (0..h * w)
        .map(|i| {
            if i % 41 == 0 {
                f32::NAN
            } else if i % 53 == 0 {
                0.0
            } else if i % 67 == 0 {
                -12.5
            } else {
                18.0 * ((i / w) as f32 * 0.08).sin() * ((i % w) as f32 * 0.07).cos()
            }
        })
        .collect();
    let data_f64: Vec<f64> = data_f32.iter().map(|&v| f64::from(v)).collect();
    let ref_contours = |buf: &Buffer, interval: f64, thickness: f64| -> Vec<u8> {
        let mut rgba = vec![17u8; h * w * 4];
        let level = |index: usize| {
            let value = buf.value(index);
            if !value.is_finite() {
                None
            } else if buf.single() {
                Some(f64::from((value as f32 / interval as f32).floor()))
            } else {
                Some((value / interval).floor())
            }
        };
        let thick = thickness >= 2.0;
        let ink = [10, 20, 30, 255];
        let pixels = rgba.as_chunks_mut::<4>().0;
        for y in 0..h {
            for x in 0..w {
                let cur = level(y * w + x);
                let right = if x + 1 < w {
                    level(y * w + x + 1)
                } else {
                    None
                };
                let down = if y + 1 < h {
                    level((y + 1) * w + x)
                } else {
                    None
                };
                if cur
                    .is_some_and(|v| right.is_some_and(|r| r != v) || down.is_some_and(|d| d != v))
                {
                    pixels[y * w + x] = ink;
                    if thick && x + 1 < w {
                        pixels[y * w + x + 1] = ink;
                    }
                    if thick && y + 1 < h {
                        pixels[(y + 1) * w + x] = ink;
                    }
                }
            }
        }
        rgba
    };
    for buf in [Buffer::Single(data_f32), Buffer::Double(data_f64)] {
        for thickness in [1.2, 2.0] {
            for interval in [4.0, 1e-45, 1e-46, 1e-100] {
                let mut got = vec![17u8; h * w * 4];
                draw_contours(&mut got, &buf, h, w, interval, [10, 20, 30], thickness);
                let want = ref_contours(&buf, interval, thickness);
                assert!(
                    want.as_chunks::<4>().0.contains(&[10, 20, 30, 255]),
                    "expected reference contours for single={} interval={interval:e}",
                    buf.single(),
                );
                assert_eq!(got, want);
            }
        }
    }
}
