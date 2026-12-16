//! Shared map diagnostics, preserving the existing fixed-layer definitions.

use crate::numeric_grid::{BufferView, OutputBuffer};
use numpy::ndarray::NdFloat;
use rayon::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum Diagnostic {
    Ehi,
    Scp,
    Stp,
    StpSurfaceLcl,
    SurfaceLcl,
    Lapse,
    PrecipitationType,
    ThetaE,
}

impl Diagnostic {
    pub fn parse(name: &str) -> Result<Self, &'static str> {
        match name {
            "ehi" => Ok(Self::Ehi),
            "scp" => Ok(Self::Scp),
            "stp" => Ok(Self::Stp),
            "stp-surface-lcl" => Ok(Self::StpSurfaceLcl),
            "surface-lcl" => Ok(Self::SurfaceLcl),
            "lapse-700-500" => Ok(Self::Lapse),
            "precipitation-type" => Ok(Self::PrecipitationType),
            "thetae" => Ok(Self::ThetaE),
            _ => Err("unknown map diagnostic"),
        }
    }
    pub fn arity(self) -> usize {
        match self {
            Self::Ehi | Self::SurfaceLcl | Self::PrecipitationType => 2,
            Self::Scp | Self::Lapse => 4,
            Self::Stp => 6,
            Self::StpSurfaceLcl => 7,
            Self::ThetaE => 3,
        }
    }
}

#[inline]
fn clip<T: NdFloat>(value: T, low: T, high: T) -> T {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

#[inline]
pub(crate) fn precipitation_type<T: NdFloat>(rate: T, flag: f64) -> T {
    let rate = rate * T::from(3600.0).unwrap();
    if !rate.is_finite() || rate < T::zero() || (flag != 0.0 && flag != 1.0) {
        T::nan()
    } else if flag == 1.0 {
        rate
    } else {
        T::zero()
    }
}

#[inline]
fn surface_lcl_m<T: NdFloat>(tmp2m: T, dpt2m: T) -> T {
    let zero = T::zero();
    let scale = T::from(125.0).expect("finite diagnostic constant");
    if !tmp2m.is_finite() || !dpt2m.is_finite() || tmp2m <= zero || dpt2m <= zero {
        T::nan()
    } else {
        (tmp2m - dpt2m).max(zero) * scale
    }
}

#[inline]
fn eval_ehi<T: NdFloat>(v0: T, v1: T) -> T {
    let n = |value| T::from(value).expect("finite diagnostic constant");
    v0 * v1 / n(160000.0)
}

#[inline]
fn eval_scp<T: NdFloat>(v0: T, v1: T, v2: T, v3: T) -> T {
    let n = |value| T::from(value).expect("finite diagnostic constant");
    let cape = if v0.is_nan() { v0 } else { v0.max(n(0.0)) };
    let shear = v2.hypot(v3);
    let shear_term = if shear < n(10.0) {
        n(0.0)
    } else {
        clip(shear / n(20.0), n(0.0), n(1.0))
    };
    (cape / n(1000.0)) * (v1 / n(50.0)) * shear_term
}

#[inline]
fn eval_stp<T: NdFloat>(v0: T, v1: T, v2: T, v3: T, v4: T, v5: T) -> T {
    let n = |value| T::from(value).expect("finite diagnostic constant");
    let cape = if v0.is_nan() { v0 } else { v0.max(n(0.0)) };
    let lcl = clip((n(2000.0) - v1) / n(1000.0), n(0.0), n(1.0));
    let shear = v3.hypot(v4);
    let shear_term = if shear < n(12.5) {
        n(0.0)
    } else {
        clip(shear / n(20.0), n(0.0), n(1.5))
    };
    let cin = clip((n(200.0) + v5) / n(150.0), n(0.0), n(1.0));
    (cape / n(1500.0)) * lcl * (v2 / n(150.0)) * shear_term * cin
}

#[inline]
fn eval_stp_surface_lcl<T: NdFloat>(v0: T, v1: T, v2: T, v3: T, v4: T, v5: T, v6: T) -> T {
    let lcl = surface_lcl_m(v1, v2);
    if !lcl.is_finite() {
        return T::nan();
    }
    eval_stp(v0, lcl, v3, v4, v5, v6)
}

#[inline]
fn eval_lapse<T: NdFloat>(v0: T, v1: T, v2: T, v3: T) -> T {
    let n = |value| T::from(value).expect("finite diagnostic constant");
    let depth = (v3 - v2) / n(1000.0);
    if depth > n(0.1) {
        (v0 - v1) / depth
    } else {
        T::nan()
    }
}

#[inline]
fn eval_theta_e<T: NdFloat>(v0: T, v1: T, v2: T) -> T {
    let n = |value| T::from(value).expect("finite diagnostic constant");
    let p = v0.to_f64().unwrap();
    let t = v1.to_f64().unwrap();
    let td = v2.to_f64().unwrap();
    if !p.is_finite() || p <= 0.0 || !t.is_finite() || t <= 0.0 || !td.is_finite() || td <= 0.0 {
        return T::nan();
    }
    let result = n(crate::ecape::thermodynamics::theta_e(p / 100.0, t, td));
    if result.is_finite() {
        result
    } else {
        T::nan()
    }
}

#[cfg(test)]
pub(crate) fn evaluate<T: NdFloat>(kind: Diagnostic, v: &[T]) -> T {
    match kind {
        Diagnostic::Ehi => eval_ehi(v[0], v[1]),
        Diagnostic::Scp => eval_scp(v[0], v[1], v[2], v[3]),
        Diagnostic::Stp => eval_stp(v[0], v[1], v[2], v[3], v[4], v[5]),
        Diagnostic::StpSurfaceLcl => eval_stp_surface_lcl(v[0], v[1], v[2], v[3], v[4], v[5], v[6]),
        Diagnostic::SurfaceLcl => surface_lcl_m(v[0], v[1]),
        Diagnostic::Lapse => eval_lapse(v[0], v[1], v[2], v[3]),
        Diagnostic::PrecipitationType => precipitation_type(v[0], v[1].to_f64().unwrap()),
        Diagnostic::ThetaE => eval_theta_e(v[0], v[1], v[2]),
    }
}

#[inline]
fn slice_at_f32(view: BufferView<'_>, index: usize) -> f32 {
    match view {
        BufferView::Single(slice) => slice[if slice.len() == 1 { 0 } else { index }],
        BufferView::Double(slice) => slice[if slice.len() == 1 { 0 } else { index }] as f32,
    }
}

fn evaluate_f32_full(kind: Diagnostic, slices: &[&[f32]], cells: usize) -> Vec<f32> {
    const CHUNK: usize = 4096;
    let mut out = vec![0.0_f32; cells];
    match kind {
        Diagnostic::Ehi => {
            let (s0, s1) = (slices[0], slices[1]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b) = (&s0[base..base + n], &s1[base..base + n]);
                    for i in 0..n {
                        dst[i] = eval_ehi(a[i], b[i]);
                    }
                });
        }
        Diagnostic::SurfaceLcl => {
            let (s0, s1) = (slices[0], slices[1]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b) = (&s0[base..base + n], &s1[base..base + n]);
                    for i in 0..n {
                        dst[i] = surface_lcl_m(a[i], b[i]);
                    }
                });
        }
        Diagnostic::Scp => {
            let (s0, s1, s2, s3) = (slices[0], slices[1], slices[2], slices[3]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b, c, d) = (
                        &s0[base..base + n],
                        &s1[base..base + n],
                        &s2[base..base + n],
                        &s3[base..base + n],
                    );
                    for i in 0..n {
                        dst[i] = eval_scp(a[i], b[i], c[i], d[i]);
                    }
                });
        }
        Diagnostic::Lapse => {
            let (s0, s1, s2, s3) = (slices[0], slices[1], slices[2], slices[3]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b, c, d) = (
                        &s0[base..base + n],
                        &s1[base..base + n],
                        &s2[base..base + n],
                        &s3[base..base + n],
                    );
                    for i in 0..n {
                        dst[i] = eval_lapse(a[i], b[i], c[i], d[i]);
                    }
                });
        }
        Diagnostic::Stp => {
            let (s0, s1, s2, s3, s4, s5) = (
                slices[0], slices[1], slices[2], slices[3], slices[4], slices[5],
            );
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b, c, d, e, f) = (
                        &s0[base..base + n],
                        &s1[base..base + n],
                        &s2[base..base + n],
                        &s3[base..base + n],
                        &s4[base..base + n],
                        &s5[base..base + n],
                    );
                    for i in 0..n {
                        dst[i] = eval_stp(a[i], b[i], c[i], d[i], e[i], f[i]);
                    }
                });
        }
        Diagnostic::StpSurfaceLcl => {
            let (s0, s1, s2, s3, s4, s5, s6) = (
                slices[0], slices[1], slices[2], slices[3], slices[4], slices[5], slices[6],
            );
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b, c, d, e, f, g) = (
                        &s0[base..base + n],
                        &s1[base..base + n],
                        &s2[base..base + n],
                        &s3[base..base + n],
                        &s4[base..base + n],
                        &s5[base..base + n],
                        &s6[base..base + n],
                    );
                    for i in 0..n {
                        dst[i] = eval_stp_surface_lcl(a[i], b[i], c[i], d[i], e[i], f[i], g[i]);
                    }
                });
        }
        Diagnostic::PrecipitationType => {
            let (s0, s1) = (slices[0], slices[1]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b) = (&s0[base..base + n], &s1[base..base + n]);
                    for i in 0..n {
                        dst[i] = precipitation_type(a[i], f64::from(b[i]));
                    }
                });
        }
        Diagnostic::ThetaE => {
            let (s0, s1, s2) = (slices[0], slices[1], slices[2]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    let n = dst.len();
                    let (a, b, c) = (
                        &s0[base..base + n],
                        &s1[base..base + n],
                        &s2[base..base + n],
                    );
                    for i in 0..n {
                        dst[i] = eval_theta_e(a[i], b[i], c[i]);
                    }
                });
        }
    }
    out
}

pub(crate) fn evaluate_views(
    kind: Diagnostic,
    views: &[BufferView<'_>],
    cells: usize,
    single: bool,
) -> OutputBuffer {
    if cells == 0 {
        return if single {
            OutputBuffer::Single(Vec::new())
        } else {
            OutputBuffer::Double(Vec::new())
        };
    }

    const CHUNK: usize = 4096;
    if single {
        if views
            .iter()
            .all(|v| matches!(v, BufferView::Single(slice) if slice.len() >= cells))
        {
            let mut slices = [&[][..]; 7];
            for (slot, &view) in slices.iter_mut().zip(views) {
                if let BufferView::Single(slice) = view {
                    *slot = slice;
                }
            }
            return OutputBuffer::Single(evaluate_f32_full(kind, &slices[..views.len()], cells));
        }

        let mut out = vec![0.0_f32; cells];
        match kind {
            Diagnostic::PrecipitationType => {
                let (v0, v1) = (views[0], views[1]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = precipitation_type(slice_at_f32(v0, idx), v1.value(idx));
                        }
                    });
            }
            Diagnostic::Ehi => {
                let (v0, v1) = (views[0], views[1]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = eval_ehi(slice_at_f32(v0, idx), slice_at_f32(v1, idx));
                        }
                    });
            }
            Diagnostic::SurfaceLcl => {
                let (v0, v1) = (views[0], views[1]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = surface_lcl_m(slice_at_f32(v0, idx), slice_at_f32(v1, idx));
                        }
                    });
            }
            Diagnostic::Scp => {
                let (v0, v1, v2, v3) = (views[0], views[1], views[2], views[3]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = eval_scp(
                                slice_at_f32(v0, idx),
                                slice_at_f32(v1, idx),
                                slice_at_f32(v2, idx),
                                slice_at_f32(v3, idx),
                            );
                        }
                    });
            }
            Diagnostic::Lapse => {
                let (v0, v1, v2, v3) = (views[0], views[1], views[2], views[3]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = eval_lapse(
                                slice_at_f32(v0, idx),
                                slice_at_f32(v1, idx),
                                slice_at_f32(v2, idx),
                                slice_at_f32(v3, idx),
                            );
                        }
                    });
            }
            Diagnostic::Stp => {
                let (v0, v1, v2, v3, v4, v5) =
                    (views[0], views[1], views[2], views[3], views[4], views[5]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = eval_stp(
                                slice_at_f32(v0, idx),
                                slice_at_f32(v1, idx),
                                slice_at_f32(v2, idx),
                                slice_at_f32(v3, idx),
                                slice_at_f32(v4, idx),
                                slice_at_f32(v5, idx),
                            );
                        }
                    });
            }
            Diagnostic::StpSurfaceLcl => {
                let (v0, v1, v2, v3, v4, v5, v6) = (
                    views[0], views[1], views[2], views[3], views[4], views[5], views[6],
                );
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = eval_stp_surface_lcl(
                                slice_at_f32(v0, idx),
                                slice_at_f32(v1, idx),
                                slice_at_f32(v2, idx),
                                slice_at_f32(v3, idx),
                                slice_at_f32(v4, idx),
                                slice_at_f32(v5, idx),
                                slice_at_f32(v6, idx),
                            );
                        }
                    });
            }
            Diagnostic::ThetaE => {
                let (v0, v1, v2) = (views[0], views[1], views[2]);
                out.par_chunks_mut(CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, dst)| {
                        let base = chunk_idx * CHUNK;
                        for (i, slot) in dst.iter_mut().enumerate() {
                            let idx = base + i;
                            *slot = eval_theta_e(
                                slice_at_f32(v0, idx),
                                slice_at_f32(v1, idx),
                                slice_at_f32(v2, idx),
                            );
                        }
                    });
            }
        }
        return OutputBuffer::Single(out);
    }

    let mut out = vec![0.0_f64; cells];
    match kind {
        Diagnostic::PrecipitationType => {
            let (v0, v1) = (views[0], views[1]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot = precipitation_type(v0.value(idx), v1.value(idx));
                    }
                });
        }
        Diagnostic::Ehi => {
            let (v0, v1) = (views[0], views[1]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot = eval_ehi(v0.value(idx), v1.value(idx));
                    }
                });
        }
        Diagnostic::SurfaceLcl => {
            let (v0, v1) = (views[0], views[1]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot = surface_lcl_m(v0.value(idx), v1.value(idx));
                    }
                });
        }
        Diagnostic::Scp => {
            let (v0, v1, v2, v3) = (views[0], views[1], views[2], views[3]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot =
                            eval_scp(v0.value(idx), v1.value(idx), v2.value(idx), v3.value(idx));
                    }
                });
        }
        Diagnostic::Lapse => {
            let (v0, v1, v2, v3) = (views[0], views[1], views[2], views[3]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot =
                            eval_lapse(v0.value(idx), v1.value(idx), v2.value(idx), v3.value(idx));
                    }
                });
        }
        Diagnostic::Stp => {
            let (v0, v1, v2, v3, v4, v5) =
                (views[0], views[1], views[2], views[3], views[4], views[5]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot = eval_stp(
                            v0.value(idx),
                            v1.value(idx),
                            v2.value(idx),
                            v3.value(idx),
                            v4.value(idx),
                            v5.value(idx),
                        );
                    }
                });
        }
        Diagnostic::StpSurfaceLcl => {
            let (v0, v1, v2, v3, v4, v5, v6) = (
                views[0], views[1], views[2], views[3], views[4], views[5], views[6],
            );
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot = eval_stp_surface_lcl(
                            v0.value(idx),
                            v1.value(idx),
                            v2.value(idx),
                            v3.value(idx),
                            v4.value(idx),
                            v5.value(idx),
                            v6.value(idx),
                        );
                    }
                });
        }
        Diagnostic::ThetaE => {
            let (v0, v1, v2) = (views[0], views[1], views[2]);
            out.par_chunks_mut(CHUNK)
                .enumerate()
                .for_each(|(chunk_idx, dst)| {
                    let base = chunk_idx * CHUNK;
                    for (i, slot) in dst.iter_mut().enumerate() {
                        let idx = base + i;
                        *slot = eval_theta_e(v0.value(idx), v1.value(idx), v2.value(idx));
                    }
                });
        }
    }
    OutputBuffer::Double(out)
}

#[cfg(test)]
mod tests;
