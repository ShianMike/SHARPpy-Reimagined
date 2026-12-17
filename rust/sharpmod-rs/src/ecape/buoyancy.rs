//! Reference LFC/EL selection and virtual-temperature CAPE for ECAPE only.
//! Adapted from MetPy (BSD-3-Clause); see the repository NOTICE.

use super::thermodynamics::{
    close, lcl, mixing_ratio, parcel_profile_with_lcl, theta_e, virtual_temperature, RD,
};

fn crossings_logp(log_p: &[f64], difference: &[f64], direction: i8) -> Vec<f64> {
    let mut result = Vec::new();
    for i in 0..log_p.len().saturating_sub(1) {
        let a = difference[i];
        let b = difference[i + 1];
        let sign = |value: f64| i8::from(value > 0.) - i8::from(value < 0.);
        if sign(a) == sign(b) || !a.is_finite() || !b.is_finite() {
            continue;
        }
        if direction > 0 && b <= 0. || direction < 0 && b >= 0. {
            continue;
        }
        let intersection = ((b * log_p[i] - a * log_p[i + 1]) / (b - a)).exp();
        if result.last().is_none_or(|last| *last != intersection) {
            result.push(intersection);
        }
    }
    result
}

pub(super) fn lfc_el(
    p: &[f64],
    t: &[f64],
    td: &[f64],
    trace: &[f64],
    bottom_lfc: bool,
) -> Option<(Option<f64>, Option<f64>)> {
    let log_p: Vec<f64> = p.iter().map(|&pres| pres.ln()).collect();
    let delta: Vec<f64> = trace.iter().zip(t).map(|(a, b)| a - b).collect();
    lfc_el_prepared(p, &log_p, t, td[0], trace, &delta, bottom_lfc)
}

fn lfc_el_prepared(
    p: &[f64],
    log_p: &[f64],
    t: &[f64],
    td0: f64,
    trace: &[f64],
    delta: &[f64],
    bottom_lfc: bool,
) -> Option<(Option<f64>, Option<f64>)> {
    // ECAPE supplies Celsius environmental values to lfc's explicit first-point
    // comparison; cape_cin supplies virtual temperatures in kelvin.
    let offset = if bottom_lfc { 0. } else { 273.15 };
    let first = usize::from(close(trace[0] - offset, t[0] - offset));
    let candidates = crossings_logp(&log_p[first..], &delta[first..], 1);
    let (lfc_lcl, _) = lcl(p[0], trace[0], td0)?;
    let chosen_valid = if bottom_lfc {
        candidates.iter().copied().find(|&pres| pres < lfc_lcl)
    } else {
        candidates.iter().copied().rfind(|&pres| pres < lfc_lcl)
    };
    let mut cached_neg_crossings: Option<Vec<f64>> = None;
    let lfc = if let Some(valid_lfc) = chosen_valid {
        Some(valid_lfc)
    } else if candidates.is_empty() {
        p.iter()
            .enumerate()
            .any(|(i, &pres)| pres < lfc_lcl && delta[i] > 0. && !close(trace[i], t[i]))
            .then_some(lfc_lcl)
    } else {
        let neg = crossings_logp(&log_p[1..], &delta[1..], -1);
        let early_el = neg.iter().copied().reduce(f64::min);
        cached_neg_crossings = Some(neg);
        (!early_el.is_some_and(|el| el > lfc_lcl)).then_some(lfc_lcl)
    };
    let el_lcl = if trace[0] == t[0] {
        lfc_lcl
    } else {
        lcl(p[0], t[0], td0)?.0
    };
    let el = if trace[trace.len() - 1] > t[t.len() - 1] {
        None
    } else {
        let neg =
            cached_neg_crossings.unwrap_or_else(|| crossings_logp(&log_p[1..], &delta[1..], -1));
        neg.into_iter().rfind(|&pres| pres < el_lcl)
    };
    Some((lfc, el))
}

fn linear_at(p: &[f64], values: &[f64], target: f64) -> f64 {
    let upper = p.partition_point(|&pressure| pressure >= target);
    if upper == 0 {
        values[0]
    } else if upper == p.len() {
        values[values.len() - 1]
    } else {
        let lo = upper - 1;
        values[lo] + (values[upper] - values[lo]) * (target - p[lo]) / (p[upper] - p[lo])
    }
}

pub(super) fn most_unstable(p: &[f64], t: &[f64], td: &[f64]) -> Option<usize> {
    let target = p[0] - 300.;
    if target < p[p.len() - 1] && !close(target, p[p.len() - 1]) {
        return None;
    }
    let nearest = p
        .iter()
        .min_by(|a, b| (**a - target).abs().total_cmp(&(**b - target).abs()))?;
    let count = p.partition_point(|&pressure| pressure > *nearest || close(pressure, *nearest));
    if count == 0 {
        return None;
    }
    // np.argmax selects the first parcel when theta-e values tie.
    let mut best = 0usize;
    let mut best_te = theta_e(p[0], t[0], td[0]);
    for index in 1..count {
        let te = theta_e(p[index], t[index], td[index]);
        if te > best_te {
            best_te = te;
            best = index;
        }
    }
    Some(best)
}

/// Compute virtual-temperature CAPE from `start` and also return the raw parcel
/// temperature trace when `p[start] == p[0]` so `building_blocks` can reuse it
/// without running a second RK4 integration.
pub(super) fn cape_and_surface_trace(
    p_full: &[f64],
    t_full: &[f64],
    td_full: &[f64],
    start: usize,
) -> Option<(f64, Option<Vec<f64>>)> {
    let (p, t, td) = (&p_full[start..], &t_full[start..], &td_full[start..]);
    let (raw_trace, pl, tl) = parcel_profile_with_lcl(p, t[0], td[0])?;

    // LCL environmental values use linear pressure; intersections use log p.
    let index = p.partition_point(|&pres| pres >= pl);
    let insert_t = linear_at(p, t, pl);
    let insert_td = linear_at(p, td, pl);

    let len = p.len() + 1;
    let mut pressure = Vec::with_capacity(len);
    pressure.extend_from_slice(&p[..index]);
    pressure.push(pl);
    pressure.extend_from_slice(&p[index..]);

    let td0 = if index == 0 { insert_td } else { td[0] };
    let r0 = mixing_ratio(pressure[0], td0);

    let mut log_p = Vec::with_capacity(len);
    let mut env_tv = Vec::with_capacity(len);
    let mut parcel_tv = Vec::with_capacity(len);
    let mut delta = Vec::with_capacity(len);

    let mut push_level = |idx: usize, pres: f64, temp_k: f64, dew_k: f64, parcel_k: f64| {
        let r_parcel = if pres > pl {
            r0
        } else {
            mixing_ratio(pres, parcel_k)
        };
        let p_tv = virtual_temperature(parcel_k, r_parcel);
        let r_env = if idx == 0 {
            r0
        } else {
            mixing_ratio(pres, dew_k)
        };
        let e_tv = virtual_temperature(temp_k, r_env);
        log_p.push(pres.ln());
        parcel_tv.push(p_tv);
        env_tv.push(e_tv);
        delta.push(p_tv - e_tv);
    };

    for k in 0..index {
        push_level(k, p[k], t[k], td[k], raw_trace[k]);
    }
    push_level(index, pl, insert_t, insert_td, tl);
    for k in index..p.len() {
        push_level(k + 1, p[k], t[k], td[k], raw_trace[k]);
    }

    let reusable_trace = (start == 0).then_some(raw_trace);

    let Some((Some(lfc), el)) =
        lfc_el_prepared(&pressure, &log_p, &env_tv, td0, &parcel_tv, &delta, true)
    else {
        return Some((0., reusable_trace));
    };
    let el = el.unwrap_or(pressure[pressure.len() - 1]);
    let mut points: Vec<(f64, f64, f64)> = pressure
        .iter()
        .copied()
        .zip(delta.iter().copied())
        .zip(log_p.iter().copied())
        .map(|((pres, d), lp)| (pres, d, lp))
        .collect();
    points.extend(
        crossings_logp(&log_p[1..], &delta[1..], 0)
            .into_iter()
            .map(|pres| (pres, 0., pres.ln())),
    );
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points.dedup_by(|a, b| (a.0 - b.0).abs() <= 1e-6);
    let selected: Vec<(f64, f64)> = points
        .into_iter()
        .filter(|&(pres, _, _)| (pres < lfc || close(pres, lfc)) && (pres > el || close(pres, el)))
        .map(|(_, d, lp)| (d, lp))
        .collect();
    let area = selected
        .windows(2)
        .map(|pair| (pair[0].0 + pair[1].0) * 0.5 * (pair[1].1 - pair[0].1))
        .sum::<f64>()
        * RD;
    area.is_finite().then_some((area, reusable_trace))
}
