use super::*;

#[test]
fn neighboring_ranks_keep_fractional_edges_and_recover_after_gaps() {
    let level = 3.0_f64 * 0.1;
    let row = [level.next_down(), level, level.next_up(), level.next_down()];
    let mut field = row.repeat(7);
    field[8..12].fill(f64::NAN);
    field[16..20].fill(level);
    let actual = extract(&field, 7, 4, 0.1, 100).unwrap();
    // Rows separated by a fully missing row cannot share a crossing.
    let mut expected = extract(&field[..8], 2, 4, 0.1, 100).unwrap();
    expected.extend(
        extract(&field[12..], 4, 4, 0.1, 100)
            .unwrap()
            .into_iter()
            .map(|((a, b), (c, d))| ((a, b + 3.), (c, d + 3.))),
    );
    // The upper and lower edges of the last cell straddle the level by one ULP.
    assert!(actual.contains(&((2.5, 0.), (2.5, 1.))));
    let mut actual = actual;
    let key = |s: &Segment| [s.0 .0, s.0 .1, s.1 .0, s.1 .1].map(f64::to_bits);
    actual.sort_by_key(key);
    expected.sort_by_key(key);
    assert_eq!(actual, expected);
}

#[test]
fn interpolates_levels_and_preserves_saddle_pairing_order() {
    assert_eq!(
        extract(&[0., 2., 0., 2.], 2, 2, 1., 100).unwrap(),
        vec![((0.5, 0.), (0.5, 1.)), ((1., 0.), (1., 1.))]
    );
    assert_eq!(
        extract(&[0., 2., 2., 0.], 2, 2, 1., 100).unwrap(),
        vec![
            ((0.5, 0.), (1., 0.5)),
            ((0.5, 1.), (0., 0.5)),
            ((1., 0.), (1., 0.)),
            ((0., 1.), (0., 1.))
        ]
    );
}

#[test]
fn nonfinite_endpoints_flat_fields_and_invalid_intervals_do_not_add_crossings() {
    assert!(extract(&[f64::NAN; 4], 2, 2, 1., 100).unwrap().is_empty());
    assert!(extract(&[1.; 4], 2, 2, 1., 100).unwrap().is_empty());
    for interval in [0., -1., f64::NAN, f64::INFINITY] {
        assert!(extract(&[0., 2., 0., 2.], 2, 2, interval, 100)
            .unwrap()
            .is_empty());
    }
    assert_eq!(
        extract(&[f64::NAN, 0., 0., 2.], 2, 2, 1., 100).unwrap(),
        vec![((1., 0.5), (0.5, 1.)), ((1., 1.), (1., 1.))]
    );
    assert!(extract(&[1.], 1, 1, 1., 100).unwrap().is_empty());
}

#[test]
fn grid_scan_keeps_level_then_case_then_cell_order() {
    let values = [2., 4., 0., 2., 0., 4., -2., 4., 0.];
    assert_eq!(
        extract_display_levels(&values, 3, 3, 2., 100).unwrap(),
        [
            (0., ((1. / 3., 2.), (0., 1.5))),
            (2., ((1., 0.5), (0., 1.))),
            (2., ((1.5, 0.), (2., 0.5))),
            (2., ((1.5, 1.), (1., 0.5))),
            (2., ((0., 1.), (1., 1.5))),
            (2., ((2. / 3., 2.), (0., 1.))),
            (2., ((1.5, 1.), (2., 1.5))),
            (2., ((1.5, 2.), (1., 1.5))),
            (4., ((1., 0.), (1., 0.))),
            (4., ((1., 2.), (1., 2.))),
            (4., ((1., 0.), (2., 1.))),
            (4., ((2., 1.), (1., 0.))),
            (4., ((2., 1.), (2., 1.))),
            (4., ((1., 2.), (1., 2.))),
        ]
    );
}

#[test]
fn global_level_bounds_and_actual_crossings_are_distinct() {
    let level = 17.0_f64 * 0.1;
    let low = level.next_down();
    assert_eq!(low / 0.1, 17.0);
    // A separate lower sample includes the level in the original global range.
    let values = [low, level, 1.65, low, level, 1.65];
    assert_eq!(
        extract_display_levels(&values, 2, 3, 0.1, 100).unwrap(),
        [(level, ((1., 0.), (1., 1.))), (level, ((1., 0.), (1., 1.)))]
    );
}

#[test]
fn rejects_mismatched_shapes_and_dense_or_extreme_level_sets() {
    assert!(extract(&[1.], 2, 2, 1., 100).is_err());
    assert_eq!(
        extract(&[0., 2., 0., 2.], 2, 2, 1., 1).unwrap_err(),
        TOO_DENSE
    );
    assert_eq!(
        extract(&[0., 1., 0., 1.], 2, 2, 1e-20, 100_000).unwrap_err(),
        TOO_DENSE
    );
}

#[test]
fn projects_from_cell_centres_with_fixed_decimal_precision() {
    let mut segments = [((0.5, 0.), (0.5, 1.))];
    project(&mut segments, 2, 2, (-100., -96., 32., 36.)).unwrap();
    assert_eq!(segments, [((-98., 35.), (-98., 33.))]);
    assert!(project(&mut segments, 2, 2, (-181., -96., 32., 36.)).is_err());
}

#[test]
fn projection_fast_rounding_keeps_decimal_ties_and_signed_zero() {
    for step in [-18_000_000, -12_345_678, -1, 0, 1, 1_234_567, 17_999_999] {
        let tie = (f64::from(step) + 0.5) / 100_000.0;
        for coordinate in [tie.next_down(), tie, tie.next_up(), -0.0] {
            let expected = format!("{coordinate:.5}").parse::<f64>().unwrap();
            assert_eq!(round_coordinate(coordinate).to_bits(), expected.to_bits());
        }
    }
}

fn reference_extract_strict<T>(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    max_segments: usize,
    with_level: impl Fn(f64, Segment) -> T,
) -> Result<Vec<T>, String> {
    use std::collections::BTreeMap;
    if height.checked_mul(width) != Some(values.len()) {
        return Err("contour grid dimensions do not match its values".into());
    }
    if height < 2 || width < 2 || !interval.is_finite() || interval <= 0.0 {
        return Ok(Vec::new());
    }
    let Some((minimum, maximum)) = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| (v, v))
        .reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)))
    else {
        return Ok(Vec::new());
    };
    let first = (minimum / interval).floor() + 1.0;
    let last = (maximum / interval).floor();
    if !first.is_finite()
        || !last.is_finite()
        || first.abs() >= (1u64 << 53) as f64
        || last.abs() >= (1u64 << 53) as f64
        || last - first >= 100_000.0
    {
        return Err(TOO_DENSE.into());
    }
    let levels: Vec<_> = (first as i64..=last as i64)
        .map(|step| step as f64 * interval)
        .collect();
    if levels.is_empty() {
        return Ok(Vec::new());
    }
    let bracket = |value: f64| {
        if value.is_finite() {
            levels.partition_point(|&level| level <= value)
        } else {
            usize::MAX
        }
    };
    let mut rows = values.chunks_exact(width);
    let mut upper = rows.next().unwrap();
    let mut upper_ranks: Vec<_> = upper.iter().copied().map(bracket).collect();
    let mut lower_ranks = vec![0; width];
    let mut by_level = BTreeMap::<usize, [Vec<T>; 7]>::new();
    let limit = max_segments.min(100_000);
    let mut count = 0;
    for (row, lower) in rows.enumerate() {
        for ((rank, &above), &value) in lower_ranks.iter_mut().zip(&upper_ranks).zip(lower) {
            *rank = if above != usize::MAX
                && value.is_finite()
                && (above == 0 || levels[above - 1] <= value)
                && (above == levels.len() || value < levels[above])
            {
                above
            } else {
                bracket(value)
            };
        }
        for col in 0..width - 1 {
            let ranks = [
                upper_ranks[col],
                upper_ranks[col + 1],
                lower_ranks[col],
                lower_ranks[col + 1],
            ];
            if ranks[0] == ranks[1] && ranks[0] == ranks[2] && ranks[0] == ranks[3] {
                continue;
            }
            let mut first_rank = levels.len();
            let mut last_rank = 0;
            for rank in ranks.into_iter().filter(|&rank| rank != usize::MAX) {
                first_rank = first_rank.min(rank);
                last_rank = last_rank.max(rank);
            }
            if first_rank >= last_rank {
                continue;
            }
            let [a, b, c, d] = [upper[col], upper[col + 1], lower[col], lower[col + 1]];
            for (offset, &level) in levels[first_rank..last_rank].iter().enumerate() {
                let fractions = [
                    crossing(a, b, level),
                    crossing(b, d, level),
                    crossing(c, d, level),
                    crossing(a, c, level),
                ];
                let code = fractions
                    .iter()
                    .enumerate()
                    .fold(0u8, |code, (index, value)| {
                        code | (u8::from(value.is_finite()) << index)
                    });
                let (bucket, pairs): (usize, &[(usize, usize)]) = match code {
                    3 => (0, &[(0, 1)]),
                    5 => (1, &[(0, 2)]),
                    6 => (2, &[(1, 2)]),
                    9 => (3, &[(0, 3)]),
                    10 => (4, &[(1, 3)]),
                    12 => (5, &[(2, 3)]),
                    15 => (6, &[(0, 1), (2, 3)]),
                    _ => continue,
                };
                let (x, y) = (col as f64, row as f64);
                let points = [
                    (x + fractions[0], y),
                    (x + 1.0, y + fractions[1]),
                    (x + fractions[2], y + 1.0),
                    (x, y + fractions[3]),
                ];
                count += pairs.len();
                if count > limit {
                    return Err(TOO_DENSE.into());
                }
                let cases = by_level.entry(first_rank + offset).or_default();
                for &(start, end) in pairs {
                    cases[bucket].push(with_level(level, (points[start], points[end])));
                }
            }
        }
        upper = lower;
        std::mem::swap(&mut upper_ranks, &mut lower_ranks);
    }
    let mut output = Vec::with_capacity(count);
    output.extend(by_level.into_values().flatten().flatten());
    Ok(output)
}

fn synthetic_meteorological_field(height: usize, width: usize, with_nans: bool) -> Vec<f64> {
    let mut values = Vec::with_capacity(height * width);
    for r in 0..height {
        let fy = r as f64 / height as f64;
        for c in 0..width {
            if with_nans && (r % 97 == 13 && c % 113 == 19) {
                values.push(f64::NAN);
                continue;
            }
            let fx = c as f64 / width as f64;
            let mslp = 1012.0
                + 18.0
                    * (fx * std::f64::consts::TAU * 2.0).sin()
                    * (fy * std::f64::consts::PI).sin()
                - 14.0
                    * ((fx - 0.35).powi(2) + (fy - 0.45).powi(2))
                        .mul_add(-18.0, 0.0)
                        .exp()
                + 11.0
                    * ((fx - 0.72).powi(2) + (fy - 0.62).powi(2))
                        .mul_add(-22.0, 0.0)
                        .exp()
                + 2.5 * (fx * 19.0 + fy * 13.0).cos();
            values.push(mslp);
        }
    }
    values
}

fn reference_extract_display_at_stride(
    values: &[f64],
    height: usize,
    width: usize,
    interval: f64,
    limit: usize,
    stride: usize,
    all_finite: bool,
) -> Result<Vec<(f64, Segment)>, String> {
    let mut output = Vec::with_capacity(limit);
    let mut level_work = 0usize;
    for row in (0..height - 1).step_by(stride) {
        let next_row = row.saturating_add(stride).min(height - 1);
        for col in (0..width - 1).step_by(stride) {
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
            let [a, b, c, d] = [
                values[row * width + col],
                values[row * width + next_col],
                values[next_row * width + col],
                values[next_row * width + next_col],
            ];
            let minimum = a.min(b).min(c).min(d);
            let maximum = a.max(b).max(c).max(d);
            let first = (minimum / interval).floor() + 1.0;
            let last = (maximum / interval).floor();
            if !first.is_finite()
                || !last.is_finite()
                || first.abs() >= (1u64 << 53) as f64
                || last.abs() >= (1u64 << 53) as f64
                || last - first >= (limit - level_work) as f64
            {
                return Err(TOO_DENSE.into());
            }
            let mut step = first;
            while step <= last {
                let level = step * interval;
                level_work += 1;
                let fractions = [
                    crossing(a, b, level),
                    crossing(b, d, level),
                    crossing(c, d, level),
                    crossing(a, c, level),
                ];
                let code = fractions.iter().enumerate().fold(0u8, |code, (i, value)| {
                    code | (u8::from(value.is_finite()) << i)
                });
                let pairs: &[(usize, usize)] = match code {
                    3 => &[(0, 1)],
                    5 => &[(0, 2)],
                    6 => &[(1, 2)],
                    9 => &[(0, 3)],
                    10 => &[(1, 3)],
                    12 => &[(2, 3)],
                    15 => &[(0, 1), (2, 3)],
                    _ => &[],
                };
                let (x, y) = (col as f64, row as f64);
                let (dx, dy) = ((next_col - col) as f64, (next_row - row) as f64);
                let points = [
                    (x + fractions[0] * dx, y),
                    (next_col as f64, y + fractions[1] * dy),
                    (x + fractions[2] * dx, next_row as f64),
                    (x, y + fractions[3] * dy),
                ];
                for &(start, end) in pairs {
                    if output.len() == limit {
                        return Err(TOO_DENSE.into());
                    }
                    output.push((level, (points[start], points[end])));
                }
                step += 1.0;
            }
        }
    }
    Ok(output)
}

fn assert_labeled_segments_bit_exact(got: &[(f64, Segment)], want: &[(f64, Segment)]) {
    assert_eq!(got.len(), want.len());
    for (idx, (g, w_item)) in got.iter().zip(want).enumerate() {
        assert_eq!(g.0.to_bits(), w_item.0.to_bits(), "level mismatch at {idx}");
        assert_eq!(
            [g.1 .0 .0, g.1 .0 .1, g.1 .1 .0, g.1 .1 .1].map(f64::to_bits),
            [
                w_item.1 .0 .0,
                w_item.1 .0 .1,
                w_item.1 .1 .0,
                w_item.1 .1 .1
            ]
            .map(f64::to_bits),
            "segment mismatch at {idx}"
        );
    }
}

#[test]
fn parallel_strict_extraction_matches_reference_bit_for_bit_including_nans_and_sparse_levels() {
    for with_nans in [false, true] {
        let (h, w) = (180, 220);
        let field = synthetic_meteorological_field(h, w, with_nans);
        let got = extract_display_levels(&field, h, w, 4.0, 100_000).unwrap();
        let want = reference_extract_strict(&field, h, w, 4.0, 100_000, |l, s| (l, s)).unwrap();
        assert_labeled_segments_bit_exact(&got, &want);
    }

    // Sparse huge level span (> COUNTING_SCATTER_MAX_SPAN) exercises stable-sort assembly.
    let (h, w) = (96, 200);
    let mut sparse = vec![f64::NAN; h * w];
    sparse[0] = 0.0;
    sparse[1] = 3.0;
    sparse[w] = 0.0;
    sparse[w + 1] = 3.0;
    let br = (h - 2) * w + (w - 2);
    sparse[br] = 50_000.0;
    sparse[br + 1] = 50_003.0;
    sparse[br + w] = 50_000.0;
    sparse[br + w + 1] = 50_003.0;
    let got = extract(&sparse, h, w, 1.0, 100_000).unwrap();
    let want = reference_extract_strict(&sparse, h, w, 1.0, 100_000, |_, s| s).unwrap();
    assert_eq!(got, want);

    // Parallel strided fallback on a dense grid matches the serial stride-two reference
    // bit-for-bit in exact emission order across single-thread and multi-thread pools.
    let (dh, dw) = (512, 512);
    let single_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let multi_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    for with_nans in [false, true] {
        let dense_field = synthetic_meteorological_field(dh, dw, with_nans);
        assert_eq!(
            extract(&dense_field, dh, dw, 0.5, 100_000).unwrap_err(),
            TOO_DENSE
        );
        let want =
            reference_extract_display_at_stride(&dense_field, dh, dw, 0.5, 100_000, 2, !with_nans)
                .unwrap();
        assert!(!want.is_empty() && want.len() <= 100_000);
        let one_thread = single_pool
            .install(|| extract_display_levels(&dense_field, dh, dw, 0.5, 100_000))
            .unwrap();
        let four_threads = multi_pool
            .install(|| extract_display_levels(&dense_field, dh, dw, 0.5, 100_000))
            .unwrap();
        assert_labeled_segments_bit_exact(&one_thread, &want);
        assert_labeled_segments_bit_exact(&four_threads, &want);
    }
}

#[test]
fn strict_band_stops_immediately_on_cumulative_cap_and_peer_exceeded() {
    let limit = ATOMIC_FLUSH_STRIDE + 5;
    let levels = [1.0];

    // Exceeding `limit` after an earlier flush must abort at segment `limit + 1`
    // rather than scanning the remaining cells or trailing masked rows.
    let width = 120;
    let mut over_grid = vec![0.0; 4 * width];
    over_grid[width..2 * width].fill(1.5);
    over_grid[2 * width..3 * width].fill(f64::NAN);
    over_grid[3 * width..4 * width].fill(1.5);

    let global_count = AtomicUsize::new(0);
    let exceeded = AtomicBool::new(false);
    let emitted = AtomicUsize::new(0);
    let result = extract_band_strict(
        &over_grid,
        width,
        0,
        3,
        &levels,
        1,
        1.0,
        limit,
        &global_count,
        &exceeded,
        &|level, seg| {
            emitted.fetch_add(1, Ordering::Relaxed);
            (level, seg)
        },
    );
    assert!(result.is_err());
    assert!(exceeded.load(Ordering::Relaxed));
    assert_eq!(global_count.load(Ordering::Relaxed), limit + 1);
    assert_eq!(emitted.load(Ordering::Relaxed), limit);
    assert_eq!(
        extract(&over_grid, 4, width, 1.0, limit).unwrap_err(),
        TOO_DENSE
    );

    // A single-band scan whose cumulative total equals `limit` across multiple flushes
    // must still succeed and match the serial reference bit-for-bit.
    let mut exact_grid = vec![0.0; 2 * width];
    exact_grid[width..width + limit + 1].fill(1.5);
    exact_grid[width + limit + 1..2 * width].fill(f64::NAN);

    let exact_count = AtomicUsize::new(0);
    let exact_exceeded = AtomicBool::new(false);
    let exact_band = extract_band_strict(
        &exact_grid,
        width,
        0,
        1,
        &levels,
        1,
        1.0,
        limit,
        &exact_count,
        &exact_exceeded,
        &|level, seg| (level, seg),
    )
    .unwrap();
    assert_eq!(exact_band.len(), limit);
    assert!(!exact_exceeded.load(Ordering::Relaxed));
    assert_eq!(exact_count.load(Ordering::Relaxed), limit);

    let got_exact = extract_display_levels(&exact_grid, 2, width, 1.0, limit).unwrap();
    let want_exact =
        reference_extract_strict(&exact_grid, 2, width, 1.0, limit, |l, s| (l, s)).unwrap();
    assert_labeled_segments_bit_exact(&got_exact, &want_exact);

    let mut one_over = exact_grid;
    one_over[width + limit + 1] = 1.5;
    assert_eq!(
        extract(&one_over, 2, width, 1.0, limit).unwrap_err(),
        TOO_DENSE
    );

    // Once a peer band sets `exceeded`, another band stops mid-row before the next cell.
    let peer_width = 40;
    let mut peer_grid = vec![0.0; 2 * peer_width];
    peer_grid[peer_width..2 * peer_width].fill(1.5);
    let peer_count = AtomicUsize::new(0);
    let peer_exceeded = AtomicBool::new(false);
    let peer_emitted = AtomicUsize::new(0);
    let peer_result = extract_band_strict(
        &peer_grid,
        peer_width,
        0,
        1,
        &levels,
        1,
        1.0,
        1_000,
        &peer_count,
        &peer_exceeded,
        &|level, seg| {
            peer_emitted.fetch_add(1, Ordering::Relaxed);
            peer_exceeded.store(true, Ordering::Relaxed);
            (level, seg)
        },
    );
    assert!(peer_result.is_err());
    assert_eq!(peer_emitted.load(Ordering::Relaxed), 1);
}
