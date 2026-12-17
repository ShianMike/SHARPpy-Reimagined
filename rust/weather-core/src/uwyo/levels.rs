//! Select intact UWyo rows before writing the strictly ordered analysis profile.

use super::{DecodeError, MISSING};

fn reported(value: f64) -> bool {
    value.is_finite() && value != MISSING
}

pub(super) fn ordered_indices(columns: &[Vec<f64>; 6]) -> Result<Vec<usize>, DecodeError> {
    let [pressure, height, ..] = columns;
    let n = pressure.len();
    let mut prev_p = f64::INFINITY;
    let mut prev_h: Option<f64> = None;
    let mut reported_h_count = 0usize;
    let mut fast = true;
    for i in 0..n {
        let p = pressure[i];
        if !p.is_finite() || p <= 0.0 || p >= prev_p {
            fast = false;
            break;
        }
        prev_p = p;
        let h = height[i];
        if reported(h) {
            if let Some(ph) = prev_h {
                if h <= ph {
                    fast = false;
                    break;
                }
            }
            prev_h = Some(h);
            reported_h_count += 1;
        }
    }
    if fast {
        if reported_h_count >= 2 {
            return Ok((0..n).collect());
        }
        return Err(DecodeError::Parse(
            "UWyo sounding has fewer than two levels with decreasing pressure and increasing height"
                .into(),
        ));
    }

    let mut rows: Vec<_> = (0..n)
        .filter(|&i| pressure[i].is_finite() && pressure[i] > 0.0)
        .collect();
    let completeness = |i: usize| {
        (
            reported(height[i]),
            columns[2..].iter().filter(|col| reported(col[i])).count(),
        )
    };
    // At the archive's reported precision, different altitudes can have the
    // same pressure. Retain one measured row, preferring a reported height and
    // the most complete measurements, breaking pressure ties by source order.
    rows.sort_unstable_by(|&a, &b| pressure[b].total_cmp(&pressure[a]).then_with(|| a.cmp(&b)));
    let mut write = 0usize;
    let mut start = 0usize;
    while start < rows.len() {
        let p = pressure[rows[start]];
        let mut end = start + 1;
        while end < rows.len() && pressure[rows[end]] == p {
            end += 1;
        }
        let best = if end - start == 1 {
            rows[start]
        } else {
            let mut best_idx = rows[start];
            let mut best_comp = completeness(best_idx);
            for &idx in &rows[(start + 1)..end] {
                let comp = completeness(idx);
                if comp > best_comp {
                    best_comp = comp;
                    best_idx = idx;
                }
            }
            best_idx
        };
        rows[write] = best;
        write += 1;
        start = end;
    }
    rows.truncate(write);

    // For reported heights, retain a longest strictly increasing sequence.
    // One high outlier must not cause all subsequent good levels to be dropped.
    // Pressure-only rows remain usable and do not participate in this check.
    let mut tails: Vec<(f64, usize)> = Vec::new();
    let mut previous = vec![usize::MAX; rows.len()];
    let mut any_dropped_reported = false;
    for (pos, &i) in rows.iter().enumerate() {
        let h = height[i];
        if !reported(h) {
            continue;
        }
        if tails.last().is_none_or(|&(last_h, _)| last_h < h) {
            if let Some(&(_, prev_pos)) = tails.last() {
                previous[pos] = prev_pos;
            }
            tails.push((h, pos));
        } else {
            any_dropped_reported = true;
            let position = tails.partition_point(|&(th, _)| th < h);
            if position > 0 {
                previous[pos] = tails[position - 1].1;
            }
            if h < tails[position].0 {
                tails[position] = (h, pos);
            }
        }
    }
    if tails.len() < 2 {
        return Err(DecodeError::Parse(
            "UWyo sounding has fewer than two levels with decreasing pressure and increasing height"
                .into(),
        ));
    }
    if !any_dropped_reported {
        return Ok(rows);
    }

    let mut keep = vec![false; rows.len()];
    let mut pos = tails.last().map_or(usize::MAX, |&(_, last_pos)| last_pos);
    while pos != usize::MAX {
        keep[pos] = true;
        pos = previous[pos];
    }
    let mut keep_write = 0usize;
    for pos in 0..rows.len() {
        let idx = rows[pos];
        if keep[pos] || !reported(height[idx]) {
            rows[keep_write] = idx;
            keep_write += 1;
        }
    }
    rows.truncate(keep_write);
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_observations_without_two_distinct_measured_heights() {
        let mut columns = [
            vec![0.; 3],
            vec![0.; 3],
            vec![0.; 3],
            vec![0.; 3],
            vec![0.; 3],
            vec![0.; 3],
        ];
        columns[0] = vec![1010., 965., 925.];
        columns[1] = vec![30., 30., MISSING];
        assert!(matches!(
            ordered_indices(&columns),
            Err(DecodeError::Parse(_))
        ));

        let fast_too_few = [
            vec![1010., 925.],
            vec![30., MISSING],
            vec![20.; 2],
            vec![15.; 2],
            vec![180.; 2],
            vec![10.; 2],
        ];
        assert!(matches!(
            ordered_indices(&fast_too_few),
            Err(DecodeError::Parse(_))
        ));
    }

    #[test]
    fn ordered_indices_fast_and_general_paths_keep_missing_and_ties_exact() {
        let fast = [
            vec![1000., 925., 850., 700.],
            vec![100., MISSING, 1500., 3100.],
            vec![20.; 4],
            vec![15.; 4],
            vec![180.; 4],
            vec![10.; 4],
        ];
        assert_eq!(ordered_indices(&fast).unwrap(), vec![0, 1, 2, 3]);

        // Duplicate 850 hPa rows: index 2 and 3 have equal completeness -> lower index 2 wins;
        // row 1 has a high outlier height (1900 > 1500) -> LIS retains rows 0, 2, 4 plus missing-height 5.
        let general = [
            vec![1000., 925., 850., 850., 700., 500.],
            vec![100., 1900., 1500., 1550., 3100., MISSING],
            vec![20., 15., 12., 12., 0., -15.],
            vec![15.; 6],
            vec![180.; 6],
            vec![10.; 6],
        ];
        assert_eq!(ordered_indices(&general).unwrap(), vec![0, 2, 4, 5]);
    }
}
