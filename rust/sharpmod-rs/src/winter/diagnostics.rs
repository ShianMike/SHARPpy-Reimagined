//! Profile-derived winter ingredients. Missing coverage stays unavailable.
use super::*;

pub(crate) struct WinterDiagnostics {
    pub source: Option<Level>,
    pub thermal: Vec<Layer>,
    pub ptype: &'static str,
    pub clouds: Vec<Layer>,
    pub pbl: Option<Level>,
    pub wind10: Option<Level>,
    pub pbl_wind: [f64; 2],
    pub dgz_wind: [f64; 2],
    pub gust: f64,
    pub max_wind: f64,
    pub dgz_pw: f64,
    pub oprh: f64,
    pub squall: f64,
    pub inversion: Option<(f64, f64)>,
    pub rh_above: f64,
    pub cloud_omega: f64,
    pub fog: [Option<bool>; 4],
    pub drizzle: [Option<bool>; 5],
}

impl WinterProfile {
    pub fn at_height(&self, z: f64) -> Option<Level> {
        if !z.is_finite() {
            return None;
        }
        self.levels
            .iter()
            .find(|l| (l.z - z).abs() < 0.001)
            .copied()
            .or_else(|| {
                self.levels.windows(2).find_map(|pair| {
                    let (a, b) = (pair[0], pair[1]);
                    (valid_pair(a, b) && a.z < z && z < b.z)
                        .then(|| a.between(b, (z - a.z) / (b.z - a.z)))
                })
            })
    }

    pub fn at_pressure(&self, p: f64) -> Option<Level> {
        self.levels
            .iter()
            .find(|l| (l.p - p).abs() < 0.001)
            .copied()
            .or_else(|| {
                self.levels.windows(2).find_map(|pair| {
                    let (a, b) = (pair[0], pair[1]);
                    (valid_pair(a, b) && a.p > p && p > b.p)
                        .then(|| a.between(b, (p / a.p).ln() / (b.p / a.p).ln()))
                })
            })
    }

    // Include exact endpoints and reject missing/nonmonotonic coordinates;
    // never silently bridge a gap or extrapolate a short profile.
    pub fn section(&self, bottom: f64, top: f64) -> Option<Vec<Level>> {
        if top <= bottom
            || self
                .levels
                .iter()
                .any(|l| !l.z.is_finite() || !l.p.is_finite())
        {
            return None;
        }
        let mut result = vec![self.at_height(bottom)?];
        for pair in self.levels.windows(2) {
            if pair[0].z < top && pair[1].z > bottom && !valid_pair(pair[0], pair[1]) {
                return None;
            }
        }
        result.extend(
            self.levels
                .iter()
                .filter(|l| l.z > bottom && l.z < top)
                .copied(),
        );
        result.push(self.at_height(top)?);
        result
            .windows(2)
            .all(|w| valid_pair(w[0], w[1]))
            .then_some(result)
    }

    // Validate the section contract once and fold adjacent valid level pairs
    // without allocating a temporary `Vec<Level>`.
    fn fold_section_pairs<Acc, F>(
        &self,
        bottom: f64,
        top: f64,
        init: Acc,
        mut step: F,
    ) -> Option<Acc>
    where
        F: FnMut(Acc, Level, Level) -> Acc,
    {
        if bottom.partial_cmp(&top) != Some(std::cmp::Ordering::Less)
            || self
                .levels
                .iter()
                .any(|l| !l.z.is_finite() || !l.p.is_finite())
        {
            return None;
        }
        let start = self.at_height(bottom)?;
        for pair in self.levels.windows(2) {
            if pair[0].z < top && pair[1].z > bottom && !valid_pair(pair[0], pair[1]) {
                return None;
            }
        }
        let end = self.at_height(top)?;
        let mut prev = start;
        let mut acc = init;
        for &level in &self.levels {
            if level.z > bottom && level.z < top {
                if !valid_pair(prev, level) {
                    return None;
                }
                acc = step(acc, prev, level);
                prev = level;
            }
        }
        if !valid_pair(prev, end) {
            return None;
        }
        Some(step(acc, prev, end))
    }

    pub fn mean(&self, bottom: f64, top: f64, value: fn(Level) -> f64) -> f64 {
        self.fold_section_pairs(bottom, top, -0.0_f64, |sum, a, b| {
            sum + (value(a) + value(b)) * 0.5 * (b.z - a.z)
        })
        .map_or(f64::NAN, |sum| sum / (top - bottom))
    }

    pub fn diagnostics(&self, source_p: f64) -> WinterDiagnostics {
        let surface = self.levels[0];
        let source = self.at_pressure(source_p);
        let source_section = source.and_then(|s| self.section(0., s.z));
        let thermal = source_section.as_deref().map_or_else(Vec::new, |levels| {
            let mut result = layers(levels, |l| l.tw, -150., 0., false);
            result.extend(layers(levels, |l| l.tw, 0., 65., false));
            result.retain(|l| l.energy.abs() > 0. && (l.depth() >= 50. || l.energy.abs() >= 1.));
            result.sort_by(|a, b| b.bottom.z.total_cmp(&a.bottom.z));
            result
        });
        let clouds: Vec<_> = layers(&self.levels, |l| l.rhi, 90., f64::MAX, false)
            .into_iter()
            .filter(|l| l.depth() >= 200. && l.bottom.z < 8000.)
            .collect();
        let ptype =
            super::precipitation::phase(self, source, source_section.as_deref(), &clouds, &thermal);
        // SPC/SHARPpy's surface theta-v + 0.5 K definition, interpolated at the crossing.
        let surface_tv = surface.theta_v();
        let threshold = surface_tv + 0.5;
        let mut pbl = None;
        let mut a_tv = surface_tv;
        for pair in self.levels.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if !valid_pair(a, b) || !a_tv.is_finite() {
                break;
            }
            let b_tv = b.theta_v();
            if !b_tv.is_finite() {
                break;
            }
            if a_tv <= threshold && b_tv > threshold {
                pbl = Some(a.between(b, (threshold - a_tv) / (b_tv - a_tv)));
                break;
            }
            a_tv = b_tv;
        }
        let wind10 = self.at_height(10.).filter(|l| l.speed().is_finite());
        let (pbl_wind, gust) = pbl.map_or(([f64::NAN; 2], f64::NAN), |l| {
            let acc = self.fold_section_pairs(
                0.,
                l.z,
                (-0.0_f64, -0.0_f64, true, 0.0_f64, true),
                |(u_sum, v_sum, mut all_finite, mut max_spd, first), a, b| {
                    let dz = b.z - a.z;
                    if first {
                        let s0 = a.speed();
                        if !s0.is_finite() {
                            all_finite = false;
                        } else {
                            max_spd = max_spd.max(s0);
                        }
                    }
                    let s1 = b.speed();
                    if !s1.is_finite() {
                        all_finite = false;
                    } else {
                        max_spd = max_spd.max(s1);
                    }
                    (
                        u_sum + (a.u + b.u) * 0.5 * dz,
                        v_sum + (a.v + b.v) * 0.5 * dz,
                        all_finite,
                        max_spd,
                        false,
                    )
                },
            );
            match acc {
                Some((u_sum, v_sum, all_finite, max_spd, _)) => (
                    [u_sum / l.z, v_sum / l.z],
                    if all_finite { max_spd } else { f64::NAN },
                ),
                None => ([f64::NAN; 2], f64::NAN),
            }
        });
        let mut dgz_depth = -0.0_f64;
        let mut dgz_u_sum = -0.0_f64;
        let mut dgz_v_sum = -0.0_f64;
        let mut dgz_pw = -0.0_f64;
        for l in &self.dgz {
            let depth = l.depth();
            dgz_depth += depth;
            let acc = self.fold_section_pairs(
                l.bottom.z,
                l.top.z,
                (-0.0_f64, -0.0_f64, -0.0_f64, None::<f64>),
                |(u_sum, v_sum, q_sum, prev_q), a, b| {
                    let dz = b.z - a.z;
                    let qa = prev_q.unwrap_or_else(|| a.specific_humidity());
                    let qb = b.specific_humidity();
                    (
                        u_sum + (a.u + b.u) * 0.5 * dz,
                        v_sum + (a.v + b.v) * 0.5 * dz,
                        q_sum + (qa + qb) * 0.5 * (a.p - b.p) * 100. / 9.80665 / 25.4,
                        Some(qb),
                    )
                },
            );
            let (u_mean, v_mean, pw) = match acc {
                Some((u_sum, v_sum, q_sum, _)) => (u_sum / depth, v_sum / depth, q_sum),
                None => (f64::NAN, f64::NAN, f64::NAN),
            };
            dgz_u_sum += u_mean * depth;
            dgz_v_sum += v_mean * depth;
            dgz_pw += pw;
        }
        let dgz_wind = if dgz_depth == 0. {
            [f64::NAN; 2]
        } else {
            [dgz_u_sum / dgz_depth, dgz_v_sum / dgz_depth]
        };
        if self.dgz.is_empty() {
            dgz_pw = f64::NAN;
        }
        let [rh, _, omega] = self.dgz_means();
        let (mean_rh, mean_speed, max_wind, top_2km) = self
            .fold_section_pairs(
                0.,
                2000.,
                (
                    -0.0_f64,
                    -0.0_f64,
                    true,
                    0.0_f64,
                    None::<f64>,
                    None::<Level>,
                ),
                |(rh_sum, spd_sum, mut all_finite, mut max_spd, prev_spd, _), a, b| {
                    let dz = b.z - a.z;
                    let s0 = match prev_spd {
                        Some(s) => s,
                        None => {
                            let s = a.speed();
                            if !s.is_finite() {
                                all_finite = false;
                            } else {
                                max_spd = max_spd.max(s);
                            }
                            s
                        }
                    };
                    let s1 = b.speed();
                    if !s1.is_finite() {
                        all_finite = false;
                    } else {
                        max_spd = max_spd.max(s1);
                    }
                    (
                        rh_sum + (a.rh + b.rh) * 0.5 * dz,
                        spd_sum + (s0 + s1) * 0.5 * dz,
                        all_finite,
                        max_spd,
                        Some(s1),
                        Some(b),
                    )
                },
            )
            .map_or(
                (f64::NAN, f64::NAN, f64::NAN, None),
                |(rh_sum, spd_sum, all_finite, max_spd, _, end)| {
                    (
                        rh_sum / 2000.,
                        spd_sum / 2000.,
                        if all_finite { max_spd } else { f64::NAN },
                        end,
                    )
                },
            );
        let theta_change = top_2km.map_or(f64::NAN, |l| l.theta_e() - surface.theta_e());
        let squall = if [mean_rh, mean_speed, theta_change, surface.tw]
            .iter()
            .all(|v| v.is_finite())
        {
            if surface.tw > 1. {
                0.
            } else {
                ((mean_rh - 60.) / 15.).max(0.)
                    * ((4. - theta_change) / 4.).max(0.)
                    * (mean_speed * 0.514444 / 9.)
            }
        } else {
            f64::NAN
        };
        let inversion = self
            .fold_section_pairs(
                0.,
                1500.,
                (true, None::<Level>),
                |(mut valid_t, mut best), a, b| {
                    if best.is_none() {
                        if !a.t.is_finite() {
                            valid_t = false;
                        }
                        best = Some(a);
                    }
                    if !b.t.is_finite() {
                        valid_t = false;
                    } else if let Some(prev_best) = best {
                        if b.t.total_cmp(&prev_best.t).is_ge() {
                            best = Some(b);
                        }
                    }
                    (valid_t, best)
                },
            )
            .and_then(|(valid_t, best)| {
                if !valid_t {
                    return None;
                }
                let max = best?;
                Some((max.t - surface.t, max.z))
            });
        let cloud = clouds.iter().find(|l| l.bottom.z <= 2000.);
        let rh_above = cloud.map_or(f64::NAN, |l| self.mean(l.top.z, l.top.z + 1000., |l| l.rhi));
        let cloud_omega = cloud.map_or(f64::NAN, |l| self.mean(l.bottom.z, l.top.z, |l| l.omega));
        let finite = |v: f64, test: bool| v.is_finite().then_some(test);
        let moisture_complete = self
            .levels
            .iter()
            .take_while(|l| l.z <= 8000.)
            .all(|l| l.rhi.is_finite());
        let cloud_test =
            |test: fn(&Layer) -> bool| cloud.map(test).or(moisture_complete.then_some(false));
        WinterDiagnostics {
            source,
            thermal,
            ptype,
            pbl,
            wind10,
            pbl_wind,
            dgz_wind,
            gust,
            max_wind,
            dgz_pw,
            oprh: omega * dgz_pw * rh / 100.,
            squall,
            inversion,
            rh_above,
            cloud_omega,
            fog: [
                finite(surface.t, surface.t < 0.),
                finite(surface.rh, surface.rh >= 95.),
                wind10.map(|l| l.speed() <= 6.),
                inversion.map(|(t, _)| t > 0.5),
            ],
            drizzle: [
                finite(surface.tw, surface.tw <= 0.),
                cloud
                    .filter(|l| l.top.z < self.levels.last().unwrap().z)
                    .map(|l| l.top.t > -10.)
                    .or_else(|| (cloud.is_none() && moisture_complete).then_some(false)),
                finite(rh_above, rh_above <= 75.),
                cloud_test(|l| l.depth() >= 500.),
                finite(cloud_omega, cloud_omega < 0.),
            ],
            clouds,
        }
    }
}
