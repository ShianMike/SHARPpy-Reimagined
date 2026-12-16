//! Pressure-integrated Bunkers inflow, matching MetPy's ECAPE convention.

use super::thermodynamics::close;

fn interpolate(x: &[f64], y: &[f64], target: f64) -> f64 {
    let upper = x.partition_point(|&v| v < target);
    if upper == 0 {
        return y[0];
    }
    if upper == x.len() {
        return y[y.len() - 1];
    }
    let lo = upper - 1;
    y[lo] + (y[upper] - y[lo]) * (target - x[lo]) / (x[upper] - x[lo])
}

/// Interpolate `(u, v)` at `target_logp` directly on descending `logp` with
/// identical tie-breaking to `interpolate` on the reversed ascending array.
#[inline]
fn interpolate_uv_descending(logp: &[f64], u: &[f64], v: &[f64], target_logp: f64) -> (f64, f64) {
    let m = logp.len();
    let rev_upper = m - logp.partition_point(|&lp| lp >= target_logp);
    if rev_upper == 0 {
        return (u[m - 1], v[m - 1]);
    }
    if rev_upper == m {
        return (u[0], v[0]);
    }
    let orig_lo = m - rev_upper;
    let orig_upper = orig_lo - 1;
    let num = target_logp - logp[orig_lo];
    let den = logp[orig_upper] - logp[orig_lo];
    (
        u[orig_lo] + (u[orig_upper] - u[orig_lo]) * num / den,
        v[orig_lo] + (v[orig_upper] - v[orig_lo]) * num / den,
    )
}

#[allow(clippy::too_many_arguments)]
fn mean_prepared(
    p: &[f64],
    z: &[f64],
    logp: &[f64],
    u: &[f64],
    v: &[f64],
    bottom: f64,
    top: f64,
    pressures: &mut Vec<f64>,
) -> Option<[f64; 2]> {
    if bottom < z[0] || top > z[z.len() - 1] && !close(top, z[z.len() - 1]) {
        return None;
    }
    let pb = interpolate(z, p, bottom);
    let pt = interpolate(z, p, top);
    pressures.clear();
    pressures.extend(
        p[..logp.len()]
            .iter()
            .copied()
            .filter(|&pres| (pres < pb || close(pres, pb)) && (pres > pt || close(pres, pt))),
    );
    for bound in [pb, pt] {
        if !pressures.iter().any(|&pres| close(bound, pres)) {
            pressures.push(bound);
        }
    }
    pressures.sort_by(|a, b| a.total_cmp(b));
    let span = pressures[pressures.len() - 1] - pressures[0];
    let (mut prev_u, mut prev_v) = interpolate_uv_descending(logp, u, v, pressures[0].ln());
    let mut prev_p = pressures[0];
    let mut sum_u = 0.0;
    let mut sum_v = 0.0;
    for &pres in &pressures[1..] {
        let (cur_u, cur_v) = interpolate_uv_descending(logp, u, v, pres.ln());
        let dp = pres - prev_p;
        sum_u += (prev_u + cur_u) * 0.5 * dp;
        sum_v += (prev_v + cur_v) * 0.5 * dp;
        prev_p = pres;
        prev_u = cur_u;
        prev_v = cur_v;
    }
    Some([sum_u / span, sum_v / span])
}

pub(super) fn storm_relative(p: &[f64], z: &[f64], u: &[f64], v: &[f64]) -> Option<f64> {
    let base = z[0];
    let top_6km = base + 6000.;
    if top_6km > z[z.len() - 1] && !close(top_6km, z[z.len() - 1]) {
        return None;
    }
    // Only levels down to the 6 km pressure bound (plus one bracketing level)
    // can ever be referenced by the 0-6 km, 0-500 m, and 5.5-6 km means.
    let pt_6km = interpolate(z, p, top_6km);
    let active_len = p
        .partition_point(|&pres| pres > pt_6km || close(pres, pt_6km))
        .saturating_add(1)
        .min(p.len())
        .max(1);
    let logp: Vec<f64> = p[..active_len].iter().map(|&pres| pres.ln()).collect();
    let u_sub = &u[..active_len];
    let v_sub = &v[..active_len];
    let mut pressures = Vec::with_capacity(active_len + 2);

    let motion = mean_prepared(p, z, &logp, u_sub, v_sub, base, top_6km, &mut pressures)?;
    let lower = mean_prepared(p, z, &logp, u_sub, v_sub, base, base + 500., &mut pressures)?;
    let upper = mean_prepared(
        p,
        z,
        &logp,
        u_sub,
        v_sub,
        base + 5500.,
        top_6km,
        &mut pressures,
    )?;
    let shear = [upper[0] - lower[0], upper[1] - lower[1]];
    let magnitude = shear[0].hypot(shear[1]);
    let storm = [
        motion[0] + 7.5 * shear[1] / magnitude,
        motion[1] - 7.5 * shear[0] / magnitude,
    ];
    // Reported heights are not guaranteed monotonic on the scalar building-blocks
    // path, so scan the full column to preserve MetPy's 0-1 km layer membership.
    let mut sum = 0.;
    let mut count = 0;
    let top_1km = base + 1000.;
    for i in 0..z.len() {
        if z[i] >= base && z[i] <= top_1km {
            sum += (u[i] - storm[0]).hypot(v[i] - storm[1]);
            count += 1;
        }
    }
    let mean = sum / f64::from(count);
    mean.is_finite().then_some(mean)
}
