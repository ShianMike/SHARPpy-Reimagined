//! Interpolate columns on log pressure, then average conserved moisture and vectors.

use super::{geometry::Bounds, Error, Limits};
use crate::grib::{
    humidity::{dewpoint_from_specific_humidity, specific_humidity_from_dewpoint},
    DecodedPoint,
};
use std::time::{Duration, Instant};

const MISSING: f64 = -9999.0;
const MPS_TO_KNOTS: f64 = 1.94384449;

pub struct Column<'a> {
    pub profile: &'a DecodedPoint,
    pub overlap_area: f64,
    /// Native relative vorticity at above-ground pressure levels, descending.
    pub vorticity: &'a [(f64, f64)],
}

#[derive(Clone, Debug)]
pub struct Coverage {
    pub pressure_hpa: f64,
    pub valid_columns: usize,
    pub fraction: f64,
    pub retained: bool,
}

#[derive(Clone, Debug)]
pub struct Averaged {
    pub profile: DecodedPoint,
    pub selected_columns: usize,
    pub valid_columns: usize,
    pub surface_pressure_hpa: f64,
    pub coverage: Vec<Coverage>,
    pub interpolation_ms: f64,
    pub spatial_ms: f64,
}

#[inline]
fn present(value: f64) -> bool {
    value.is_finite() && value != MISSING
}

impl Column<'_> {
    /// Validate contribution and return level 0's state so it is not recomputed.
    fn check_level0(&self) -> Option<[f64; 6]> {
        if self.overlap_area > 0.0 && self.profile.surface_merged && self.profile.level_count >= 2 {
            self.level(0)
        } else {
            None
        }
    }

    pub(crate) fn contributes(&self) -> bool {
        self.check_level0().is_some()
    }

    /// One complete common-column state: height, temperature, q, u, v, omega.
    fn level(&self, index: usize) -> Option<[f64; 6]> {
        let n = self.profile.level_count;
        let get = |field| self.profile.matrix[field * n + index];
        let values = [get(1), get(2), get(3), get(7), get(8)];
        if !values.iter().copied().all(present) {
            return None;
        }
        let humidity = specific_humidity_from_dewpoint(values[2], get(0));
        if !humidity.is_finite() || !(0.0..1.0).contains(&humidity) {
            return None;
        }
        Some([values[0], values[1], humidity, values[3], values[4], get(6)])
    }

    fn vorticity_at(&self, pressure: f64) -> Option<f64> {
        let index = self.vorticity.partition_point(|value| value.0 > pressure);
        if let Some(&(p, value)) = self.vorticity.get(index) {
            if (p - pressure).abs() < 1.0e-8 {
                return present(value).then_some(value);
            }
        }
        if index == 0 || index == self.vorticity.len() {
            return None;
        }
        let (p_a, a) = self.vorticity[index - 1];
        let (p_b, b) = self.vorticity[index];
        let fraction = (pressure / p_a).ln() / (p_b / p_a).ln();
        (present(a) && present(b)).then_some(a + fraction * (b - a))
    }
}

/// Precomputed per-column level states and log-pressure denominators for the
/// above-common-surface levels, traversed by a monotonic descending cursor.
struct PreparedColumn<'a> {
    column: &'a Column<'a>,
    levels: &'a [f64],
    base_offset: usize,
    states: Vec<Option<[f64; 6]>>,
    ln_p: Vec<f64>,
    dln: Vec<f64>,
    monotonic_descending: bool,
    cursor: usize,
}

impl<'a> PreparedColumn<'a> {
    fn new(column: &'a Column<'a>, level0: [f64; 6], surface: f64) -> Self {
        let n = column.profile.level_count;
        let levels = &column.profile.matrix[..n];
        let monotonic_descending = levels.windows(2).all(|pair| pair[0] >= pair[1]);
        let base_offset = if monotonic_descending {
            levels.partition_point(|&p| p > surface).saturating_sub(1)
        } else {
            0
        };
        let active_len = n - base_offset;
        let mut states = Vec::with_capacity(active_len);
        let mut ln_p = Vec::with_capacity(active_len);
        let mut dln = Vec::with_capacity(active_len);
        for local in 0..active_len {
            let idx = base_offset + local;
            let state = if idx == 0 {
                Some(level0)
            } else {
                column.level(idx)
            };
            states.push(state);
            let p = levels[idx];
            ln_p.push(if p > 0.0 { p.ln() } else { f64::NAN });
            if local == 0 {
                dln.push(f64::NAN);
            } else {
                let p_prev = levels[idx - 1];
                dln.push(if p > 0.0 && p_prev > 0.0 {
                    (p / p_prev).ln()
                } else {
                    f64::NAN
                });
            }
        }
        Self {
            column,
            levels,
            base_offset,
            states,
            ln_p,
            dln,
            monotonic_descending,
            cursor: base_offset,
        }
    }

    #[inline]
    fn at_descending(&mut self, pressure: f64, target_ln_p: f64) -> Option<[f64; 6]> {
        let index = if self.monotonic_descending {
            while self.cursor < self.levels.len() && self.levels[self.cursor] > pressure {
                self.cursor += 1;
            }
            self.cursor
        } else {
            self.levels.partition_point(|value| *value > pressure)
        };
        if self
            .levels
            .get(index)
            .is_some_and(|value| (*value - pressure).abs() < 1.0e-8)
        {
            return self.states[index - self.base_offset];
        }
        if index == 0 || index == self.levels.len() || index <= self.base_offset {
            return None;
        }
        let local = index - self.base_offset;
        let a = self.states[local - 1]?;
        let b = self.states[local]?;
        let fraction = (target_ln_p - self.ln_p[local - 1]) / self.dln[local];
        Some(std::array::from_fn(|field| {
            if present(a[field]) && present(b[field]) {
                a[field] + fraction * (b[field] - a[field])
            } else {
                MISSING
            }
        }))
    }
}

/// The base is the lowest surface pressure, hence above every contributing ground.
/// It is deliberately not an average of incompatible terrain-level measurements.
pub fn aggregate(
    columns: &[Column<'_>],
    bounds: Bounds,
    requested_area: f64,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Averaged, Error> {
    let started = Instant::now();
    let mut interpolation = Duration::ZERO;
    let limits = limits.validate()?;
    if cancelled() {
        return Err(Error::Cancelled);
    }
    if columns.len() > limits.max_columns {
        return Err(Error::Invalid(format!(
            "The box exceeds the {} native-column limit; draw a smaller box",
            limits.max_columns
        )));
    }
    if !requested_area.is_finite() || requested_area <= 0.0 {
        return Err(Error::Invalid(
            "The geographic box has no physical area".into(),
        ));
    }
    if requested_area > limits.max_area_km2 * 1_000_000.0 {
        return Err(Error::Invalid(format!(
            "The box exceeds the {:.0} square-kilometre limit",
            limits.max_area_km2
        )));
    }
    let valid_with_l0: Vec<(&Column<'_>, [f64; 6])> = columns
        .iter()
        .filter_map(|column| column.check_level0().map(|l0| (column, l0)))
        .collect();
    let valid_area: f64 = valid_with_l0
        .iter()
        .map(|(column, _)| column.overlap_area)
        .sum();
    if valid_area / requested_area + 1.0e-8 < limits.minimum_coverage {
        return Err(Error::Data(format!(
            "Only {:.1}% of the box has a verified atmospheric column; at least {:.0}% is required",
            100.0 * valid_area / requested_area,
            100.0 * limits.minimum_coverage
        )));
    }
    let surface = valid_with_l0
        .iter()
        .map(|(column, _)| column.profile.matrix[0])
        .reduce(f64::min)
        .ok_or_else(|| Error::Data("The box contains no valid native model columns".into()))?;
    let mut pressures = vec![surface];
    for &(column, _) in &valid_with_l0 {
        pressures.extend(
            column.profile.matrix[..column.profile.level_count]
                .iter()
                .copied()
                .filter(|pressure| present(*pressure) && *pressure > 0.0 && *pressure < surface),
        );
    }
    pressures.sort_by(|a, b| b.total_cmp(a));
    pressures.dedup_by(|a, b| (*a - *b).abs() < 1.0e-8);

    if cancelled() {
        return Err(Error::Cancelled);
    }
    let prep_started = Instant::now();
    let mut prepared = Vec::with_capacity(valid_with_l0.len());
    for (idx, &(column, level0)) in valid_with_l0.iter().enumerate() {
        if idx > 0 && idx % 16 == 0 && cancelled() {
            return Err(Error::Cancelled);
        }
        prepared.push(PreparedColumn::new(column, level0, surface));
    }
    interpolation += prep_started.elapsed();

    let mut rows = Vec::<[f64; 9]>::with_capacity(pressures.len());
    let mut coverage = Vec::with_capacity(pressures.len());
    let mut surface_vorticity = None;
    let any_vorticity = prepared.iter().any(|col| !col.column.vorticity.is_empty());
    let mut sampled: Vec<(&Column<'_>, [f64; 6])> = Vec::with_capacity(prepared.len());

    for pressure in pressures {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let mut sum = [0.0; 5];
        let mut weight = 0.0;
        let mut omega = (0.0, 0.0);
        let mut vorticity = (0.0, 0.0);
        let mut count = 0;
        sampled.clear();
        let sampling = Instant::now();
        let target_ln_p = pressure.ln();
        for col in &mut prepared {
            if let Some(values) = col.at_descending(pressure, target_ln_p) {
                sampled.push((col.column, values));
            }
        }
        interpolation += sampling.elapsed();
        let need_vorticity = any_vorticity && surface_vorticity.is_none();
        for &(column, values) in &sampled {
            let area = column.overlap_area;
            for field in 0..5 {
                sum[field] += area * values[field];
            }
            weight += area;
            count += 1;
            if present(values[5]) {
                omega.0 += area * values[5];
                omega.1 += area;
            }
            if need_vorticity {
                if let Some(value) = column.vorticity_at(pressure) {
                    vorticity.0 += area * value;
                    vorticity.1 += area;
                }
            }
        }
        let fraction = (weight / requested_area).min(1.0);
        let retained = weight > 0.0 && fraction + 1.0e-8 >= limits.minimum_coverage;
        coverage.push(Coverage {
            pressure_hpa: pressure,
            valid_columns: count,
            fraction,
            retained,
        });
        if !retained {
            if pressure == surface {
                return Err(Error::Data(
                    "The common above-ground surface has insufficient valid coverage".into(),
                ));
            }
            continue;
        }
        let [height, temperature, humidity, u, v] = sum.map(|value| value / weight);
        let dewpoint = dewpoint_from_specific_humidity(humidity, pressure);
        if !dewpoint.is_finite() || dewpoint > temperature + 1.0e-6 {
            return Err(Error::Data(format!(
                "The area mean is supersaturated at {pressure:.1} hPa (temperature {temperature:.3} °C, dew point {dewpoint:.3} °C). Try a smaller area or another forecast hour."
            )));
        }
        if rows.last().is_some_and(|row| height <= row[1]) {
            return Err(Error::Data(
                "Changing valid coverage produced inconsistent mean heights; use a smaller box"
                    .into(),
            ));
        }
        let vertical = if omega.1 / requested_area + 1.0e-8 >= limits.minimum_coverage {
            omega.0 / omega.1
        } else {
            MISSING
        };
        rows.push([
            pressure,
            height,
            temperature,
            dewpoint.min(temperature),
            (270.0 - v.atan2(u).to_degrees()).rem_euclid(360.0),
            u.hypot(v) * MPS_TO_KNOTS,
            vertical,
            u,
            v,
        ]);
        if need_vorticity && vorticity.1 / requested_area + 1.0e-8 >= limits.minimum_coverage {
            surface_vorticity = Some(vorticity.0 / vorticity.1);
        }
    }
    if rows.len() < 2 {
        return Err(Error::Data(
            "Too few common above-ground levels have adequate valid coverage".into(),
        ));
    }
    let level_count = rows.len();
    let (longitude, latitude) = bounds.center();
    Ok(Averaged {
        profile: DecodedPoint {
            matrix: (0..9)
                .flat_map(|field| rows.iter().map(move |row| row[field]))
                .collect(),
            level_count,
            selected_latitude: latitude,
            selected_longitude: longitude,
            surface_relative_vorticity: surface_vorticity,
            surface_merged: true,
            below_ground_levels_removed: valid_with_l0
                .iter()
                .map(|(column, _)| column.profile.below_ground_levels_removed)
                .sum(),
        },
        selected_columns: columns.len(),
        valid_columns: valid_with_l0.len(),
        surface_pressure_hpa: surface,
        coverage,
        interpolation_ms: interpolation.as_secs_f64() * 1000.0,
        spatial_ms: started
            .elapsed()
            .saturating_sub(interpolation)
            .as_secs_f64()
            * 1000.0,
    })
}

#[cfg(test)]
mod science_tests;
#[cfg(test)]
mod tests;
