//! Preserve the cheap CAPE/CIN and heating search used by SHARPpy convective temperature.

use super::{
    dry_lift, is_missing, mix_ratio, temperature_at_mix_ratio, theta, virtual_temperature, Level,
    GRAVITY, MAX_PRESSURE_SPAN,
};
use crate::interpolation::PreparedInterpolation;

pub struct TemperatureSearch<'a> {
    pressure: &'a [f64],
    temperature: &'a [f64],
    levels: Vec<Level>,
    surface: usize,
    missing: Option<f64>,
    fields: [PreparedInterpolation; 4],
}

impl<'a> TemperatureSearch<'a> {
    pub fn new(
        [pressure, height, temperature, dewpoint, environment]: [&'a [f64]; 5],
        surface: usize,
        missing: Option<f64>,
    ) -> Result<Self, String> {
        if [
            height.len(),
            temperature.len(),
            dewpoint.len(),
            environment.len(),
        ]
        .iter()
        .any(|&size| size != pressure.len())
        {
            return Err("convective-temperature profile column lengths differ".into());
        }
        if surface >= pressure.len() {
            return Err("sfc is outside the convective-temperature profile".into());
        }
        let log_pressure: Vec<_> = pressure
            .iter()
            .rev()
            .map(|&p| {
                if is_missing(p, missing) {
                    f64::NAN
                } else {
                    p.log10()
                }
            })
            .collect();
        let [heights, temperatures, dewpoints, virtuals] =
            [height, temperature, dewpoint, environment].map(|values| {
                let values: Vec<_> = values.iter().copied().rev().collect();
                PreparedInterpolation::new(&log_pressure, &values, missing)
            });
        let levels: Vec<Level> = pressure
            .iter()
            .enumerate()
            .map(|(idx, &p)| {
                let valid_p = !is_missing(p, missing) && p > 0.;
                Level::new(
                    if valid_p { p } else { f64::NAN },
                    height[idx],
                    environment[idx],
                )
            })
            .collect();
        Ok(Self {
            pressure,
            temperature,
            levels,
            surface,
            missing,
            fields: [heights?, temperatures?, dewpoints?, virtuals?],
        })
    }

    #[inline]
    fn at_log(&self, field: usize, logp: f64) -> f64 {
        self.fields[field].scalar_sharppy(logp, false)
    }

    #[inline]
    fn at(&self, field: usize, pressure: f64) -> f64 {
        self.at_log(field, pressure.log10())
    }

    /// `cape(..., flag=5, trunc=True)` has a different final layer from parcelx.
    pub fn cape(&self, start: (f64, f64, f64)) -> Option<(f64, f64)> {
        let (p, t, td) = start;
        let top = *self.pressure.last()?;
        let surface_pressure = self.pressure[self.surface];
        let mut bottom = if is_missing(surface_pressure, self.missing) {
            p
        } else {
            surface_pressure.min(p)
        };
        if !p.is_finite()
            || p <= 0.
            || !t.is_finite()
            || !td.is_finite()
            || is_missing(top, self.missing)
            || top <= 0.
            || !bottom.is_finite()
            || bottom <= 0.
            || bottom - top > MAX_PRESSURE_SPAN
        {
            return None;
        }
        let bottom_logp = bottom.log10();
        let top_logp = top.log10();
        let bottom_env = self.at_log(3, bottom_logp);
        let top_env = self.at_log(3, top_logp);
        if !bottom_env.is_finite() || !top_env.is_finite() {
            return None;
        }
        let (lcl_p, lcl_t) = dry_lift(p, t, td);
        if !lcl_p.is_finite() || !lcl_t.is_finite() || lcl_p < top {
            return None;
        }
        let parcel_theta = theta(lcl_p, lcl_t, 1000.);
        let ratio = mix_ratio(p, td);
        let mut negative = 0.;
        let mut next_p = bottom - 1.;
        if next_p > lcl_p - 1. {
            let dry_state = |pressure: f64| {
                let logp = pressure.log10();
                let h = self.at_log(0, logp);
                let env = virtual_temperature(
                    pressure,
                    theta(pressure, self.at_log(1, logp), 1000.),
                    self.at_log(2, logp),
                );
                let parcel = virtual_temperature(
                    pressure,
                    parcel_theta,
                    temperature_at_mix_ratio(ratio, pressure),
                );
                (h, (parcel - env) / (env + 273.15))
            };
            let (mut prev_h, mut prev_def) = dry_state(bottom);
            while next_p > lcl_p - 1. {
                let (next_h, next_def) = dry_state(next_p);
                let energy = GRAVITY * (prev_def + next_def) / 2. * (next_h - prev_h);
                if energy < 0. {
                    negative += energy;
                }
                prev_h = next_h;
                prev_def = next_def;
                next_p -= 1.;
            }
        }
        bottom = bottom.min(lcl_p);
        let first = self
            .pressure
            .iter()
            .position(|&p| !is_missing(p, self.missing) && bottom > p)?;
        let last = self
            .pressure
            .iter()
            .rposition(|&p| !is_missing(p, self.missing) && top < p)?;
        let deficit = |p, t, env| (virtual_temperature(p, t, t) - env) / (env + 273.15);
        let moist_bottom_logp = bottom.log10();
        let mut h1 = self.at_log(0, moist_bottom_logp);
        let env1 = self.at_log(3, moist_bottom_logp);
        let mut t1 = lcl_t;
        let mut level1 = Level::new(bottom, h1, env1);
        let mut def1 = deficit(bottom, t1, env1);
        let mut positive = 0.;
        for i in first..self.pressure.len() {
            let p2 = self.pressure[i];
            if is_missing(p2, self.missing) || is_missing(self.temperature[i], self.missing) {
                continue;
            }
            let level2 = self.levels[i];
            let h2 = level2.height;
            let env2 = level2.env_virtual_temperature;
            let t2 = level1.lift_to(t1, level2);
            let def2 = deficit(p2, t2, env2);
            let energy = GRAVITY * (def1 + def2) / 2. * (h2 - h1);
            if energy > 0. {
                positive += energy;
            } else if p2 > 500. {
                negative += energy;
            }
            (level1, h1, t1, def1) = (level2, h2, t2, def2);
            if p2 <= 500. || i >= last {
                if energy > 0. {
                    positive -= energy;
                } else if p2 > 500. {
                    negative += energy;
                }
                let top_level = self.levels[self.levels.len() - 1];
                let top_t = level2.lift_to(t2, top_level);
                let partial = GRAVITY * (def2 + deficit(top, top_t, top_env)) / 2.
                    * (self.at_log(0, top_logp) - h2);
                if partial > 0. {
                    positive += partial;
                } else if top > 500. {
                    negative += partial;
                }
                if positive == 0. {
                    negative = 0.;
                }
                return Some((positive, negative));
            }
        }
        None
    }

    pub fn mean_mixing_ratio(&self) -> f64 {
        let surface = self.pressure[self.surface];
        if is_missing(surface, self.missing) || !self.at(1, surface - 100.).is_finite() {
            return f64::NAN;
        }
        let (mut sum, mut count) = (0., 0);
        for step in 0..=100 {
            let p = surface - f64::from(step);
            let value = mix_ratio(p, self.at(2, p));
            if value.is_finite() {
                sum += value;
                count += 1;
            }
        }
        sum / f64::from(count)
    }

    pub fn convective_temperature(&self, mean_mixing_ratio: f64) -> Option<f64> {
        let pressure = self.pressure[self.surface];
        let mut temperature = self.temperature[self.surface];
        if is_missing(pressure, self.missing) || is_missing(temperature, self.missing) {
            return None;
        }
        let dewpoint = temperature_at_mix_ratio(mean_mixing_ratio, pressure);
        let (cape, cin) = self.cape((pressure, temperature + 25., dewpoint))?;
        if cape == 0. || !cin.is_finite() || cin < 0. {
            return None;
        }
        let excess = dewpoint - temperature;
        if excess > 0. {
            temperature += excess + 4.;
        }
        for _ in 0..200 {
            let (cape, cin) = self
                .cape((pressure, temperature, dewpoint))
                .unwrap_or((0., f64::NAN));
            if cape != 0. && cin.is_finite() && cin >= 0. {
                return Some(temperature);
            }
            temperature += if cape != 0. && cin < -100. { 2. } else { 0.5 };
        }
        None
    }
}

#[cfg(test)]
mod tests;
