//! Basic, non-mutating sounding-profile quality-control checks.
//!
//! These checks deliberately stay small and deterministic.  They validate the
//! six core reported-level columns without attempting to repair, sort, or
//! otherwise reinterpret a sounding.

/// Result returned by [`basic_sounding_qc`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QualityControlResult {
    /// `true` when no quality-control issue was found.
    pub valid: bool,
    /// Rows with both a non-missing pressure and a non-missing height.
    pub valid_level_count: usize,
    /// Stable, machine-readable issue codes in check order.
    pub issues: Vec<String>,
}

/// Run basic quality-control checks on the six core sounding columns.
///
/// Every slice must describe the same number of levels.  Non-finite values and
/// values exactly equal to `missing` are treated as missing.  Pressure is a
/// structural coordinate, so it must be complete, positive, and strictly
/// decreasing.  Missing heights are compressed before checking that at least
/// two remain and are strictly increasing.  Missing thermodynamic and wind
/// values are ignored by their range checks.
pub fn basic_sounding_qc(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    wdir: &[f64],
    wspd: &[f64],
    missing: Option<f64>,
) -> Result<QualityControlResult, String> {
    profile_qc([pres, hght, tmpc, dwpc, wdir, wspd], missing, true)
}

/// Shared scan; portable archives intentionally retain their existing range
/// checks rather than inheriting the stricter absolute-zero checks.
#[inline(always)]
fn profile_qc_scan<F>(
    expected: usize,
    columns: [&[f64]; 6],
    check_absolute_zero: bool,
    is_valid: F,
) -> QualityControlResult
where
    F: Fn(f64) -> bool,
{
    let pres = &columns[0][..expected];
    let hght = &columns[1][..expected];
    let tmpc = &columns[2][..expected];
    let dwpc = &columns[3][..expected];
    let wdir = &columns[4][..expected];
    let wspd = &columns[5][..expected];

    let mut valid_level_count = 0usize;
    let mut pressure_count = 0usize;
    let mut height_count = 0usize;
    // Finite pressures/heights always satisfy !(INFINITY <= p) and !(NEG_INFINITY >= h),
    // eliminating Option branching on every level while handling f64::MAX / f64::MIN.
    let mut previous_pressure = f64::INFINITY;
    let mut previous_height = f64::NEG_INFINITY;
    let mut nonpositive_pressure = false;
    let mut unordered_pressure = false;
    let mut unordered_height = false;
    let mut absolute_temperature = false;
    let mut absolute_dewpoint = false;
    let mut warm_dewpoint = false;
    let mut invalid_direction = false;
    let mut negative_speed = false;

    for i in 0..expected {
        let pressure = pres[i];
        let height = hght[i];
        let temp = tmpc[i];
        let dewp = dwpc[i];
        let dir = wdir[i];
        let spd = wspd[i];
        let pressure_valid = is_valid(pressure);
        let height_valid = is_valid(height);
        valid_level_count += usize::from(pressure_valid && height_valid);
        if pressure_valid {
            pressure_count += 1;
            nonpositive_pressure |= pressure <= 0.0;
            unordered_pressure |= previous_pressure <= pressure;
            previous_pressure = pressure;
        }
        if height_valid {
            height_count += 1;
            unordered_height |= previous_height >= height;
            previous_height = height;
        }
        let temperature_valid = is_valid(temp);
        let dewpoint_valid = is_valid(dewp);
        absolute_temperature |= temperature_valid && temp <= -273.15;
        absolute_dewpoint |= dewpoint_valid && dewp <= -273.15;
        warm_dewpoint |= temperature_valid && dewpoint_valid && dewp > temp;
        invalid_direction |= is_valid(dir) && !(0.0..=360.0).contains(&dir);
        negative_speed |= is_valid(spd) && spd < 0.0;
    }

    let abs_temp_failed = check_absolute_zero && absolute_temperature;
    let abs_dewp_failed = check_absolute_zero && absolute_dewpoint;
    if pressure_count >= 2
        && pressure_count == expected
        && !nonpositive_pressure
        && !unordered_pressure
        && height_count >= 2
        && !unordered_height
        && !abs_temp_failed
        && !abs_dewp_failed
        && !warm_dewpoint
        && !invalid_direction
        && !negative_speed
    {
        return QualityControlResult {
            valid: true,
            valid_level_count,
            issues: Vec::new(),
        };
    }

    let mut issues = Vec::new();
    for (failed, code) in [
        (pressure_count < 2, "too_few_levels"),
        (pressure_count != expected, "missing_pressure"),
        (nonpositive_pressure, "nonpositive_pressure"),
        (unordered_pressure, "pressure_not_strictly_decreasing"),
        (height_count < 2, "insufficient_height"),
        (unordered_height, "height_not_strictly_increasing"),
        (abs_temp_failed, "temperature_below_absolute_zero"),
        (abs_dewp_failed, "dewpoint_below_absolute_zero"),
        (warm_dewpoint, "dewpoint_above_temperature"),
        (invalid_direction, "wind_direction_out_of_range"),
        (negative_speed, "negative_wind_speed"),
    ] {
        if failed {
            issues.push(code.to_owned());
        }
    }

    QualityControlResult {
        valid: issues.is_empty(),
        valid_level_count,
        issues,
    }
}

pub(crate) fn profile_qc(
    columns: [&[f64]; 6],
    missing: Option<f64>,
    check_absolute_zero: bool,
) -> Result<QualityControlResult, String> {
    let [pres, hght, tmpc, dwpc, wdir, wspd] = columns;
    let expected = pres.len();
    let lengths = [
        expected,
        hght.len(),
        tmpc.len(),
        dwpc.len(),
        wdir.len(),
        wspd.len(),
    ];
    if lengths.iter().any(|&length| length != expected) {
        return Err(format!(
            "sounding arrays must have equal lengths: pres={}, hght={}, tmpc={}, dwpc={}, wdir={}, wspd={}",
            lengths[0], lengths[1], lengths[2], lengths[3], lengths[4], lengths[5]
        ));
    }

    // Hoist sentinel checking out of the per-level loop; non-finite sentinels
    // can never match finite values, reducing the check to is_finite().
    let result = match missing.filter(|sentinel| sentinel.is_finite()) {
        Some(sentinel) => profile_qc_scan(expected, columns, check_absolute_zero, |value| {
            value.is_finite() && value != sentinel
        }),
        None => profile_qc_scan(expected, columns, check_absolute_zero, f64::is_finite),
    };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MISSING: f64 = -9999.0;

    type SoundingColumns = (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>);

    fn valid_columns() -> SoundingColumns {
        (
            vec![1000.0, 900.0, 800.0],
            vec![100.0, 1_000.0, 2_000.0],
            vec![20.0, 10.0, 0.0],
            vec![15.0, 5.0, -5.0],
            vec![0.0, 180.0, 360.0],
            vec![0.0, 20.0, 40.0],
        )
    }

    #[test]
    fn accepts_a_valid_profile_and_inclusive_360_degree_wind() {
        let (pres, hght, tmpc, dwpc, wdir, wspd) = valid_columns();
        let result =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap();

        assert!(result.valid);
        assert_eq!(result.valid_level_count, 3);
        assert!(result.issues.is_empty());
    }

    #[test]
    fn rejects_mismatched_lengths() {
        let (pres, hght, tmpc, dwpc, wdir, mut wspd) = valid_columns();
        wspd.pop();

        let error =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap_err();

        assert!(error.contains("equal lengths"));
        assert!(error.contains("wspd=2"));
    }

    #[test]
    fn pressure_is_complete_positive_and_strictly_decreasing() {
        let pres = vec![1000.0, f64::NAN, 1000.0, 0.0];
        let hght = vec![100.0, 500.0, 1_000.0, 1_500.0];
        let tmpc = vec![20.0, 15.0, 10.0, 5.0];
        let dwpc = vec![15.0, 10.0, 5.0, 0.0];
        let wdir = vec![0.0, 90.0, 180.0, 270.0];
        let wspd = vec![0.0, 10.0, 20.0, 30.0];

        let result =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap();

        assert_eq!(result.valid_level_count, 3);
        assert_eq!(
            result.issues,
            vec![
                "missing_pressure",
                "nonpositive_pressure",
                "pressure_not_strictly_decreasing",
            ]
        );
    }

    #[test]
    fn height_check_compresses_missing_values() {
        let (pres, mut hght, tmpc, dwpc, wdir, wspd) = valid_columns();
        hght[1] = MISSING;

        let result =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap();

        assert!(result.valid);
        assert_eq!(result.valid_level_count, 2);
    }

    #[test]
    fn reports_range_issues_in_deterministic_order() {
        let (pres, hght, mut tmpc, mut dwpc, mut wdir, mut wspd) = valid_columns();
        tmpc[0] = -273.15;
        dwpc[1] = -300.0;
        wdir[1] = 360.01;
        wspd[2] = -0.01;

        let result =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap();

        assert_eq!(
            result.issues,
            vec![
                "temperature_below_absolute_zero",
                "dewpoint_below_absolute_zero",
                "dewpoint_above_temperature",
                "wind_direction_out_of_range",
                "negative_wind_speed",
            ]
        );
    }

    #[test]
    fn missing_optional_values_do_not_fail_range_checks() {
        let (pres, hght, mut tmpc, mut dwpc, mut wdir, mut wspd) = valid_columns();
        tmpc[0] = f64::INFINITY;
        dwpc[1] = MISSING;
        wdir[2] = f64::NAN;
        wspd[0] = MISSING;

        let result =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap();

        assert!(result.valid);
        assert_eq!(result.valid_level_count, 3);
    }

    #[test]
    fn empty_and_single_level_profiles_are_invalid_without_panicking() {
        let empty = basic_sounding_qc(&[], &[], &[], &[], &[], &[], Some(MISSING)).unwrap();
        assert_eq!(empty.issues, vec!["too_few_levels", "insufficient_height"]);

        let one = basic_sounding_qc(
            &[1000.0],
            &[100.0],
            &[20.0],
            &[15.0],
            &[180.0],
            &[10.0],
            Some(MISSING),
        )
        .unwrap();
        assert_eq!(one.valid_level_count, 1);
        assert_eq!(one.issues, vec!["too_few_levels", "insufficient_height"]);
    }

    #[test]
    fn dewpoint_warmer_than_temperature_is_rejected() {
        let (pres, hght, tmpc, mut dwpc, wdir, wspd) = valid_columns();
        dwpc[0] = tmpc[0] + 10.0;

        let result =
            basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, Some(MISSING)).unwrap();

        assert!(!result.valid);
        assert_eq!(result.issues, vec!["dewpoint_above_temperature"]);
    }

    #[test]
    fn optimized_qc_matches_sentinel_and_extreme_boundaries() {
        // Non-finite sentinels behave identically to None for finite values.
        let (pres, hght, tmpc, dwpc, wdir, wspd) = valid_columns();
        for missing in [
            None,
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ] {
            let res = basic_sounding_qc(&pres, &hght, &tmpc, &dwpc, &wdir, &wspd, missing).unwrap();
            assert!(res.valid);
            assert_eq!(res.valid_level_count, 3);
        }

        // -0.0 sentinel filters both +0.0 and -0.0 via IEEE-754 equality.
        let res_neg_zero = basic_sounding_qc(
            &[1000.0, 900.0],
            &[0.0, 100.0],
            &[20.0, 10.0],
            &[15.0, 5.0],
            &[-0.0, 180.0],
            &[-0.0, 20.0],
            Some(-0.0),
        )
        .unwrap();
        assert_eq!(res_neg_zero.issues, vec!["insufficient_height"]);
        assert_eq!(res_neg_zero.valid_level_count, 1);

        // Extreme finite pressure/height first levels (f64::MAX / f64::MIN).
        let res_extremes = basic_sounding_qc(
            &[f64::MAX, 500.0],
            &[f64::MIN, 500.0],
            &[-273.149, 10.0],
            &[-273.149, 5.0],
            &[0.0, 360.0],
            &[0.0, 10.0],
            Some(MISSING),
        )
        .unwrap();
        assert!(res_extremes.valid);
        assert_eq!(res_extremes.valid_level_count, 2);
    }
}
