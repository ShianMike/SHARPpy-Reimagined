//! Area-composite box-mean sounding thermodynamics, wind vectors, and stacking.

use numpy::ndarray::Array2;
use numpy::{IntoPyArray, PyArray1, PyArray2, PyReadonlyArray1};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use rayon::prelude::*;

const MISSING: f64 = -9999.0;
const C1: f64 = 0.0498646455;
const C2: f64 = 2.4082965;
const C3: f64 = 7.07475;
const C4: f64 = 38.9114;
const C5: f64 = 0.0915;
const C6: f64 = 1.2035;
const ZEROCNK: f64 = 273.15;

struct MemberInput {
    pres: Vec<f64>,
    hght: Option<Vec<f64>>,
    tmpc: Option<Vec<f64>>,
    dwpc: Option<Vec<f64>>,
    wdir: Option<Vec<f64>>,
    wspd: Option<Vec<f64>>,
    omeg: Option<Vec<f64>>,
    uwnd: Option<Vec<f64>>,
    vwnd: Option<Vec<f64>>,
    lat: Option<f64>,
    lon: Option<f64>,
}

fn vappres(t: f64) -> f64 {
    let mut pol = t * (1.1112018e-17 + t * -3.0994571e-20);
    pol = t * (2.1874425e-13 + t * (-1.789232e-15 + pol));
    pol = t * (4.3884180e-09 + t * (-2.988388e-11 + pol));
    pol = t * (7.8736169e-05 + t * (-6.111796e-07 + pol));
    pol = 0.99999683 + t * (-9.082695e-03 + pol);
    6.1078 / pol.powi(8)
}

fn mixratio(p: f64, td: f64) -> f64 {
    if !p.is_finite() || p <= 0.0 || !td.is_finite() {
        return f64::NAN;
    }
    let x = 0.02 * (td - 12.5 + 7500.0 / p);
    let wfw = 1.0 + 0.0000045 * p + 0.0014 * x * x;
    let fwesw = wfw * vappres(td);
    let ratio = 621.97 * (fwesw / (p - fwesw));
    if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        f64::NAN
    }
}

fn temp_at_mixrat(w: f64, p: f64) -> f64 {
    if !p.is_finite() || p <= 0.0 || !w.is_finite() || w <= 0.0 {
        return f64::NAN;
    }
    let x = (w * p / (622.0 + w)).log10();
    let t = (10.0_f64.powf(C1 * x + C2) - C3 + C4 * (10.0_f64.powf(C5 * x) - C6).powi(2)) - ZEROCNK;
    if t.is_finite() {
        t
    } else {
        f64::NAN
    }
}

#[cfg(test)]
fn interpolate_log(target_log: &[f64], source_log: &[f64], values: &[f64]) -> Vec<f64> {
    // With complete descending profiles, move one bracket down the ladder
    // as target pressure decreases. Keep the exact lower-to-upper arithmetic
    // even at an interior sample. Irregular profiles use the stable sort below.
    let n = source_log.len();
    if n >= 2
        && source_log[0].is_finite()
        && source_log[n - 1].is_finite()
        && source_log.windows(2).all(|w| w[0] > w[1])
        && values.iter().all(|v| v.is_finite())
        && target_log.windows(2).all(|w| w[0] >= w[1])
        && target_log.first().is_some_and(|t| !t.is_nan())
    {
        let mut i = 0;
        return target_log
            .iter()
            .map(|&t| {
                if t > source_log[0] || t < source_log[n - 1] {
                    return f64::NAN;
                }
                while source_log[i] > t {
                    i += 1;
                }
                if i == 0 {
                    return values[0];
                }
                let (x0, x1) = (source_log[i], source_log[i - 1]);
                let (y0, y1) = (values[i], values[i - 1]);
                y0 + (t - x0) * (y1 - y0) / (x1 - x0)
            })
            .collect();
    }

    interpolate_log_sorted(target_log, source_log, values)
}

fn interpolate_log_sorted(target_log: &[f64], source_log: &[f64], values: &[f64]) -> Vec<f64> {
    let mut pairs: Vec<(f64, f64)> = source_log
        .iter()
        .zip(values.iter())
        .filter(|(s, v)| s.is_finite() && v.is_finite())
        .map(|(&s, &v)| (s, v))
        .collect();
    if pairs.len() < 2 {
        return vec![f64::NAN; target_log.len()];
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    target_log
        .iter()
        .map(|&t| {
            if t < pairs[0].0 || t > pairs[pairs.len() - 1].0 {
                return f64::NAN;
            }
            let idx = pairs.partition_point(|(s, _)| *s <= t);
            if idx == 0 {
                pairs[0].1
            } else if idx >= pairs.len() {
                pairs[pairs.len() - 1].1
            } else {
                let (x0, y0) = pairs[idx - 1];
                let (x1, y1) = pairs[idx];
                if x1 == x0 {
                    y0
                } else {
                    y0 + (t - x0) * (y1 - y0) / (x1 - x0)
                }
            }
        })
        .collect()
}

enum LogBracket {
    Nan,
    First,
    Lerp { idx: usize, dt: f64, dx: f64 },
}

fn interpolate_brackets(brackets: &[LogBracket], values: &[f64]) -> Vec<f64> {
    brackets
        .iter()
        .map(|bracket| match *bracket {
            LogBracket::Nan => f64::NAN,
            LogBracket::First => values[0],
            LogBracket::Lerp { idx, dt, dx } => {
                let y0 = values[idx];
                let y1 = values[idx - 1];
                y0 + dt * (y1 - y0) / dx
            }
        })
        .collect()
}

fn build_desc_brackets(target_log: &[f64], source_log: &[f64]) -> Option<Vec<LogBracket>> {
    let n = source_log.len();
    if n < 2
        || !source_log[0].is_finite()
        || !source_log[n - 1].is_finite()
        || !source_log.windows(2).all(|w| w[0] > w[1])
    {
        return None;
    }
    let mut i = 0;
    let mut brackets = Vec::with_capacity(target_log.len());
    for &t in target_log {
        if t > source_log[0] || t < source_log[n - 1] {
            brackets.push(LogBracket::Nan);
            continue;
        }
        while source_log[i] > t {
            i += 1;
        }
        if i == 0 {
            brackets.push(LogBracket::First);
        } else {
            brackets.push(LogBracket::Lerp {
                idx: i,
                dt: t - source_log[i],
                dx: source_log[i - 1] - source_log[i],
            });
        }
    }
    Some(brackets)
}

fn interpolate_member(m: &MemberInput, target_log: &[f64], target_ordered: bool) -> [Vec<f64>; 6] {
    let source_log: Vec<f64> = m.pres.iter().map(|p| p.log10()).collect();
    let n = m.pres.len();
    let brackets = if target_ordered {
        build_desc_brackets(target_log, &source_log)
    } else {
        None
    };
    let sample = |values: &[f64]| -> Vec<f64> {
        if let Some(ref b) = brackets {
            if values.iter().all(|v| v.is_finite()) {
                return interpolate_brackets(b, values);
            }
        }
        interpolate_log_sorted(target_log, &source_log, values)
    };
    let sample_optional = |opt: &Option<Vec<f64>>| match opt {
        Some(col) if col.len() == n => sample(col),
        _ => vec![f64::NAN; target_log.len()],
    };
    let hght = sample_optional(&m.hght);
    let tmpc = sample_optional(&m.tmpc);
    let omeg = sample_optional(&m.omeg);

    let mixr = match &m.dwpc {
        Some(dwpc) if dwpc.len() == n => {
            let mixr_col: Vec<f64> = m
                .pres
                .iter()
                .zip(dwpc.iter())
                .map(|(&p, &td)| mixratio(p, td))
                .collect();
            sample(&mixr_col)
        }
        _ => vec![f64::NAN; target_log.len()],
    };

    let (u, v) = match (&m.uwnd, &m.vwnd) {
        (Some(u), Some(v)) if u.len() == n && v.len() == n => (sample(u), sample(v)),
        _ => match (&m.wspd, &m.wdir) {
            (Some(spd), Some(dir)) if spd.len() == n && dir.len() == n => {
                let mut u = Vec::with_capacity(n);
                let mut v = Vec::with_capacity(n);
                for (&s, &d) in spd.iter().zip(dir.iter()) {
                    let rad = d.to_radians();
                    u.push(-s * rad.sin());
                    v.push(-s * rad.cos());
                }
                (sample(&u), sample(&v))
            }
            _ => (
                vec![f64::NAN; target_log.len()],
                vec![f64::NAN; target_log.len()],
            ),
        },
    };
    [hght, tmpc, mixr, omeg, u, v]
}

#[inline]
fn mean_if_any(sum: f64, count: i64) -> f64 {
    if count > 0 {
        sum / (count as f64)
    } else {
        f64::NAN
    }
}

fn level_ht_means(stack: &[[Vec<f64>; 6]], level: usize) -> Option<(f64, f64, i64)> {
    let mut h_sum = 0.0;
    let mut h_cnt = 0_i64;
    let mut t_sum = 0.0;
    let mut t_cnt = 0_i64;
    for row in stack {
        let h = row[0][level];
        if h.is_finite() {
            h_sum += h;
            h_cnt += 1;
        }
        let t = row[1][level];
        if t.is_finite() {
            t_sum += t;
            t_cnt += 1;
        }
    }
    if h_cnt <= 0 || t_cnt <= 0 {
        return None;
    }
    let h_mean = h_sum / (h_cnt as f64);
    let t_mean = t_sum / (t_cnt as f64);
    (h_mean.is_finite() && t_mean.is_finite()).then_some((h_mean, t_mean, t_cnt.max(h_cnt)))
}

fn level_remaining_means(stack: &[[Vec<f64>; 6]], level: usize) -> [f64; 4] {
    let mut sums = [0.0; 4];
    let mut cnts = [0_i64; 4];
    for row in stack {
        for field in 0..4 {
            let v = row[field + 2][level];
            if v.is_finite() {
                sums[field] += v;
                cnts[field] += 1;
            }
        }
    }
    [
        mean_if_any(sums[0], cnts[0]),
        mean_if_any(sums[1], cnts[1]),
        mean_if_any(sums[2], cnts[2]),
        mean_if_any(sums[3], cnts[3]),
    ]
}

fn or_missing(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        MISSING
    }
}

fn read_opt_array<'py>(obj: Option<Bound<'py, PyAny>>) -> PyResult<Option<Vec<f64>>> {
    let Some(bound) = obj else {
        return Ok(None);
    };
    if bound.is_none() {
        return Ok(None);
    }
    let arr: PyReadonlyArray1<'py, f64> = bound.extract()?;
    Ok(Some(arr.as_slice()?.to_vec()))
}

type PyBoxMeanResult<'py> = (
    Bound<'py, PyArray2<f64>>,
    Bound<'py, PyArray1<i64>>,
    usize,
    usize,
    usize,
    f64,
    f64,
);

#[pyfunction(signature = (members, lat=None, lon=None))]
fn compute_box_mean<'py>(
    py: Python<'py>,
    members: Vec<Bound<'py, PyAny>>,
    lat: Option<f64>,
    lon: Option<f64>,
) -> PyResult<PyBoxMeanResult<'py>> {
    let mut parsed = Vec::with_capacity(members.len());
    for item in members {
        let pres_arr: PyReadonlyArray1<'py, f64> = item.get_item("pres")?.extract()?;
        let pres = pres_arr.as_slice()?.to_vec();
        let hght = read_opt_array(item.get_item("hght").ok())?;
        let tmpc = read_opt_array(item.get_item("tmpc").ok())?;
        let dwpc = read_opt_array(item.get_item("dwpc").ok())?;
        let wdir = read_opt_array(item.get_item("wdir").ok())?;
        let wspd = read_opt_array(item.get_item("wspd").ok())?;
        let omeg = read_opt_array(item.get_item("omeg").ok())?;
        let uwnd = read_opt_array(item.get_item("uwnd").ok())?;
        let vwnd = read_opt_array(item.get_item("vwnd").ok())?;
        let m_lat: Option<f64> =
            item.get_item("lat")
                .ok()
                .and_then(|v| if v.is_none() { None } else { v.extract().ok() });
        let m_lon: Option<f64> =
            item.get_item("lon")
                .ok()
                .and_then(|v| if v.is_none() { None } else { v.extract().ok() });
        parsed.push(MemberInput {
            pres,
            hght,
            tmpc,
            dwpc,
            wdir,
            wspd,
            omeg,
            uwnd,
            vwnd,
            lat: m_lat,
            lon: m_lon,
        });
    }

    let computed = py
        .detach(move || run_box_mean(parsed, lat, lon))
        .map_err(PyValueError::new_err)?;
    let level_count = computed.pres.len();
    let mut flat = Vec::with_capacity(9 * level_count);
    flat.extend(computed.pres);
    flat.extend(computed.hght);
    flat.extend(computed.tmpc);
    flat.extend(computed.dwpc);
    flat.extend(computed.wdir);
    flat.extend(computed.wspd);
    flat.extend(computed.omeg);
    flat.extend(computed.uwnd);
    flat.extend(computed.vwnd);
    let matrix = Array2::from_shape_vec((9, level_count), flat)
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
    Ok((
        matrix.into_pyarray(py),
        computed.counts.into_pyarray(py),
        computed.trimmed_below,
        computed.trimmed_above,
        computed.clamped_dewpoints,
        computed.lat,
        computed.lon,
    ))
}

struct ComputedMean {
    pres: Vec<f64>,
    hght: Vec<f64>,
    tmpc: Vec<f64>,
    dwpc: Vec<f64>,
    wdir: Vec<f64>,
    wspd: Vec<f64>,
    omeg: Vec<f64>,
    uwnd: Vec<f64>,
    vwnd: Vec<f64>,
    counts: Vec<i64>,
    trimmed_below: usize,
    trimmed_above: usize,
    clamped_dewpoints: usize,
    lat: f64,
    lon: f64,
}

fn run_box_mean(
    members: Vec<MemberInput>,
    lat: Option<f64>,
    lon: Option<f64>,
) -> Result<ComputedMean, String> {
    if members.is_empty() {
        return Err("no members".into());
    }
    if members.iter().any(|m| m.pres.is_empty()) {
        return Err(
            "these soundings share fewer than two pressure levels; the box spans too much terrain to average as one column".into(),
        );
    }
    let scale = lat.map(|v| v.to_radians().cos()).unwrap_or(1.0);
    let ref_idx = members
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let len_cmp = b.pres.len().cmp(&a.pres.len());
            if len_cmp != std::cmp::Ordering::Equal {
                return len_cmp;
            }
            let dist = |m: &MemberInput| -> f64 {
                match (lat, lon, m.lat, m.lon) {
                    (Some(la), Some(lo), Some(mla), Some(mlo)) => {
                        (mla - la).powi(2) + ((mlo - lo) * scale).powi(2)
                    }
                    _ => 0.0,
                }
            };
            dist(a).total_cmp(&dist(b))
        })
        .map(|(i, _)| i)
        .expect("nonempty members");

    let full_ladder = &members[ref_idx].pres;
    let floor = members
        .iter()
        .map(|m| m.pres[0])
        .fold(f64::INFINITY, f64::min);
    let ceiling = members
        .iter()
        .map(|m| *m.pres.last().expect("at least 1 level"))
        .fold(f64::NEG_INFINITY, f64::max);

    let mut ladder = Vec::with_capacity(full_ladder.len());
    let mut trimmed_below = 0;
    let mut trimmed_above = 0;
    for &p in full_ladder {
        if p > floor + 1e-6 {
            trimmed_below += 1;
        } else if p < ceiling - 1e-6 {
            trimmed_above += 1;
        } else {
            ladder.push(p);
        }
    }
    if ladder.len() < 2 {
        return Err(
            "these soundings share fewer than two pressure levels; the box spans too much terrain to average as one column".into(),
        );
    }

    let target_log: Vec<f64> = ladder.iter().map(|p| p.log10()).collect();
    let target_ordered = target_log.windows(2).all(|w| w[0] >= w[1])
        && target_log.first().is_some_and(|t| !t.is_nan());
    // Indexed collection preserves member order for the floating-point sums.
    let columns: Vec<_> = members
        .par_iter()
        .with_min_len(8)
        .map(|m| interpolate_member(m, &target_log, target_ordered))
        .collect();

    let cap = ladder.len();
    let mut keep_p = Vec::with_capacity(cap);
    let mut keep_h = Vec::with_capacity(cap);
    let mut keep_t = Vec::with_capacity(cap);
    let mut keep_td = Vec::with_capacity(cap);
    let mut keep_o = Vec::with_capacity(cap);
    let mut keep_u = Vec::with_capacity(cap);
    let mut keep_v = Vec::with_capacity(cap);
    let mut keep_cnt = Vec::with_capacity(cap);
    let mut clamped_dewpoints = 0;

    for (i, &p) in ladder.iter().enumerate() {
        let Some((h_mean, t_mean, cnt)) = level_ht_means(&columns, i) else {
            continue;
        };
        let [w_mean, o_mean, u_mean, v_mean] = level_remaining_means(&columns, i);
        let mut td = temp_at_mixrat(w_mean, p);
        if td.is_finite() && td > t_mean {
            td = t_mean;
            clamped_dewpoints += 1;
        }
        keep_p.push(p);
        keep_h.push(h_mean);
        keep_t.push(t_mean);
        keep_td.push(td);
        keep_o.push(o_mean);
        keep_u.push(u_mean);
        keep_v.push(v_mean);
        keep_cnt.push(cnt);
    }
    if keep_p.len() < 2 {
        return Err("the averaged column has fewer than two usable levels".into());
    }

    let mut write = 0usize;
    let mut last_p: Option<f64> = None;
    let mut last_h: Option<f64> = None;
    for i in 0..keep_p.len() {
        let p = keep_p[i];
        let h = keep_h[i];
        if let (Some(lp), Some(lh)) = (last_p, last_h) {
            if !(p < lp && h > lh) {
                continue;
            }
        }
        last_p = Some(p);
        last_h = Some(h);
        keep_p[write] = p;
        keep_h[write] = h;
        keep_t[write] = or_missing(keep_t[i]);
        keep_td[write] = or_missing(keep_td[i]);
        keep_o[write] = or_missing(keep_o[i]);
        keep_u[write] = keep_u[i];
        keep_v[write] = keep_v[i];
        keep_cnt[write] = keep_cnt[i];
        write += 1;
    }
    if write < 2 {
        return Err("the averaged column is not vertically ordered after averaging".into());
    }
    keep_p.truncate(write);
    keep_h.truncate(write);
    keep_t.truncate(write);
    keep_td.truncate(write);
    keep_o.truncate(write);
    keep_u.truncate(write);
    keep_v.truncate(write);
    keep_cnt.truncate(write);

    let mut final_wdir = Vec::with_capacity(write);
    let mut final_wspd = Vec::with_capacity(write);
    for i in 0..write {
        let u = keep_u[i];
        let v = keep_v[i];
        if u.is_finite() && v.is_finite() {
            let speed = u.hypot(v);
            let dir = if speed < 1e-6 {
                0.0
            } else {
                ((-u).atan2(-v).to_degrees() + 360.0).rem_euclid(360.0)
            };
            final_wspd.push(speed);
            final_wdir.push(dir);
        } else {
            final_wspd.push(MISSING);
            final_wdir.push(MISSING);
        }
        keep_u[i] = or_missing(u);
        keep_v[i] = or_missing(v);
    }

    let (centre_lat, centre_lon) = match (lat, lon) {
        (Some(la), Some(lo)) => (la, lo),
        _ => {
            let mut lat_sum = -0.0_f64;
            let mut lat_cnt = 0usize;
            let mut sin_sum = -0.0_f64;
            let mut cos_sum = -0.0_f64;
            let mut lon_cnt = 0usize;
            for m in &members {
                if let Some(la) = m.lat {
                    lat_sum += la;
                    lat_cnt += 1;
                }
                if let Some(lo) = m.lon {
                    let rad = lo.to_radians();
                    sin_sum += rad.sin();
                    cos_sum += rad.cos();
                    lon_cnt += 1;
                }
            }
            if lat_cnt == 0 || lon_cnt == 0 {
                return Err(
                    "these soundings carry no coordinates, so the centre of the averaged area is unknown; pass lat and lon".into(),
                );
            }
            let mean_lat = lat_sum / (lat_cnt as f64);
            let mean_lon = (sin_sum.atan2(cos_sum).to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
            (mean_lat, mean_lon)
        }
    };

    Ok(ComputedMean {
        pres: keep_p,
        hght: keep_h,
        tmpc: keep_t,
        dwpc: keep_td,
        wdir: final_wdir,
        wspd: final_wspd,
        omeg: keep_o,
        uwnd: keep_u,
        vwnd: keep_v,
        counts: keep_cnt,
        trimmed_below,
        trimmed_above,
        clamped_dewpoints,
        lat: centre_lat,
        lon: centre_lon,
    })
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(compute_box_mean, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descending_brackets_preserve_endpoints_gaps_and_pressure_ties() {
        let source = [5., 4., 3., 2., 1.];
        let values = [20., 10., -10., -20., -25.];
        let result = interpolate_log(&[6., 5., 4.5, 3., 3., 1., 0.], &source, &values);
        assert!(result[0].is_nan() && result[6].is_nan());
        assert_eq!(result[1..6], [20., 15., -10., -10., -25.]);
        // A missing middle value must use the nearest usable pair.
        assert_eq!(
            interpolate_log(&[4.], &source, &[20., f64::NAN, -10., -20., -25.]),
            [5.]
        );
        assert_eq!(
            interpolate_log(&[4., 5., 3.], &[5., 4., 4., 3.], &[7., 6., 5., 4.]),
            [5., 7., 4.]
        );
    }

    #[test]
    fn averaging_preserves_member_order_and_independent_column_counts() {
        let members = (0..64)
            .map(|i| MemberInput {
                pres: vec![950., 800., 700.],
                hght: Some(vec![0., 1000., 2000.]),
                tmpc: Some(vec![
                    match i {
                        0 => 1e20,
                        1 => -1e20,
                        _ => 1.,
                    },
                    5.,
                    1.,
                ]),
                dwpc: None,
                wdir: None,
                wspd: None,
                omeg: None,
                uwnd: Some(vec![-1., -2., -3.]),
                vwnd: Some(vec![2., 1., 0.]),
                lat: None,
                lon: None,
            })
            .collect();
        let out = run_box_mean(members, Some(35.), Some(-95.)).unwrap();
        assert_eq!(out.tmpc, [62. / 64., 5., 1.]);
        assert_eq!(out.counts, [64, 64, 64]);
        assert_eq!(out.uwnd, [-1., -2., -3.]);
        assert_eq!(out.omeg, [MISSING; 3]);
    }

    #[test]
    fn mixing_ratio_roundtrip_and_clamping() {
        let w = mixratio(1000.0, 20.0);
        assert!((w - 14.955321833573537).abs() < 1e-6);
        let td = temp_at_mixrat(w, 1000.0);
        assert!((td - 20.11753191083676).abs() < 1e-6);

        let m1 = MemberInput {
            pres: vec![1000.0, 500.0],
            hght: Some(vec![100.0, 5500.0]),
            tmpc: Some(vec![20.0, -15.0]),
            dwpc: Some(vec![19.0, -20.0]),
            wdir: Some(vec![350.0, 270.0]),
            wspd: Some(vec![20.0, 40.0]),
            omeg: None,
            uwnd: None,
            vwnd: None,
            lat: Some(35.0),
            lon: Some(-97.0),
        };
        let m2 = MemberInput {
            pres: vec![1000.0, 500.0],
            hght: Some(vec![100.0, 5500.0]),
            tmpc: Some(vec![20.0, -15.0]),
            dwpc: Some(vec![19.0, -20.0]),
            wdir: Some(vec![10.0, 270.0]),
            wspd: Some(vec![20.0, 40.0]),
            omeg: None,
            uwnd: None,
            vwnd: None,
            lat: Some(36.0),
            lon: Some(-97.0),
        };
        let out = run_box_mean(vec![m1, m2], None, None).unwrap();
        assert_eq!(out.pres, vec![1000.0, 500.0]);
        assert!(out.wdir[0] < 0.5 || out.wdir[0] > 359.5);
        assert!((out.lat - 35.5).abs() < 1e-9);
    }

    #[test]
    fn box_mean_handles_empty_member_nan_fallback_and_dewpoint_clamping() {
        let empty = MemberInput {
            pres: vec![],
            hght: None,
            tmpc: None,
            dwpc: None,
            wdir: None,
            wspd: None,
            omeg: None,
            uwnd: None,
            vwnd: None,
            lat: Some(35.0),
            lon: Some(-97.0),
        };
        assert!(run_box_mean(vec![empty], None, None).is_err());

        // Exercise mixed fast-bracket (`tmpc`, `hght`) and fallback (`omeg` with NaN) paths,
        // non-monotonic average height compaction preserving pre-filter `clamped_dewpoints`
        // (only the dropped `700 hPa` level is supersaturated), explicit `omeg` fallback values,
        // direct bracket parity vs `interpolate_log`, and zero-allocation lat/lon averaging.
        let m1 = MemberInput {
            pres: vec![1000.0, 850.0, 700.0],
            hght: Some(vec![100.0, 5000.0, 3000.0]),
            tmpc: Some(vec![20.0, -5.0, -10.0]),
            dwpc: Some(vec![15.0, -10.0, -5.0]),
            wdir: None,
            wspd: None,
            omeg: Some(vec![-0.2, f64::NAN, -0.4]),
            uwnd: Some(vec![5.0, 10.0, 15.0]),
            vwnd: Some(vec![0.0, 5.0, 10.0]),
            lat: Some(34.0),
            lon: Some(-98.0),
        };
        let m2 = MemberInput {
            pres: vec![1000.0, 850.0, 700.0],
            hght: Some(vec![100.0, 5000.0, 3000.0]),
            tmpc: Some(vec![20.0, -5.0, -10.0]),
            dwpc: None,
            wdir: None,
            wspd: None,
            omeg: Some(vec![-0.4, -0.6, -0.8]),
            uwnd: Some(vec![5.0, 10.0, 15.0]),
            vwnd: Some(vec![0.0, 5.0, 10.0]),
            lat: Some(36.0),
            lon: Some(-96.0),
        };
        let out = run_box_mean(vec![m1, m2], None, None).unwrap();
        assert_eq!(out.pres, vec![1000.0, 850.0]);
        assert_eq!(out.clamped_dewpoints, 1);
        assert!((out.omeg[0] - -0.3).abs() < 1e-12);
        let m1_o_850 = -0.4
            + (850.0_f64.log10() - 700.0_f64.log10()) * (-0.2 - -0.4)
                / (1000.0_f64.log10() - 700.0_f64.log10());
        assert!((out.omeg[1] - 0.5 * (m1_o_850 - 0.6)).abs() < 1e-12);
        assert!((out.lat - 35.0).abs() < 1e-9);
        assert!((out.lon - -97.0).abs() < 1e-9);

        let neg_zero = (-0.0_f64).to_bits();
        let make_coord_member = |lat: Option<f64>, lon: Option<f64>| MemberInput {
            pres: vec![1000.0, 500.0],
            hght: Some(vec![100.0, 5500.0]),
            tmpc: Some(vec![20.0, -15.0]),
            dwpc: None,
            wdir: None,
            wspd: None,
            omeg: None,
            uwnd: Some(vec![5.0, 10.0]),
            vwnd: Some(vec![0.0, 5.0]),
            lat,
            lon,
        };
        let all_neg = run_box_mean(
            vec![
                make_coord_member(Some(-0.0), Some(-98.0)),
                make_coord_member(Some(-0.0), Some(-96.0)),
            ],
            None,
            None,
        )
        .unwrap();
        let ref_all_neg: f64 = [-0.0_f64, -0.0_f64].into_iter().sum::<f64>() / 2.0;
        assert_eq!(all_neg.lat.to_bits(), neg_zero);
        assert_eq!(all_neg.lat.to_bits(), ref_all_neg.to_bits());

        let one_neg = run_box_mean(
            vec![
                make_coord_member(Some(-0.0), Some(-0.0)),
                make_coord_member(None, Some(-0.0)),
            ],
            None,
            None,
        )
        .unwrap();
        let (ref_lat, ref_lon) =
            crate::box_mean_rules::circular_centre_core(&[-0.0], &[-0.0, -0.0]).unwrap();
        assert_eq!(one_neg.lat.to_bits(), neg_zero);
        assert_eq!(one_neg.lat.to_bits(), ref_lat.to_bits());
        assert_eq!(one_neg.lon.to_bits(), ref_lon.to_bits());

        let mixed_zero = run_box_mean(
            vec![
                make_coord_member(Some(-0.0), Some(-98.0)),
                make_coord_member(Some(0.0), Some(-96.0)),
            ],
            None,
            None,
        )
        .unwrap();
        let ref_mixed: f64 = [-0.0_f64, 0.0_f64].into_iter().sum::<f64>() / 2.0;
        assert_eq!(mixed_zero.lat.to_bits(), 0.0_f64.to_bits());
        assert_eq!(mixed_zero.lat.to_bits(), ref_mixed.to_bits());

        let target_log = [3.1, 3.0, 2.95, 2.8, 2.8, 2.5, 2.4];
        let source_log = [3.0, 2.9, 2.7, 2.5];
        let vals = [12.0, 4.0, -8.0, -20.0];
        let brackets = build_desc_brackets(&target_log, &source_log).unwrap();
        let got_brackets = interpolate_brackets(&brackets, &vals);
        let expected_log = interpolate_log(&target_log, &source_log, &vals);
        for (a, b) in got_brackets.iter().zip(expected_log.iter()) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
        assert!(build_desc_brackets(&target_log, &[3.0, 3.0, 2.0]).is_none());
        assert!(build_desc_brackets(&target_log, &[3.0, f64::NAN]).is_none());
    }
}
