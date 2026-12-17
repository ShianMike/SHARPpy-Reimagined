//! MetPy 1.7 liquid-water conventions, separate from SHARPpy's parcel physics.
//! Adapted from MetPy (BSD-3-Clause); see the repository NOTICE.

pub(super) const RD: f64 = 287.04749097718457;
const RV: f64 = 461.52311572606084;
pub(super) const CP: f64 = 1004.6662184201462;
const CP_V: f64 = 1860.078011865639;
const CP_L: f64 = 4219.400000000001;
pub(super) const LV: f64 = 2500840.;
pub(super) const EPSILON: f64 = 0.6219569100577033;
pub(super) const KAPPA: f64 = 0.28571428571428564;
pub(super) const G: f64 = 9.80665;
const T0: f64 = 273.16;

#[inline]
pub(super) fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-8 + 1e-5 * b.abs()
}

const HEAT_DIFF: f64 = CP_L - CP_V;
const HEAT_DIFF_OVER_RV: f64 = HEAT_DIFF / RV;
const VP_EXP_CONST: f64 = (LV / T0 + HEAT_DIFF) / RV;
const VP_INV_T_COEFF: f64 = (LV + HEAT_DIFF * T0) / RV;

// Pressure is hPa; temperature is kelvin throughout this module.
#[inline]
pub(super) fn vapor_pressure(t: f64) -> f64 {
    if t <= 0.0 {
        return f64::NAN;
    }
    let ln_t0 = T0.ln();
    let inv_t = 1.0 / t;
    6.112 * (HEAT_DIFF_OVER_RV * (ln_t0 - t.ln()) + (VP_EXP_CONST - VP_INV_T_COEFF * inv_t)).exp()
}

#[inline]
pub(super) fn mixing_ratio_from_vapor(p: f64, e: f64) -> f64 {
    if e >= p {
        return f64::NAN;
    }
    EPSILON * e / (p - e)
}

#[inline]
pub(super) fn mixing_ratio(p: f64, td: f64) -> f64 {
    mixing_ratio_from_vapor(p, vapor_pressure(td))
}

#[inline]
pub(super) fn specific_humidity(p: f64, td: f64) -> f64 {
    let r = mixing_ratio(p, td);
    r / (1. + r)
}

#[inline]
pub(super) fn dewpoint_from_humidity(p: f64, q: f64) -> f64 {
    let r = q / (1. - q);
    let log = (p * r / (EPSILON + r) / 6.112).ln();
    273.15 + 243.5 * log / (17.67 - log)
}

#[inline]
pub(crate) fn theta_e(p: f64, t: f64, td: f64) -> f64 {
    let e = vapor_pressure(td);
    if !e.is_finite() || !p.is_finite() || e >= p {
        return f64::NAN;
    }
    let p_dry = p - e;
    let r = EPSILON * e / p_dry;
    let tl = 56. + 1. / (1. / (td - 56.) + (t / td).ln() * (1. / 800.));
    if t == 0.0 {
        return 0.0;
    }
    t * (KAPPA * (1000. / p_dry).ln()
        + 0.28 * r * (t / tl).ln()
        + r * (1. + 0.448 * r) * (3036. / tl - 1.78))
        .exp()
}

#[inline]
pub(super) fn virtual_temperature(t: f64, r: f64) -> f64 {
    t * (r + EPSILON) / (EPSILON * (1. + r))
}

pub(super) fn lcl(p: f64, t: f64, td: f64) -> Option<(f64, f64)> {
    let e_td = vapor_pressure(td);
    let r = mixing_ratio_from_vapor(p, e_td);
    let q = r / (1. + r);
    let heat_ratio = (CP + q * (CP_V - CP)) / (RD + q * (RV - RD));
    let a = heat_ratio + (CP_L - CP_V) / RV;
    let c = -(LV + (CP_L - CP_V) * T0) / (RV * t * a);
    let x = (e_td / vapor_pressure(t)).powf(1. / a) * c * c.exp();
    if !(-1. / std::f64::consts::E..0.).contains(&x) {
        return None;
    }
    // Solve w + ln(-w) = ln(-x) on Lambert W's negative branch.
    let log = (-x).ln();
    let mut w = log - (-log).ln();
    for _ in 0..40 {
        let delta = (w + (-w).ln() - log) / (1. + 1. / w);
        w -= delta;
        if delta.abs() < 1e-13 {
            let tl = c / w * t;
            return Some((p * (tl / t).powf(heat_ratio), tl));
        }
    }
    None
}

#[inline]
fn moist_gradient_at_p(p_hpa: f64, t: f64) -> f64 {
    const LV_EPS: f64 = LV * EPSILON;
    const LV2_EPS2_OVER_RD: f64 = LV * LV * EPSILON * EPSILON / RD;
    if t <= 0.0 {
        return f64::NAN;
    }
    let ln_t0 = T0.ln();
    // Issue `1.0 / t` and `t.ln()` concurrently, then fold `r = EPSILON * e / (p - e)`
    // into numerator and denominator to eliminate two dependent serial divisions per RK4 stage.
    let inv_t = 1.0 / t;
    let ln_t = t.ln();
    let inv_t2 = inv_t * inv_t;
    let e = 6.112
        * (HEAT_DIFF_OVER_RV * (ln_t0 - ln_t) + (VP_EXP_CONST - VP_INV_T_COEFF * inv_t)).exp();
    if e >= p_hpa {
        return f64::NAN;
    }
    let dp = p_hpa - e;
    (RD * t * dp + LV_EPS * e) / (CP * dp + LV2_EPS2_OVER_RD * (e * inv_t2))
}

pub(super) fn parcel_profile_with_lcl(p: &[f64], t: f64, td: f64) -> Option<(Vec<f64>, f64, f64)> {
    let (pl, tl) = lcl(p[0], t, td)?;
    let mut log_p = pl.ln();
    let mut p_cur = pl;
    let initial_moist_t = t * (pl / p[0]).powf(KAPPA);
    let mut moist_t = initial_moist_t;
    let mut trace = Vec::with_capacity(p.len());
    for &pressure in p {
        if pressure >= pl {
            trace.push(t * (pressure / p[0]).powf(KAPPA));
            continue;
        }
        if close(pressure, pl) {
            trace.push(initial_moist_t);
            continue;
        }
        let target = pressure.ln();
        // Scalar RK4 in log-pressure avoids a solver dependency and singular
        // pressure steps near the top. The fixed 0.005 step is validated against
        // MetPy's LSODA result, well inside the existing ECAPE tolerance.
        // Step pressure multiplicatively within each observed interval and
        // resynchronize `p_cur = pressure` at the interval boundary so RK4
        // avoids 4 `exp()` calls per substep without accumulating drift.
        let steps = ((log_p - target) / 0.005).ceil().max(1.) as usize;
        let step = (target - log_p) / steps as f64;
        let half_step = 0.5 * step;
        let half_factor = half_step.exp();
        for _ in 0..steps {
            let p_mid = p_cur * half_factor;
            let p_next = p_mid * half_factor;
            let k1 = moist_gradient_at_p(p_cur, moist_t);
            let k2 = moist_gradient_at_p(p_mid, moist_t + half_step * k1);
            let k3 = moist_gradient_at_p(p_mid, moist_t + half_step * k2);
            let k4 = moist_gradient_at_p(p_next, moist_t + step * k3);
            moist_t += (step / 6.) * (k1 + 2. * (k2 + k3) + k4);
            p_cur = p_next;
        }
        log_p = target;
        p_cur = pressure;
        if !moist_t.is_finite() {
            return None;
        }
        trace.push(moist_t);
    }
    Some((trace, pl, tl))
}

pub(super) fn parcel_profile(p: &[f64], t: f64, td: f64) -> Option<Vec<f64>> {
    parcel_profile_with_lcl(p, t, td).map(|(trace, _, _)| trace)
}
