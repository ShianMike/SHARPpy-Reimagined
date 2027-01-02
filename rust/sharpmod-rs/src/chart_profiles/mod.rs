//! Numerical preparation for the existing height-profile chart widgets.
mod bindings;
mod plot;

pub(crate) use bindings::register;
pub(crate) use plot::{mover_profiles, Sample};

const KTS_TO_MS: f64 = 0.514_444_444_444_444_5;

#[derive(Clone, Copy)]
struct GridSpec {
    maximum: f64,
    step: f64,
}

impl GridSpec {
    fn new(maximum: f64, step: f64) -> Option<Self> {
        (step.is_finite() && maximum > 0. && step > 0.).then_some(Self { maximum, step })
    }

    fn sample(self, top: f64) -> Option<Vec<f64>> {
        let top = top.min(self.maximum);
        if top < self.step {
            return None;
        }
        // Match arange(0, floor(top / step) * step + step * .5, step).
        let stop = (top / self.step).floor() * self.step + self.step * 0.5;
        let count = (stop / self.step).ceil();
        if !count.is_finite() || count > (isize::MAX as usize / size_of::<f64>()) as f64 {
            return None;
        }
        let count = count as usize;
        (count >= 2).then(|| (0..count).map(|i| i as f64 * self.step).collect())
    }
}

struct HeightGrid {
    samples: Vec<f64>,
    agl: Vec<f64>,
    valid: Vec<bool>,
}

fn height_grid(height: &[f64], surface: usize, spec: GridSpec) -> Option<HeightGrid> {
    let base = *height.get(surface)?;
    if !base.is_finite() {
        return None;
    }
    let mut agl = Vec::with_capacity(height.len());
    let mut valid = Vec::with_capacity(height.len());
    let mut usable_count = 0usize;
    let mut top = f64::NEG_INFINITY;
    for &value in height {
        let z = value - base;
        let is_valid = z.is_finite() && z >= 0.;
        agl.push(z);
        valid.push(is_valid);
        if is_valid {
            usable_count += 1;
            top = if usable_count == 1 { z } else { top.max(z) };
        }
    }
    if usable_count < 2 {
        return None;
    }
    Some(HeightGrid {
        samples: spec.sample(top)?,
        agl,
        valid,
    })
}

fn sort_unique(pairs: &mut Vec<(f64, f64)>) {
    // The caller has removed non-finite heights. Stable sorting followed by
    // deduplication keeps the first usable report at each duplicate height,
    // including -0/+0, as argsort(kind="stable") + unique(return_index=True).
    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    pairs.dedup_by(|a, b| a.0 == b.0);
}

#[inline]
fn interp_at(z0: f64, v0: f64, z1: f64, v1: f64, target: f64) -> f64 {
    let slope = (v1 - v0) / (z1 - z0);
    let value = slope * (target - z0) + v0;
    if !value.is_nan() {
        return value;
    }
    // NumPy retries from the upper anchor after indeterminate arithmetic.
    let value = slope * (target - z1) + v1;
    if value.is_nan() && v0 == v1 {
        v0
    } else {
        value
    }
}

#[inline]
fn advance_upper<T>(rows: &[T], coord: impl Fn(&T) -> f64, upper: &mut usize, target: f64) {
    if target < coord(&rows[*upper - 1]) {
        *upper = rows[..*upper - 1].partition_point(|row| coord(row) <= target);
        return;
    }
    if *upper < rows.len() && coord(&rows[*upper]) <= target {
        *upper += 1;
        if *upper < rows.len() && coord(&rows[*upper]) <= target {
            if *upper + 4 < rows.len() && coord(&rows[*upper + 4]) <= target {
                *upper += 5 + rows[*upper + 5..].partition_point(|row| coord(row) <= target);
            } else {
                while *upper < rows.len() && coord(&rows[*upper]) <= target {
                    *upper += 1;
                }
            }
        }
    }
}

fn linear_sample(pairs: &[(f64, f64)], samples: &[f64], clamp: bool) -> Vec<f64> {
    let first = pairs[0];
    let last = pairs[pairs.len() - 1];
    let mut upper = 1usize;
    samples
        .iter()
        .map(|&target| {
            if target.is_nan() {
                return f64::NAN;
            }
            if target < first.0 {
                return if clamp { first.1 } else { f64::NAN };
            }
            if target > last.0 {
                return if clamp { last.1 } else { f64::NAN };
            }
            advance_upper(pairs, |row| row.0, &mut upper, target);
            let (z0, v0) = pairs[upper - 1];
            if z0 == target {
                return v0;
            }
            let (z1, v1) = pairs[upper];
            interp_at(z0, v0, z1, v1, target)
        })
        .collect()
}

fn interpolate(samples: &[f64], agl: &[f64], valid: &[bool], values: &[f64]) -> Option<Vec<f64>> {
    if agl.len() != valid.len() || agl.len() != values.len() {
        return None;
    }
    let mut pairs: Vec<_> = agl
        .iter()
        .zip(valid)
        .zip(values)
        .filter_map(|((&z, &valid), &value)| {
            (valid && z.is_finite() && value.is_finite()).then_some((z, value))
        })
        .collect();
    sort_unique(&mut pairs);
    (pairs.len() >= 2).then(|| linear_sample(&pairs, samples, false))
}

fn storm_relative_wind(
    grid: &HeightGrid,
    u: &[f64],
    v: &[f64],
    motion: [f64; 2],
) -> Option<Vec<f64>> {
    let mut u = interpolate(&grid.samples, &grid.agl, &grid.valid, u)?;
    let v = interpolate(&grid.samples, &grid.agl, &grid.valid, v)?;
    let mut any_finite = false;
    for (u_val, &v_val) in u.iter_mut().zip(&v) {
        let speed =
            (*u_val * KTS_TO_MS - motion[0]).hypot(v_val * KTS_TO_MS - motion[1]) / KTS_TO_MS;
        any_finite |= speed.is_finite();
        *u_val = speed;
    }
    any_finite.then_some(u)
}

struct Streamwiseness {
    height: Vec<f64>,
    percent: Vec<f64>,
    signed: Vec<f64>,
}

fn streamwiseness(
    height: &[f64],
    u: &[f64],
    v: &[f64],
    surface: usize,
    motion: [f64; 2],
    spec: GridSpec,
) -> Option<Streamwiseness> {
    if height.len() != u.len() || height.len() != v.len() {
        return None;
    }
    let base = *height.get(surface)?;
    if !base.is_finite() {
        return None;
    }
    // Unlike the other height charts, the established streamwiseness chart
    // slices from sfc and uses a joint height/u/v mask before interpolation.
    let mut levels: Vec<_> = (surface..height.len())
        .filter_map(|i| {
            let z = height[i] - base;
            (z.is_finite() && u[i].is_finite() && v[i].is_finite()).then_some((z, u[i], v[i]))
        })
        .collect();
    levels.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    levels.dedup_by(|a, b| a.0 == b.0);
    if levels.len() < 2 {
        return None;
    }
    let mut samples = spec.sample(levels.last()?.0)?;
    let first = levels[0];
    let last = levels[levels.len() - 1];
    let mut u = Vec::with_capacity(samples.len());
    let mut v = Vec::with_capacity(samples.len());
    let mut upper = 1usize;
    for &target in &samples {
        if target.is_nan() {
            u.push(f64::NAN);
            v.push(f64::NAN);
        } else if target < first.0 {
            u.push(first.1 * KTS_TO_MS);
            v.push(first.2 * KTS_TO_MS);
        } else if target > last.0 {
            u.push(last.1 * KTS_TO_MS);
            v.push(last.2 * KTS_TO_MS);
        } else {
            advance_upper(&levels, |row| row.0, &mut upper, target);
            let (z0, u0, v0) = levels[upper - 1];
            if z0 == target {
                u.push(u0 * KTS_TO_MS);
                v.push(v0 * KTS_TO_MS);
            } else {
                let (z1, u1, v1) = levels[upper];
                u.push(interp_at(z0, u0, z1, u1, target) * KTS_TO_MS);
                v.push(interp_at(z0, v0, z1, v1, target) * KTS_TO_MS);
            }
        }
    }
    let gradient = |values: &[f64], i: usize| {
        if i == 0 {
            (values[1] - values[0]) / spec.step
        } else if i == values.len() - 1 {
            (values[i] - values[i - 1]) / spec.step
        } else {
            (values[i + 1] - values[i - 1]) / (2. * spec.step)
        }
    };
    let mut percent = vec![f64::NAN; samples.len()];
    let mut signed = percent.clone();
    let mut usable = false;
    for i in 0..samples.len() {
        let omega = [-gradient(&v, i), gradient(&u, i)];
        let magnitude = omega[0].hypot(omega[1]);
        let sr = [u[i] - motion[0], v[i] - motion[1]];
        let speed = sr[0].hypot(sr[1]);
        if magnitude > 1e-6 && speed > 0.1 {
            let projection = omega[0] * (sr[0] / speed) + omega[1] * (sr[1] / speed);
            percent[i] = (projection.abs() / magnitude * 100.).clamp(0., 100.);
            signed[i] = if projection == 0. {
                0.
            } else {
                projection.signum() * percent[i]
            };
            usable = true;
        }
    }
    usable.then(|| {
        for z in &mut samples {
            *z /= 1000.;
        }
        Streamwiseness {
            height: samples,
            percent,
            signed,
        }
    })
}

fn kelvin(mut values: Vec<f64>) -> Vec<f64> {
    let mut finite: Vec<_> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if !finite.is_empty() {
        let even = finite.len() % 2 == 0;
        let mid = finite.len() / 2;
        let (lower, &mut upper_med, _) = finite.select_nth_unstable_by(mid, f64::total_cmp);
        let median = if even {
            let lower_med = *lower.iter().max_by(|a, b| a.total_cmp(b)).unwrap();
            (lower_med + upper_med) / 2.
        } else {
            upper_med
        };
        if median < 150. {
            for value in &mut values {
                *value += 273.15;
            }
        }
    }
    values
}

#[cfg(test)]
mod tests;
