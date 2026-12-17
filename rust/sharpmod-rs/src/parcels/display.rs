//! SharpTab display diagnostics, retaining its pressure-grid and mask conventions.
use super::{mix_ratio, vapor_pressure};
use crate::interpolation::PreparedInterpolation;
pub(crate) struct Display {
    pub pressure: Vec<f64>,
    pub height: Vec<f64>,
    pub surface: usize,
    fields: [PreparedInterpolation; 6], // height, T, Td, Tv, u, v at log(p)
    height_pressure: PreparedInterpolation,
}
impl Display {
    pub fn new(columns: &[Vec<f64>], surface: usize, missing: Option<f64>) -> Result<Self, String> {
        let p = &columns[0];
        if surface >= p.len() || columns.iter().any(|c| c.len() != p.len()) {
            return Err("thermodynamic display profile columns disagree".into());
        }
        let logp: Vec<_> = p
            .iter()
            .map(|&v| {
                if super::is_missing(v, missing) {
                    f64::NAN
                } else {
                    v.log10()
                }
            })
            .collect();
        let rev_logp: Vec<_> = logp.iter().copied().rev().collect();
        let mut rev_col = Vec::with_capacity(p.len());
        let mut prepared = Vec::with_capacity(columns.len().saturating_sub(1));
        for c in &columns[1..] {
            // SharpTab reverses pressure coordinates; reverse duplicate ties too.
            rev_col.clear();
            rev_col.extend(c.iter().copied().rev());
            prepared.push(PreparedInterpolation::new(&rev_logp, &rev_col, missing)?);
        }
        Ok(Self {
            pressure: p.clone(),
            height: columns[1].clone(),
            surface,
            fields: prepared
                .try_into()
                .map_err(|_| "thermodynamic display requires seven columns")?,
            height_pressure: PreparedInterpolation::new(&columns[1], &logp, missing)?,
        })
    }
    fn at_logp(&self, field: usize, logp: f64) -> f64 {
        self.fields[field].scalar_sharppy(logp, false)
    }
    pub fn at(&self, field: usize, p: f64) -> f64 {
        self.at_logp(field, p.log10())
    }
    pub fn pressure_at(&self, agl: f64) -> f64 {
        self.height_pressure
            .scalar_sharppy(self.height[self.surface] + agl, true)
    }
    pub fn lapse(&self, lower: f64, upper: f64, pressure: bool) -> f64 {
        let (p1, p2, z1, z2) = if pressure {
            (lower, upper, self.at(0, lower), self.at(0, upper))
        } else {
            (
                self.pressure_at(lower),
                self.pressure_at(upper),
                lower,
                upper,
            )
        };
        (self.at(3, p2) - self.at(3, p1)) / (z2 - z1) * -1000.
    }
    fn samples(bottom: f64, top: f64) -> impl Iterator<Item = f64> {
        let n = if bottom.is_finite() && top.is_finite() && bottom >= top {
            (bottom - top + 1.).ceil().min(20_000.) as usize
        } else {
            0
        };
        (0..n).map(move |i| bottom - i as f64)
    }
    pub fn mean_wind(&self, bottom: f64, top: f64) -> [f64; 2] {
        let mut sum = [0.; 2];
        let mut weights = [0.; 2];
        for p in Self::samples(bottom, top) {
            let lp = p.log10();
            for i in 0..2 {
                let v = self.at_logp(4 + i, lp);
                if v.is_finite() {
                    sum[i] += v * p;
                    weights[i] += p;
                }
            }
        }
        [0, 1].map(|i| sum[i] / weights[i])
    }
    pub fn humidity(&self, mut bottom: f64, top: f64) -> f64 {
        if !self.at(1, bottom).is_finite() {
            bottom = self.pressure[self.surface];
        }
        if !self.at(1, top).is_finite() {
            return f64::NAN;
        }
        let mut sum = 0.;
        let mut weights = 0.;
        for p in Self::samples(bottom, top) {
            let lp = p.log10();
            let rh =
                100. * vapor_pressure(self.at_logp(2, lp)) / vapor_pressure(self.at_logp(1, lp));
            if rh.is_finite() {
                sum += p * rh;
                weights += p;
            }
        }
        sum / weights
    }
    pub fn water(&self) -> f64 {
        let bottom = self.pressure[self.surface];
        let top = 400_f64.max(*self.pressure.last().unwrap());
        let mut previous: Option<(f64, f64)> = None;
        let mut sum = 0.;
        let mut count = 0;
        for p in Self::samples(bottom, top) {
            let w = mix_ratio(p, self.at(2, p));
            if let Some((old_p, old_w)) = previous {
                let value = (old_w + w) * 0.5 * (old_p - p) * 0.00040173;
                if value.is_finite() {
                    sum += value;
                    count += 1;
                }
            }
            previous = Some((p, w));
        }
        if count == 0 {
            f64::NAN
        } else {
            sum
        }
    }
    pub fn maximum_lapse(&self) -> [f64; 3] {
        let mut best = [f64::NAN; 3];
        for i in 0..9 {
            let lower = 2000. + i as f64 * 250.;
            let p1 = self.pressure_at(lower);
            let p2 = self.pressure_at(lower + 2000.);
            let rate = (self.at(3, p2) - self.at(3, p1)) * -0.5;
            if rate.is_finite() && (!best[0].is_finite() || rate > best[0]) {
                best = [rate, p1, p2];
            }
        }
        best
    }
    pub fn max_temp(&self) -> f64 {
        let sfc = self.pressure[self.surface];
        let p = sfc - 100.;
        ((self.at(1, p) + 275.15) * (sfc / p).powf(super::ROCP) - 273.15) * 1.8 + 32.
    }
    pub fn advection(
        &self,
        latitude: Option<f64>,
        winds: bool,
    ) -> Option<(Vec<f64>, Vec<[f64; 2]>)> {
        if !winds || self.pressure.iter().all(|p| *p <= 100.) {
            return None;
        }
        let top = *self.pressure.iter().rfind(|&&p| p >= 100.)?;
        let bottom = self.pressure[self.surface];
        let count = ((bottom - top) / 100.).ceil().max(0.) as usize;
        let mut values = Vec::with_capacity(count.saturating_sub(1));
        let mut bounds = Vec::with_capacity(values.capacity());
        let multiplier = latitude.unwrap_or(f64::NAN).to_radians().sin()
            * (4. * std::f64::consts::PI / 86164.)
            / 9.81
            * std::f64::consts::PI
            / 180.;
        if count > 1 {
            let endpoint = |p: f64| {
                let lp = p.log10();
                let z = self.at_logp(0, lp);
                let temp = self.at_logp(1, lp);
                let dir = (270. - self.at_logp(5, lp).atan2(self.at_logp(4, lp)).to_degrees())
                    .rem_euclid(360.);
                (z, temp, dir)
            };
            let mut prev = endpoint(bottom - 0. * 100.);
            for i in 1..count {
                let b = bottom - (i - 1) as f64 * 100.;
                let t = bottom - i as f64 * 100.;
                let [u, v] = self.mean_wind(b, t);
                let speed = u.hypot(v) * 0.514444;
                let curr = endpoint(t);
                let theta = (curr.2 + 180. - prev.2).rem_euclid(360.) - 180.;
                let avg = (curr.1 + prev.1 + 546.3) * 2.;
                values.push(multiplier * speed.powi(2) * avg * theta / (curr.0 - prev.0) * 3600.);
                bounds.push([b, t]);
                prev = curr;
            }
        }
        Some((values, bounds))
    }
    pub fn freezing_height(&self, temperature: &[f64]) -> f64 {
        let mut prev: Option<(f64, f64)> = None;
        let mut first_crossing: Option<(f64, f64, f64, f64)> = None;
        for (p, t) in self
            .pressure
            .iter()
            .copied()
            .zip(temperature.iter().copied())
            .filter(|(p, t)| p.is_finite() && t.is_finite())
        {
            if t == 0. {
                return self.at(0, p);
            }
            if first_crossing.is_none() {
                if let Some((p1, t1)) = prev {
                    if t1 * t < 0. {
                        first_crossing = Some((p1, t1, p, t));
                    }
                }
            }
            prev = Some((p, t));
        }
        if let Some((p1, t1, p2, t2)) = first_crossing {
            let lp2 = p2.log10();
            let pressure = 10_f64.powf(lp2 + (p1.log10() - lp2) * (0. - t2) / (t1 - t2));
            return self.at(0, pressure);
        }
        f64::NAN
    }
    pub fn mmp(&self, mucape: f64, winds: bool, inputs: [Option<f64>; 2]) -> Option<f64> {
        if !mucape.is_finite() || !winds {
            return None;
        }
        let z = self.height[self.surface];
        if !self.height.iter().any(|&h| h - z <= 1000.) {
            return None;
        }
        let mut upper_winds = Vec::new();
        for &upper in self
            .height
            .iter()
            .filter(|&&h| h - z >= 6000. && h - z < 10000.)
        {
            let q = self.height_pressure.scalar_sharppy(upper, true);
            let lq = q.log10();
            let u_q = self.at_logp(4, lq);
            let v_q = self.at_logp(5, lq);
            if u_q.is_finite() && v_q.is_finite() {
                upper_winds.push((u_q, v_q));
            }
        }
        if upper_winds.is_empty() {
            return None;
        }
        let mut shear = f64::NAN;
        for &lower in self.height.iter().filter(|&&h| h - z <= 1000.) {
            let p = self.height_pressure.scalar_sharppy(lower, true);
            let lp = p.log10();
            let u = self.at_logp(4, lp);
            let v = self.at_logp(5, lp);
            if !u.is_finite() || !v.is_finite() {
                continue;
            }
            for &(u_q, v_q) in &upper_winds {
                let s = (u_q - u).hypot(v_q - v);
                if s.is_finite() && (!shear.is_finite() || s > shear) {
                    shear = s;
                }
            }
        }
        if !shear.is_finite() {
            return None;
        }
        let lapse = inputs[0].unwrap_or_else(|| self.lapse(3000., 8000., false));
        if !lapse.is_finite() {
            return None;
        }
        let wind_speed = inputs[1].unwrap_or_else(|| {
            let [u, v] = self.mean_wind(self.pressure_at(3000.), self.pressure_at(12000.));
            u.hypot(v)
        });
        let value = 13.
            - 4.59e-2 * shear * 0.514444
            - 1.16 * lapse
            - 6.17e-4 * mucape
            - 0.17 * wind_speed * 0.514444;
        value.is_finite().then_some(value)
    }
}
pub(crate) fn ship([cape, mut ratio, lapse, mut temp, mut shear, freezing]: [f64; 6]) -> f64 {
    if [cape, ratio, lapse, temp, shear]
        .iter()
        .any(|v| !v.is_finite())
    {
        return f64::NAN;
    }
    shear = shear.clamp(7., 27.);
    ratio = ratio.clamp(11., 13.6);
    temp = temp.min(-5.5);
    let mut value = -(cape * ratio * lapse * temp * shear) / 42_000_000.;
    if cape < 1300. {
        value *= cape / 1300.;
    }
    if lapse < 5.8 {
        value *= lapse / 5.8;
    }
    if freezing < 2400. {
        value *= freezing / 2400.;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_display_columns() -> Vec<Vec<f64>> {
        let n = 40usize;
        let p: Vec<f64> = (0..n).map(|i| 1000. - i as f64 * 22.5).collect();
        let h: Vec<f64> = (0..n).map(|i| i as f64 * 350.).collect();
        let t: Vec<f64> = (0..n)
            .map(|i| match i {
                0..=3 => 24. - i as f64 * 2.5,
                4..=7 => -2. + (i - 4) as f64 * 0.7, // sign crossings around 4..7
                _ => 18. - i as f64 * 2.1,
            })
            .collect();
        let td: Vec<f64> = t
            .iter()
            .enumerate()
            .map(|(i, v)| v - 3. - (i % 4) as f64)
            .collect();
        let tv: Vec<f64> = t
            .iter()
            .enumerate()
            .map(|(i, v)| v + 1.2 - (i % 3) as f64 * 0.1)
            .collect();
        let u: Vec<f64> = (0..n).map(|i| 5. + i as f64 * 1.4).collect();
        let v: Vec<f64> = (0..n)
            .map(|i| -4. + (i as f64 * 0.35).sin() * 20.)
            .collect();
        vec![p, h, t, td, tv, u, v]
    }

    fn ref_advection(
        display: &Display,
        latitude: Option<f64>,
        winds: bool,
    ) -> Option<(Vec<f64>, Vec<[f64; 2]>)> {
        if !winds || display.pressure.iter().all(|p| *p <= 100.) {
            return None;
        }
        let top = *display.pressure.iter().rfind(|&&p| p >= 100.)?;
        let bottom = display.pressure[display.surface];
        let count = ((bottom - top) / 100.).ceil().max(0.) as usize;
        let mut values = Vec::with_capacity(count.saturating_sub(1));
        let mut bounds = Vec::with_capacity(values.capacity());
        let multiplier = latitude.unwrap_or(f64::NAN).to_radians().sin()
            * (4. * std::f64::consts::PI / 86164.)
            / 9.81
            * std::f64::consts::PI
            / 180.;
        for i in 1..count {
            let b = bottom - (i - 1) as f64 * 100.;
            let t = bottom - i as f64 * 100.;
            let [u, v] = display.mean_wind(b, t);
            let speed = u.hypot(v) * 0.514444;
            let direction =
                |p| (270. - display.at(5, p).atan2(display.at(4, p)).to_degrees()).rem_euclid(360.);
            let theta = (direction(t) + 180. - direction(b)).rem_euclid(360.) - 180.;
            let avg = (display.at(1, t) + display.at(1, b) + 546.3) * 2.;
            values.push(
                multiplier * speed.powi(2) * avg * theta / (display.at(0, t) - display.at(0, b))
                    * 3600.,
            );
            bounds.push([b, t]);
        }
        Some((values, bounds))
    }

    fn ref_freezing_height(display: &Display, temperature: &[f64]) -> f64 {
        let points: Vec<_> = display
            .pressure
            .iter()
            .copied()
            .zip(temperature.iter().copied())
            .filter(|(p, t)| p.is_finite() && t.is_finite())
            .collect();
        if let Some(&(p, _)) = points.iter().find(|(_, t)| *t == 0.) {
            return display.at(0, p);
        }
        for pair in points.windows(2) {
            let [(p1, t1), (p2, t2)] = pair else {
                unreachable!()
            };
            if t1 * t2 < 0. {
                let pressure =
                    10_f64.powf(p2.log10() + (p1.log10() - p2.log10()) * (0. - t2) / (t1 - t2));
                return display.at(0, pressure);
            }
        }
        f64::NAN
    }

    fn ref_mmp(
        display: &Display,
        mucape: f64,
        winds: bool,
        inputs: [Option<f64>; 2],
    ) -> Option<f64> {
        if !mucape.is_finite() || !winds {
            return None;
        }
        let z = display.height[display.surface];
        let mut shear = f64::NAN;
        for &lower in display.height.iter().filter(|&&h| h - z <= 1000.) {
            let p = display.height_pressure.scalar_sharppy(lower, true);
            let u = display.at(4, p);
            let v = display.at(5, p);
            for &upper in display
                .height
                .iter()
                .filter(|&&h| h - z >= 6000. && h - z < 10000.)
            {
                let q = display.height_pressure.scalar_sharppy(upper, true);
                let s = (display.at(4, q) - u).hypot(display.at(5, q) - v);
                if s.is_finite() && (!shear.is_finite() || s > shear) {
                    shear = s;
                }
            }
        }
        let lapse = inputs[0].unwrap_or_else(|| display.lapse(3000., 8000., false));
        let [u, v] = display.mean_wind(display.pressure_at(3000.), display.pressure_at(12000.));
        let value = 13.
            - 4.59e-2 * shear * 0.514444
            - 1.16 * lapse
            - 6.17e-4 * mucape
            - 0.17 * inputs[1].unwrap_or_else(|| u.hypot(v)) * 0.514444;
        value.is_finite().then_some(value)
    }

    #[test]
    fn display_diagnostics_match_reference_bit_for_bit() {
        let mut cols = reference_display_columns();
        cols[5][12] = -9999.;
        cols[2][6] = f64::NAN;
        let display = Display::new(&cols, 1, Some(-9999.)).unwrap();
        let (vals, bounds) = display.advection(Some(35.2), true).unwrap();
        let (ref_vals, ref_bounds) = ref_advection(&display, Some(35.2), true).unwrap();
        assert_eq!(bounds, ref_bounds);
        assert_eq!(
            vals.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            ref_vals.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        // Empty advection when count <= 1.
        let shallow_cols: Vec<Vec<f64>> = cols.iter().map(|c| c[..2].to_vec()).collect();
        let shallow = Display::new(&shallow_cols, 0, Some(-9999.)).unwrap();
        let shallow_adv = shallow.advection(Some(40.), true).unwrap();
        assert!(shallow_adv.0.is_empty() && shallow_adv.1.is_empty());
        assert_eq!(
            shallow_adv,
            ref_advection(&shallow, Some(40.), true).unwrap()
        );
        // Freezing height: earlier crossing followed by later exact +0.0 / -0.0 wins exact zero.
        let mut temps = cols[2].clone();
        assert_eq!(
            display.freezing_height(&temps).to_bits(),
            ref_freezing_height(&display, &temps).to_bits()
        );
        temps[15] = -0.0;
        assert_eq!(
            display.freezing_height(&temps).to_bits(),
            ref_freezing_height(&display, &temps).to_bits()
        );
        temps.fill(5.0);
        assert!(display.freezing_height(&temps).is_nan());
        // MMP with standard, overridden, and missing inputs.
        for inputs in [
            [None, None],
            [Some(7.2), None],
            [None, Some(22.5)],
            [Some(f64::NAN), None],
        ] {
            assert_eq!(
                display.mmp(2100., true, inputs).map(f64::to_bits),
                ref_mmp(&display, 2100., true, inputs).map(f64::to_bits)
            );
        }
        assert_eq!(shallow.mmp(2100., true, [None, None]), None);
    }
}
