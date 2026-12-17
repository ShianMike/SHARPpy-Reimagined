//! SHARPpy display layers: one-hPa pressure-weighted means and endpoint shear.

use crate::interpolation::PreparedInterpolation;

pub(crate) type Vector = [Option<f64>; 2];

/// MMP compares every reported low-level endpoint with every upper endpoint.
/// Retain the reference square/sum/sqrt arithmetic and reject overflowing
/// magnitudes; hypot would silently change that missing-value behavior.
pub(crate) fn maximum_bulk_shear(lower: [&[f64]; 2], upper: [&[f64]; 2]) -> Option<f64> {
    let mut maximum = None;
    for (&lower_u, &lower_v) in lower[0].iter().zip(lower[1]) {
        for (&upper_u, &upper_v) in upper[0].iter().zip(upper[1]) {
            let du = upper_u - lower_u;
            let dv = upper_v - lower_v;
            let magnitude = (du * du + dv * dv).sqrt();
            if magnitude.is_finite() && maximum.is_none_or(|value| magnitude > value) {
                maximum = Some(magnitude);
            }
        }
    }
    maximum
}

pub(crate) struct WindLayer {
    pub mean: Vector,
    pub shear: Vector,
}

pub(crate) struct WindProfile {
    height_to_logp: PreparedInterpolation,
    logp_to_u: PreparedInterpolation,
    logp_to_v: PreparedInterpolation,
    has_wind: bool,
}

impl WindProfile {
    pub fn new(columns: [Vec<f64>; 4], has_wind: bool) -> Result<Self, String> {
        let [height, mut logp, mut u, mut v] = columns;
        let height_to_logp = PreparedInterpolation::new(&height, &logp, None)?;
        // SHARPpy reverses pressure columns, including the order of equal levels.
        logp.reverse();
        u.reverse();
        v.reverse();
        Ok(Self {
            height_to_logp,
            logp_to_u: PreparedInterpolation::new(&logp, &u, None)?,
            logp_to_v: PreparedInterpolation::new(&logp, &v, None)?,
            has_wind,
        })
    }

    pub fn pressure(&self, height: Option<f64>) -> Option<f64> {
        let pressure = self.height_to_logp.scalar_sharppy(height?, true);
        pressure.is_finite().then_some(pressure)
    }

    #[inline]
    fn components_at_logp(&self, logp: f64) -> Vector {
        if !self.has_wind {
            return [None; 2];
        }
        [&self.logp_to_u, &self.logp_to_v].map(|series| {
            let value = series.scalar_sharppy(logp, false);
            value.is_finite().then_some(value)
        })
    }

    pub fn components(&self, pressure: Option<f64>) -> Vector {
        let Some(pressure) = pressure else {
            return [None; 2];
        };
        self.components_at_logp(pressure.log10())
    }

    #[cfg(test)]
    pub fn layer(&self, bottom: Option<f64>, top: Option<f64>) -> Result<WindLayer, String> {
        let mut result = WindLayer {
            mean: [None; 2],
            shear: [None; 2],
        };
        let (Some(bottom), Some(top)) = (bottom, top) else {
            return Ok(result);
        };
        if !self.has_wind {
            return Ok(result);
        }
        let lower = self.components_at_logp(bottom.log10());
        let upper = self.components_at_logp(top.log10());
        result.shear = [0, 1].map(|i| upper[i].zip(lower[i]).map(|(a, b)| a - b));
        // np.arange(bottom, top - 1, -1) can sample beyond a fractional top.
        let count = ((top - 1.0 - bottom) / -1.0).ceil().max(0.0);
        if !bottom.is_finite() || !top.is_finite() || count > 1_000_000.0 {
            return Err("wind layer has invalid or excessive pressure samples".into());
        }
        if count == 0.0 {
            result.mean = [Some(f64::NAN); 2];
            return Ok(result);
        }
        let step = (bottom - 1.0) - bottom;
        let mut sums = [0.0; 2];
        let mut weights = [0.0; 2];
        for index in 0..count as usize {
            let pressure = bottom + index as f64 * step;
            for (component, value) in self
                .components_at_logp(pressure.log10())
                .into_iter()
                .enumerate()
            {
                if let Some(value) = value {
                    sums[component] += value * pressure;
                    weights[component] += pressure;
                }
            }
        }
        result.mean = [0, 1].map(|i| (weights[i] != 0.0).then(|| sums[i] / weights[i]));
        Ok(result)
    }

    pub(crate) fn layers(
        &self,
        bounds: &[(Option<f64>, Option<f64>)],
    ) -> Result<Vec<WindLayer>, String> {
        let mut results: Vec<_> = (0..bounds.len())
            .map(|_| WindLayer {
                mean: [None; 2],
                shear: [None; 2],
            })
            .collect();
        if !self.has_wind {
            return Ok(results);
        }
        let mut entries: Vec<(u64, usize, usize, f64, f64)> = Vec::with_capacity(bounds.len());
        for (idx, &(bottom, top)) in bounds.iter().enumerate() {
            let (Some(bottom), Some(top)) = (bottom, top) else {
                continue;
            };
            let count = ((top - 1.0 - bottom) / -1.0).ceil().max(0.0);
            if !bottom.is_finite() || !top.is_finite() || count > 1_000_000.0 {
                return Err("wind layer has invalid or excessive pressure samples".into());
            }
            entries.push((bottom.to_bits(), count as usize, idx, bottom, top));
        }
        entries.sort_unstable_by_key(|&(bits, count, ..)| (bits, count));
        let mut pos = 0;
        while pos < entries.len() {
            let (bits, _, _, bottom, _) = entries[pos];
            let mut end = pos + 1;
            while end < entries.len() && entries[end].0 == bits {
                end += 1;
            }
            let lower = self.components_at_logp(bottom.log10());
            for &(_, count, idx, _, top) in &entries[pos..end] {
                let upper = self.components_at_logp(top.log10());
                results[idx].shear = [0, 1].map(|i| upper[i].zip(lower[i]).map(|(a, b)| a - b));
                if count == 0 {
                    results[idx].mean = [Some(f64::NAN); 2];
                }
            }
            let max_n = entries[end - 1].1;
            if max_n > 0 {
                let step = (bottom - 1.0) - bottom;
                let mut sums = [0.0; 2];
                let mut weights = [0.0; 2];
                let mut cursor = pos;
                while cursor < end && entries[cursor].1 == 0 {
                    cursor += 1;
                }
                for index in 0..max_n {
                    let pressure = bottom + index as f64 * step;
                    let values = self.components_at_logp(pressure.log10());
                    for component in 0..2 {
                        if let Some(value) = values[component] {
                            sums[component] += value * pressure;
                            weights[component] += pressure;
                        }
                    }
                    let prefix_len = index + 1;
                    while cursor < end && entries[cursor].1 == prefix_len {
                        let idx = entries[cursor].2;
                        results[idx].mean =
                            [0, 1].map(|i| (weights[i] != 0.0).then(|| sums[i] / weights[i]));
                        cursor += 1;
                    }
                }
            }
            pos = end;
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximum_shear_preserves_component_gaps_zero_and_overflow() {
        assert_eq!(
            maximum_bulk_shear([&[0., 10.], &[0., 20.]], [&[3., 40.], &[4., 60.]]),
            Some(5200_f64.sqrt())
        );
        assert_eq!(maximum_bulk_shear([&[0.], &[0.]], [&[0.], &[0.]]), Some(0.));
        assert_eq!(maximum_bulk_shear([&[], &[]], [&[1.], &[2.]]), None);
        assert_eq!(
            maximum_bulk_shear([&[f64::NAN], &[0.]], [&[1.], &[2.]]),
            None
        );
        assert_eq!(
            maximum_bulk_shear([&[0.], &[f64::INFINITY]], [&[1.], &[2.]]),
            None
        );
        assert_eq!(
            maximum_bulk_shear([&[0.], &[0.]], [&[1e200], &[1e200]]),
            None
        );
        assert_eq!(
            maximum_bulk_shear([&[0., 4.], &[0., f64::NAN]], [&[3., f64::NAN], &[4., 100.]]),
            Some(5.)
        );
    }

    #[test]
    fn single_pressure_means_calm_and_missing_winds_keep_their_meanings() {
        let profile = WindProfile::new(
            [&[0., 6000.][..], &[3., 2.], &[0., 0.], &[0., 0.]].map(Vec::from),
            true,
        )
        .unwrap();
        let layer = profile.layer(Some(1000.), Some(1000.)).unwrap();
        assert_eq!(layer.mean, [Some(0.), Some(0.)]);
        assert_eq!(layer.shear, [Some(0.), Some(0.)]);
        assert!(profile
            .layer(Some(500.), Some(501.))
            .unwrap()
            .mean
            .into_iter()
            .all(|value| value.unwrap().is_nan()));
        assert_eq!(profile.layer(None, Some(500.)).unwrap().mean, [None; 2]);
        let missing = WindProfile::new(
            [&[0., 6000.][..], &[3., 2.], &[0., 0.], &[0., 0.]].map(Vec::from),
            false,
        )
        .unwrap();
        assert_eq!(
            missing.layer(Some(1000.), Some(500.)).unwrap().mean,
            [None; 2]
        );
        assert_eq!(missing.components(Some(1000.)), [None; 2]);
    }

    #[test]
    fn gaps_keep_independent_component_weights_and_bounds_remain_bounded() {
        let profile = WindProfile::new(
            [
                &[0., 3000., 6000.],
                &[3., 2.7, 2.4],
                &[0., f64::NAN, 60.],
                &[10., 20., 30.],
            ]
            .map(Vec::from),
            true,
        )
        .unwrap();
        let at_middle = profile.components(Some(10.0f64.powf(2.7)));
        assert!((at_middle[0].unwrap() - 30.).abs() < 1e-12);
        assert_eq!(at_middle[1], Some(20.));
        let beyond = profile.layer(Some(1100.), Some(1050.)).unwrap();
        assert_eq!(beyond.mean, [None; 2]);
        assert_eq!(beyond.shear, [None; 2]);
        assert!(profile.layer(Some(f64::NAN), Some(500.)).is_err());
        assert!(profile.layer(Some(1e20), Some(1.)).is_err());
        assert!(
            WindProfile::new([&[0.][..], &[3., 2.], &[0.], &[0.]].map(Vec::from), true).is_err()
        );
    }

    #[test]
    fn published_profile_layers_match_the_reference_sampling_and_weights() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("wind_layers_reference.json")).unwrap();
        let column = |name: &str| {
            fixture[name]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap_or(f64::NAN))
                .collect::<Vec<_>>()
        };
        let columns = ["hght", "logp", "u", "v"].map(column);
        let profile = WindProfile::new(columns, true).unwrap();
        for row in fixture["layers"].as_array().unwrap() {
            let bounds = row["bounds"].as_array().unwrap();
            let actual = profile
                .layer(bounds[0].as_f64(), bounds[1].as_f64())
                .unwrap();
            for (name, values) in [("mean", actual.mean), ("shear", actual.shear)] {
                for (value, expected) in values.into_iter().zip(row[name].as_array().unwrap()) {
                    match (value, expected.as_f64()) {
                        (Some(value), Some(expected)) => assert!(
                            (value - expected).abs() < 1e-10,
                            "{name}: {value} vs {expected}"
                        ),
                        (None, None) => {}
                        pair => panic!("{name}: {pair:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn repeated_pressure_levels_keep_the_reversed_reference_tie_order() {
        let profile = WindProfile::new(
            [
                &[0., 2000., 2000., 6000.][..],
                &[3., 2.8, 2.8, 2.4],
                &[10., 20., 99., 40.],
                &[0., 0., 0., 0.],
            ]
            .map(Vec::from),
            true,
        )
        .unwrap();
        assert_eq!(
            profile.components(Some(10.0f64.powf(2.8))),
            [Some(20.), Some(0.)]
        );
        assert!((profile.components(Some(10.0f64.powf(2.6)))[0].unwrap() - 69.5).abs() < 1e-10);
    }

    #[test]
    fn batched_layers_match_single_layer_calls_bit_for_bit() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("wind_layers_reference.json")).unwrap();
        let column = |name: &str| {
            fixture[name]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap_or(f64::NAN))
                .collect::<Vec<_>>()
        };
        let profile = WindProfile::new(["hght", "logp", "u", "v"].map(column), true).unwrap();
        let mut bounds: Vec<(Option<f64>, Option<f64>)> = fixture["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let b = row["bounds"].as_array().unwrap();
                (b[0].as_f64(), b[1].as_f64())
            })
            .collect();
        bounds.push((Some(500.), Some(501.))); // count == 0
        bounds.push((Some(-0.0), Some(-1.0)));
        bounds.push((Some(0.0), Some(-1.0)));
        bounds.push((None, Some(500.)));
        let batched = profile.layers(&bounds).unwrap();
        assert_eq!(batched.len(), bounds.len());
        for (idx, &(b, t)) in bounds.iter().enumerate() {
            let expected = profile.layer(b, t).unwrap();
            assert_eq!(
                batched[idx].mean.map(|v| v.map(f64::to_bits)),
                expected.mean.map(|v| v.map(f64::to_bits)),
                "mean mismatch at {idx} ({b:?}, {t:?})"
            );
            assert_eq!(
                batched[idx].shear.map(|v| v.map(f64::to_bits)),
                expected.shear.map(|v| v.map(f64::to_bits)),
                "shear mismatch at {idx} ({b:?}, {t:?})"
            );
        }
        // `!has_wind` ignores invalid bounds, matching `layer`.
        let no_wind = WindProfile::new(
            [&[0., 6000.][..], &[3., 2.], &[0., 0.], &[0., 0.]].map(Vec::from),
            false,
        )
        .unwrap();
        let no_wind_res = no_wind.layers(&[(Some(f64::NAN), Some(500.))]).unwrap();
        assert_eq!(no_wind_res[0].mean, [None; 2]);
        assert!(profile.layers(&[(Some(f64::NAN), Some(500.))]).is_err());
    }
}
