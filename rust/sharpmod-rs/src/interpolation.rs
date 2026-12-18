//! One-dimensional profile interpolation matching NumPy's duplicate behavior.

use std::cmp::Ordering;

fn is_missing(value: f64, missing: Option<f64>) -> bool {
    !value.is_finite() || missing.is_some_and(|sentinel| value == sentinel)
}

fn usable_pairs<'a>(
    coordinates: &'a [f64],
    values: &'a [f64],
    missing: Option<f64>,
) -> Result<impl Iterator<Item = (f64, f64)> + 'a, String> {
    if coordinates.len() != values.len() {
        return Err(format!(
            "coordinate and value lengths differ: {} != {}",
            coordinates.len(),
            values.len()
        ));
    }
    Ok(coordinates
        .iter()
        .copied()
        .zip(values.iter().copied())
        .filter(move |(x, y)| !is_missing(*x, missing) && !is_missing(*y, missing)))
}

fn upper_bound(pairs: &[(f64, f64)], target: f64) -> usize {
    let mut low = 0;
    let mut high = pairs.len();

    while low < high {
        let middle = low + (high - low) / 2;
        if pairs[middle].0 <= target {
            low = middle + 1;
        } else {
            high = middle;
        }
    }

    low
}

fn finish_value(raw: f64, log_output: bool) -> f64 {
    if log_output {
        10.0_f64.powf(raw)
    } else {
        raw
    }
}

fn value_from_upper(pairs: &[(f64, f64)], target: f64, upper: usize) -> f64 {
    if upper == pairs.len() {
        return pairs[pairs.len() - 1].1;
    }
    let lower = upper - 1;
    if pairs[lower].0 == target {
        return pairs[lower].1;
    }
    let (x0, y0) = pairs[lower];
    let (x1, y1) = pairs[upper];
    y0 + ((target - x0) / (x1 - x0)) * (y1 - y0)
}

/// Coordinate/value pairs prepared once for repeated scalar or vector lookup.
///
/// This is crate-visible so coarse profile kernels can reuse field-specific
/// filtering and stable ordering without repeatedly allocating and sorting the
/// same pairs. Public callers continue to use [`interpolate_1d`].
pub(crate) struct PreparedInterpolation {
    pairs: Vec<(f64, f64)>,
    missing: Option<f64>,
}

impl PreparedInterpolation {
    pub(crate) fn new(
        coordinates: &[f64],
        values: &[f64],
        missing: Option<f64>,
    ) -> Result<Self, String> {
        let mut pairs: Vec<_> = usable_pairs(coordinates, values, missing)?.collect();

        // Avoid an O(n log n) sort for the two common profile layouts.
        // Reversing a strictly decreasing sequence is equivalent to a stable
        // ascending sort; equality is excluded because reversing duplicates
        // would change NumPy's stable tie order.
        let ascending = pairs.windows(2).all(|pair| pair[0].0 <= pair[1].0);
        if !ascending {
            let strictly_descending = pairs.windows(2).all(|pair| pair[0].0 > pair[1].0);
            if strictly_descending {
                pairs.reverse();
            } else {
                // `sort_by` is stable. Treat positive and negative zero as
                // equal so their original order matches NumPy's stable sort.
                pairs
                    .sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(Ordering::Equal));
            }
        }

        Ok(Self { pairs, missing })
    }

    pub(crate) fn scalar(&self, target: f64, log_output: bool) -> f64 {
        if self.pairs.len() < 2 || is_missing(target, self.missing) {
            return f64::NAN;
        }
        let first_coordinate = self.pairs[0].0;
        let last_coordinate = self.pairs[self.pairs.len() - 1].0;
        if target < first_coordinate || target > last_coordinate {
            return f64::NAN;
        }
        let upper = upper_bound(&self.pairs, target);
        finish_value(value_from_upper(&self.pairs, target, upper), log_output)
    }

    /// SHARPpy clamps near either endpoint, including a single usable level.
    pub(crate) fn scalar_sharppy(&self, target: f64, log_output: bool) -> f64 {
        if is_missing(target, self.missing) || self.pairs.is_empty() {
            return f64::NAN;
        }
        // The last endpoint wins when both NumPy isclose checks match.
        for &(coordinate, value) in [self.pairs.last().unwrap(), &self.pairs[0]] {
            if (target - coordinate).abs() <= 1.0e-8 + 1.0e-5 * coordinate.abs() {
                return finish_value(value, log_output);
            }
        }
        self.scalar(target, log_output)
    }

    /// Cursor-hinted [`Self::scalar_sharppy`] variant for monotonic multi-step queries.
    pub(crate) fn scalar_sharppy_hinted(
        &self,
        target: f64,
        log_output: bool,
        upper_hint: &mut usize,
    ) -> f64 {
        if is_missing(target, self.missing) || self.pairs.is_empty() {
            return f64::NAN;
        }
        // The last endpoint wins when both NumPy isclose checks match.
        for &(coordinate, value) in [self.pairs.last().unwrap(), &self.pairs[0]] {
            if (target - coordinate).abs() <= 1.0e-8 + 1.0e-5 * coordinate.abs() {
                return finish_value(value, log_output);
            }
        }
        let len = self.pairs.len();
        if len < 2 || target < self.pairs[0].0 || target > self.pairs[len - 1].0 {
            return f64::NAN;
        }
        let upper = if *upper_hint == usize::MAX {
            upper_bound(&self.pairs, target)
        } else {
            let mut u = (*upper_hint).min(len);
            while u > 0 && self.pairs[u - 1].0 > target {
                u -= 1;
            }
            while u < len && self.pairs[u].0 <= target {
                u += 1;
            }
            u
        };
        *upper_hint = upper;
        finish_value(value_from_upper(&self.pairs, target, upper), log_output)
    }

    pub(crate) fn interpolate(&self, targets: &[f64], log_output: bool) -> Vec<f64> {
        if self.pairs.len() < 2 {
            return vec![f64::NAN; targets.len()];
        }

        let first_coordinate = self.pairs[0].0;
        let last_coordinate = self.pairs[self.pairs.len() - 1].0;
        let mut output = vec![f64::NAN; targets.len()];

        // Ordered targets can be merged with ordered coordinates in O(n + m),
        // as atmospheric pressure/height grids usually are. Missing targets
        // do not affect the monotonicity decision.
        let mut previous = None;
        let mut nondecreasing = true;
        let mut nonincreasing = true;
        for &target in targets {
            if is_missing(target, self.missing) {
                continue;
            }
            if let Some(previous_target) = previous {
                if target < previous_target {
                    nondecreasing = false;
                }
                if target > previous_target {
                    nonincreasing = false;
                }
            }
            previous = Some(target);
        }

        if nondecreasing || nonincreasing {
            let mut upper = 0;
            let mut visit = |index: usize| {
                let target = targets[index];
                if is_missing(target, self.missing)
                    || target < first_coordinate
                    || target > last_coordinate
                {
                    return;
                }
                while upper < self.pairs.len() && self.pairs[upper].0 <= target {
                    upper += 1;
                }
                output[index] =
                    finish_value(value_from_upper(&self.pairs, target, upper), log_output);
            };
            if nondecreasing {
                for index in 0..targets.len() {
                    visit(index);
                }
            } else {
                for index in (0..targets.len()).rev() {
                    visit(index);
                }
            }
        } else {
            for (index, &target) in targets.iter().enumerate() {
                if is_missing(target, self.missing)
                    || target < first_coordinate
                    || target > last_coordinate
                {
                    continue;
                }
                output[index] = finish_value(
                    value_from_upper(&self.pairs, target, upper_bound(&self.pairs, target)),
                    log_output,
                );
            }
        }
        output
    }
}

// For a single target, keep just the neighbors a stable sort would select.
fn single_target(target: f64, pairs: impl Iterator<Item = (f64, f64)>, log_output: bool) -> f64 {
    let mut lower = (f64::NEG_INFINITY, f64::NAN);
    let mut upper = (f64::INFINITY, f64::NAN);
    let mut count = 0;
    for (x, y) in pairs {
        count += 1;
        if x <= target {
            // The last duplicate wins below or at the target.
            if x >= lower.0 {
                lower = (x, y);
            }
        } else if x < upper.0 {
            // The first duplicate wins above it.
            upper = (x, y);
        }
    }
    if count < 2 || !lower.0.is_finite() || (target > lower.0 && !upper.0.is_finite()) {
        return f64::NAN;
    }
    finish_value(value_from_upper(&[lower, upper], target, 1), log_output)
}

/// Zero-allocation single-pass linear interpolation for two target coordinates.
pub(crate) fn interpolate_pair(
    targets: [f64; 2],
    coordinates: &[f64],
    values: &[f64],
    missing: Option<f64>,
    log_output: bool,
) -> Result<[f64; 2], String> {
    let pairs = usable_pairs(coordinates, values, missing)?;
    let [t0, t1] = targets;
    match (is_missing(t0, missing), is_missing(t1, missing)) {
        (true, true) => Ok([f64::NAN, f64::NAN]),
        (true, false) => Ok([f64::NAN, single_target(t1, pairs, log_output)]),
        (false, true) => Ok([single_target(t0, pairs, log_output), f64::NAN]),
        (false, false) => {
            let mut low0 = (f64::NEG_INFINITY, f64::NAN);
            let mut high0 = (f64::INFINITY, f64::NAN);
            let mut low1 = (f64::NEG_INFINITY, f64::NAN);
            let mut high1 = (f64::INFINITY, f64::NAN);
            let mut count = 0usize;
            for (x, y) in pairs {
                count += 1;
                if x <= t0 {
                    if x >= low0.0 {
                        low0 = (x, y);
                    }
                } else if x < high0.0 {
                    high0 = (x, y);
                }
                if x <= t1 {
                    if x >= low1.0 {
                        low1 = (x, y);
                    }
                } else if x < high1.0 {
                    high1 = (x, y);
                }
            }
            if count < 2 {
                return Ok([f64::NAN, f64::NAN]);
            }
            let eval = |low: (f64, f64), high: (f64, f64), target: f64| -> f64 {
                if !low.0.is_finite() || (target > low.0 && !high.0.is_finite()) {
                    f64::NAN
                } else {
                    finish_value(value_from_upper(&[low, high], target, 1), log_output)
                }
            };
            Ok([eval(low0, high0, t0), eval(low1, high1, t1)])
        }
    }
}

/// Linearly interpolate profile values at one or more target coordinates.
///
/// Coordinate/value pairs containing a non-finite value or an exact `missing`
/// sentinel are discarded. A single target uses the same neighbors as a
/// stable ascending sort. Duplicate coordinates are retained. An exact duplicate
/// target resolves to the last duplicate, interpolation below the duplicate
/// uses its first value, and interpolation above it uses its last value. This
/// matches `numpy.interp` after a stable sort.
///
/// Targets outside the available range, non-finite targets, and exact missing
/// sentinels produce NaN. If fewer than two usable pairs remain, every target
/// produces NaN. When `log_output` is true, valid results are transformed with
/// `10_f64.powf(result)`.
pub fn interpolate_1d(
    targets: &[f64],
    coordinates: &[f64],
    values: &[f64],
    missing: Option<f64>,
    log_output: bool,
) -> Result<Vec<f64>, String> {
    if let &[target] = targets {
        let pairs = usable_pairs(coordinates, values, missing)?;
        let value = if is_missing(target, missing) {
            f64::NAN
        } else {
            single_target(target, pairs, log_output)
        };
        return Ok(vec![value]);
    }
    if let &[t0, t1] = targets {
        return interpolate_pair([t0, t1], coordinates, values, missing, log_output)
            .map(|[a, b]| vec![a, b]);
    }
    if targets.is_empty() {
        let _ = usable_pairs(coordinates, values, missing)?;
        return Ok(Vec::new());
    }
    PreparedInterpolation::new(coordinates, values, missing)
        .map(|prepared| prepared.interpolate(targets, log_output))
}

#[cfg(test)]
mod tests {
    use super::{interpolate_1d, PreparedInterpolation};

    const EPSILON: f64 = 1.0e-12;

    #[test]
    fn single_targets_match_stable_vector_lookups() {
        let x = [1.0, -0.0, 3.0, 1.0, 0.0, -1.0, 2.0, f64::NAN];
        let y = [1.0, 0.0, 3.0, 2.0, -0.0, -1.0, -9999.0, 4.0];
        let targets = [
            -2.0,
            -1.0,
            -0.5,
            0.0,
            0.5,
            1.0,
            2.0,
            3.0,
            4.0,
            -9999.0,
            f64::NAN,
        ];
        for log in [false, true] {
            let expected = interpolate_1d(&targets, &x, &y, Some(-9999.0), log).unwrap();
            for (target, expected) in targets.into_iter().zip(expected) {
                let got = interpolate_1d(&[target], &x, &y, Some(-9999.0), log).unwrap()[0];
                assert_eq!(got.to_bits(), expected.to_bits(), "target {target}");
            }
        }
        assert!(interpolate_1d(&[0.0], &[0.0], &[3.0], None, false).unwrap()[0].is_nan());
        assert!(interpolate_1d(&[0.0], &[0.0], &[], None, false).is_err());
    }

    #[test]
    fn sharppy_endpoint_tolerance_preserves_last_endpoint_and_single_levels() {
        let pairs = PreparedInterpolation::new(&[1., 1.000001], &[10., 20.], None).unwrap();
        assert_eq!(pairs.scalar_sharppy(1., false), 20.);
        assert!(pairs.scalar_sharppy(1.1, false).is_nan());
        let single = PreparedInterpolation::new(&[3.], &[2.], None).unwrap();
        assert_eq!(single.scalar_sharppy(3.00002, true), 100.);
        assert!(single.scalar_sharppy(f64::NAN, false).is_nan());
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn interpolation_preserves_target_order_and_marks_boundaries() {
        let output = interpolate_1d(
            &[150.0, -1.0, 0.0, 50.0, 200.0, 201.0],
            &[0.0, 100.0, 200.0],
            &[0.0, 10.0, 20.0],
            None,
            false,
        )
        .unwrap();

        assert_close(output[0], 15.0);
        assert!(output[1].is_nan());
        assert_close(output[2], 0.0);
        assert_close(output[3], 5.0);
        assert_close(output[4], 20.0);
        assert!(output[5].is_nan());
    }

    #[test]
    fn coordinates_are_stable_sorted_in_ascending_order() {
        let targets = [25.0, 75.0, 125.0, 175.0];
        let output = interpolate_1d(
            &targets,
            &[200.0, 0.0, 150.0, 50.0, 100.0],
            &[20.0, 0.0, 15.0, 5.0, 10.0],
            None,
            false,
        )
        .unwrap();

        for (actual, expected) in output.iter().zip([2.5, 7.5, 12.5, 17.5]) {
            assert_close(*actual, expected);
        }
    }

    #[test]
    fn duplicate_coordinates_match_numpy_interp_semantics() {
        let output = interpolate_1d(
            &[49.0, 50.0, 51.0],
            &[0.0, 50.0, 50.0, 100.0],
            &[0.0, 10.0, 20.0, 30.0],
            None,
            false,
        )
        .unwrap();

        assert_close(output[0], 9.8);
        assert_close(output[1], 20.0);
        assert_close(output[2], 20.2);

        // Stable ordering matters when duplicate coordinates arrive in a
        // descending profile: the last duplicate after the stable sort differs.
        let reverse = interpolate_1d(
            &[49.0, 50.0, 51.0],
            &[100.0, 50.0, 50.0, 0.0],
            &[30.0, 20.0, 10.0, 0.0],
            None,
            false,
        )
        .unwrap();
        assert_close(reverse[0], 19.6);
        assert_close(reverse[1], 10.0);
        assert_close(reverse[2], 10.4);
    }

    #[test]
    fn nonfinite_and_sentinel_pairs_are_filtered() {
        let missing = -9999.0;
        let output = interpolate_1d(
            &[0.0, 50.0, 100.0, missing, f64::NAN],
            &[0.0, 25.0, 50.0, 75.0, 100.0, 125.0],
            &[0.0, f64::NAN, missing, f64::INFINITY, 10.0, 12.5],
            Some(missing),
            false,
        )
        .unwrap();

        assert_close(output[0], 0.0);
        assert_close(output[1], 5.0);
        assert_close(output[2], 10.0);
        assert!(output[3].is_nan());
        assert!(output[4].is_nan());
    }

    #[test]
    fn fewer_than_two_valid_pairs_make_every_target_nan() {
        let targets = [0.0, 1.0, 2.0];
        let one = interpolate_1d(&targets, &[0.0], &[7.0], None, false).unwrap();
        assert!(one.iter().all(|value| value.is_nan()));

        let none = interpolate_1d(
            &targets,
            &[f64::NAN, -9999.0],
            &[1.0, 2.0],
            Some(-9999.0),
            false,
        )
        .unwrap();
        assert!(none.iter().all(|value| value.is_nan()));
    }

    #[test]
    fn logarithmic_output_is_ten_to_the_interpolated_value() {
        let output =
            interpolate_1d(&[0.0, 50.0, 100.0], &[0.0, 100.0], &[2.0, 4.0], None, true).unwrap();

        assert_close(output[0], 100.0);
        assert_close(output[1], 1000.0);
        assert_close(output[2], 10000.0);
    }

    #[test]
    fn mismatched_lengths_are_rejected_and_empty_targets_are_valid() {
        assert!(interpolate_1d(&[0.0], &[0.0, 1.0], &[0.0], None, false).is_err());

        let output = interpolate_1d(&[], &[0.0, 1.0], &[0.0, 1.0], None, false).unwrap();
        assert!(output.is_empty());
    }

    #[test]
    fn prepared_scalar_matches_vector_contract_for_duplicates_and_boundaries() {
        let coordinates = [100.0, 50.0, 50.0, 0.0, f64::NAN, -9999.0];
        let values = [30.0, 20.0, 10.0, 0.0, 40.0, 50.0];
        let targets = [-1.0, 0.0, 49.0, 50.0, 51.0, 100.0, 101.0, f64::NAN];
        let prepared = PreparedInterpolation::new(&coordinates, &values, Some(-9999.0)).unwrap();
        let expected =
            interpolate_1d(&targets, &coordinates, &values, Some(-9999.0), false).unwrap();
        for (&target, &value) in targets.iter().zip(&expected) {
            let actual = prepared.scalar(target, false);
            if value.is_nan() {
                assert!(actual.is_nan());
            } else {
                assert_close(actual, value);
            }
        }
    }

    #[test]
    fn interpolate_pair_empty_and_hinted_lookups_match_vector_contract() {
        assert!(interpolate_1d(&[], &[1.0, 2.0], &[3.0], None, false).is_err());
        assert!(interpolate_1d(&[], &[1.0, 2.0], &[3.0, 4.0], None, false)
            .unwrap()
            .is_empty());

        let x = [1.0, -0.0, 3.0, 1.0, 0.0, -1.0, 2.0, f64::NAN];
        let y = [1.0, 0.0, 3.0, 2.0, -0.0, -1.0, -9999.0, 4.0];
        let samples = [
            -2.0,
            -1.0,
            -0.5,
            0.0,
            0.5,
            1.0,
            2.0,
            3.0,
            4.0,
            -9999.0,
            f64::NAN,
        ];
        for log in [false, true] {
            for &a in &samples {
                for &b in &samples {
                    let expected = PreparedInterpolation::new(&x, &y, Some(-9999.0))
                        .unwrap()
                        .interpolate(&[a, b], log);
                    let got_1d = interpolate_1d(&[a, b], &x, &y, Some(-9999.0), log).unwrap();
                    let got_pair =
                        super::interpolate_pair([a, b], &x, &y, Some(-9999.0), log).unwrap();
                    assert_eq!(got_1d.len(), 2);
                    assert_eq!(got_1d[0].to_bits(), expected[0].to_bits());
                    assert_eq!(got_1d[1].to_bits(), expected[1].to_bits());
                    assert_eq!(got_pair[0].to_bits(), expected[0].to_bits());
                    assert_eq!(got_pair[1].to_bits(), expected[1].to_bits());
                }
            }
        }
        let fewer_than_two = interpolate_1d(&[0.0, 1.0], &[0.0], &[5.0], None, false).unwrap();
        assert!(fewer_than_two[0].is_nan() && fewer_than_two[1].is_nan());

        let mono_x = [100.0, 50.0, 50.0, 10.0, 0.0];
        let mono_y = [1.0, 2.0, 2.5, 3.0, 3.5];
        let prepared = PreparedInterpolation::new(&mono_x, &mono_y, Some(-9999.0)).unwrap();
        let targets = [
            105.0, 100.0001, 75.0, 50.0, 12.0, 0.0, -0.0000001, 80.0, -9999.0,
        ];
        for log in [false, true] {
            for initial_hint in [0usize, 2, 100, usize::MAX] {
                let mut hint = initial_hint;
                for &target in &targets {
                    let expected = prepared.scalar_sharppy(target, log);
                    let got = prepared.scalar_sharppy_hinted(target, log, &mut hint);
                    assert_eq!(expected.to_bits(), got.to_bits());
                    if matches!(target, 75.0 | 50.0 | 12.0) {
                        assert_eq!(expected.to_bits(), prepared.scalar(target, log).to_bits());
                    }
                }
            }
        }

        let empty_prepared = PreparedInterpolation::new(&[-9999.0], &[1.0], Some(-9999.0)).unwrap();
        let single_prepared = PreparedInterpolation::new(&[50.0], &[2.0], Some(-9999.0)).unwrap();
        for log in [false, true] {
            let mut h0 = 0usize;
            assert!(empty_prepared.scalar_sharppy(50.0, log).is_nan());
            assert!(empty_prepared
                .scalar_sharppy_hinted(50.0, log, &mut h0)
                .is_nan());
            for &t in &[50.0, 50.0 + 1.0e-7, 49.0] {
                let mut h1 = usize::MAX;
                assert_eq!(
                    single_prepared.scalar_sharppy(t, log).to_bits(),
                    single_prepared
                        .scalar_sharppy_hinted(t, log, &mut h1)
                        .to_bits()
                );
            }
        }
    }
}
