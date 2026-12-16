//! Coarse-grained surface-layer profile kinematics.
//!
//! One call computes every requested surface-to-height layer plus the shared
//! Bunkers storm motion. Missing values are represented as NaN in the returned
//! matrix so the Python adapter can restore SharpTab's masked-value contract.

use crate::interpolation::PreparedInterpolation;

pub const LAYER_WIDTH: usize = 15;
pub(crate) const KTS_PER_MS: f64 = 1.943_844_492_440_604_6;
const MAX_PRESSURE_SAMPLES: usize = 5_000;
/// Pressures within this distance of the layer top count as the top itself, so
/// floating-point drift cannot append a duplicate level.
const SAMPLE_SNAP_HPA: f64 = 1.0e-9;
const NAN4: [f64; 4] = [f64::NAN; 4];

#[derive(Clone, Copy)]
struct BasicLayer {
    top_agl: f64,
    top_pressure: f64,
    top_u_pressure: f64,
    top_v_pressure: f64,
    pressure_shear_u: f64,
    pressure_shear_v: f64,
    height_shear_u: f64,
    height_shear_v: f64,
    mean_u: f64,
    mean_v: f64,
    mean_npw_u: f64,
    mean_npw_v: f64,
}

pub struct ProfileKinematics {
    pub storm_motion: [f64; 4],
    pub layers: Vec<[f64; LAYER_WIDTH]>,
}

#[inline]
fn is_missing(value: f64, missing: Option<f64>) -> bool {
    !value.is_finite() || missing.is_some_and(|sentinel| value == sentinel)
}

struct PreparedKinematics {
    height_to_logp: PreparedInterpolation,
    logp_to_u: PreparedInterpolation,
    logp_to_v: PreparedInterpolation,
    height_to_u: PreparedInterpolation,
    height_to_v: PreparedInterpolation,
    surface_pressure_from_height: f64,
    surface_u_pressure: f64,
    surface_v_pressure: f64,
    surface_u_height: f64,
    surface_v_height: f64,
    helicity_lower_u: f64,
    helicity_lower_v: f64,
    helicity_ind1: Option<usize>,
    clean_descending_pres: bool,
}

impl PreparedKinematics {
    fn new(
        pres: &[f64],
        hght: &[f64],
        logp: &[f64],
        u: &[f64],
        v: &[f64],
        sfc: usize,
        missing: Option<f64>,
    ) -> Result<Self, String> {
        let height_to_logp = PreparedInterpolation::new(hght, logp, missing)?;
        let logp_to_u = PreparedInterpolation::new(logp, u, missing)?;
        let logp_to_v = PreparedInterpolation::new(logp, v, missing)?;
        let height_to_u = PreparedInterpolation::new(hght, u, missing)?;
        let height_to_v = PreparedInterpolation::new(hght, v, missing)?;
        let surface_height = hght[sfc];
        let surface_logp = logp[sfc];
        let surface_pressure_from_height = height_to_logp.scalar(surface_height, true);
        let (helicity_lower_u, helicity_lower_v, helicity_ind1) =
            if surface_pressure_from_height.is_finite() {
                let lower_logp = surface_pressure_from_height.log10();
                (
                    logp_to_u.scalar(lower_logp, false),
                    logp_to_v.scalar(lower_logp, false),
                    pres.iter().position(|&value| {
                        !is_missing(value, missing) && surface_pressure_from_height >= value
                    }),
                )
            } else {
                (f64::NAN, f64::NAN, None)
            };
        let clean_descending_pres = pres.iter().all(|&value| !is_missing(value, missing))
            && pres.windows(2).all(|pair| pair[0] >= pair[1]);
        Ok(Self {
            surface_pressure_from_height,
            surface_u_pressure: logp_to_u.scalar(surface_logp, false),
            surface_v_pressure: logp_to_v.scalar(surface_logp, false),
            surface_u_height: height_to_u.scalar(surface_height, false),
            surface_v_height: height_to_v.scalar(surface_height, false),
            helicity_lower_u,
            helicity_lower_v,
            helicity_ind1,
            clean_descending_pres,
            height_to_logp,
            logp_to_u,
            logp_to_v,
            height_to_u,
            height_to_v,
        })
    }
}

/// Layer sample pressures for the 1 hPa layer means, ending exactly at `ptop`.
///
/// A fixed 1 hPa increment cannot land on `ptop` for a layer whose depth is not
/// a whole number of hectopascals, so stepping to `ptop - 1.0` takes one sample
/// *past* the layer top. When that overshoot leaves the reported profile it
/// interpolates to missing and is dropped from the mean, which makes the layer
/// mean wind depend on where the increment happens to fall rather than on the
/// requested layer. Sampling the exact top keeps the integration bounded by
/// `[pbot, ptop]` and matches `sharpmod.sharptab.winds._pressure_samples`.
fn pressure_samples(pbot: f64, ptop: f64) -> Result<Vec<f64>, String> {
    if !pbot.is_finite() || !ptop.is_finite() || pbot < ptop {
        return Ok(Vec::new());
    }
    let span = pbot - ptop;
    if span > MAX_PRESSURE_SAMPLES as f64 {
        return Err("profile kinematics pressure span exceeds the safety limit".to_string());
    }
    let mut samples = Vec::with_capacity(span.ceil() as usize + 1);
    let stop = ptop + SAMPLE_SNAP_HPA;
    let mut pressure = pbot;
    while pressure > stop {
        samples.push(pressure);
        pressure -= 1.0;
    }
    samples.push(ptop);
    Ok(samples)
}

#[derive(Clone, Copy, Default)]
struct SamplePrefix {
    weighted: f64,
    weight: f64,
    sum: f64,
    count: u32,
}

struct LayerSamples {
    surface: f64,
    pressure: Vec<f64>,
    u_prefix: Vec<SamplePrefix>,
    v_prefix: Vec<SamplePrefix>,
}

impl LayerSamples {
    fn build_prefix(pressure: &[f64], values: &[f64], missing: Option<f64>) -> Vec<SamplePrefix> {
        let mut prefix = Vec::with_capacity(pressure.len() + 1);
        let mut acc = SamplePrefix::default();
        prefix.push(acc);
        for (&p, &value) in pressure.iter().zip(values) {
            if !is_missing(value, missing) {
                acc.weighted += value * p;
                acc.weight += p;
                acc.sum += value;
                acc.count += 1;
            }
            prefix.push(acc);
        }
        prefix
    }

    fn new(
        surface: f64,
        top: f64,
        prepared: &PreparedKinematics,
        missing: Option<f64>,
    ) -> Result<Self, String> {
        let mut pressure = pressure_samples(surface, top)?;
        // Only the 1 hPa steps are shared. Each layer supplies its exact endpoint.
        pressure.pop();
        let logp: Vec<_> = pressure.iter().map(|p| p.log10()).collect();
        let u = prepared.logp_to_u.interpolate(&logp, false);
        let v = prepared.logp_to_v.interpolate(&logp, false);
        let u_prefix = Self::build_prefix(&pressure, &u, missing);
        let v_prefix = Self::build_prefix(&pressure, &v, missing);
        Ok(Self {
            surface,
            pressure,
            u_prefix,
            v_prefix,
        })
    }

    #[inline]
    fn means(
        &self,
        prefix: &[SamplePrefix],
        top: f64,
        endpoint: f64,
        missing: Option<f64>,
    ) -> (f64, f64) {
        if !self.surface.is_finite() || !top.is_finite() || self.surface < top {
            return (f64::NAN, f64::NAN);
        }
        let end = self
            .pressure
            .partition_point(|p| *p > top + SAMPLE_SNAP_HPA);
        let mut acc = prefix[end];
        if !is_missing(endpoint, missing) {
            acc.weighted += endpoint * top;
            acc.weight += top;
            acc.sum += endpoint;
            acc.count += 1;
        }
        if acc.count == 0 {
            return (f64::NAN, f64::NAN);
        }
        let mean = if acc.weight == 0.0 || !acc.weight.is_finite() {
            f64::NAN
        } else {
            acc.weighted / acc.weight
        };
        (mean, acc.sum / f64::from(acc.count))
    }
}

#[inline]
fn difference(top: f64, bottom: f64) -> f64 {
    if top.is_finite() && bottom.is_finite() {
        top - bottom
    } else {
        f64::NAN
    }
}

fn layer_basics(
    samples: &LayerSamples,
    prepared: &PreparedKinematics,
    surface_hght: f64,
    top_agl: f64,
    top_pressure: f64,
    missing: Option<f64>,
) -> BasicLayer {
    let target_hght = surface_hght + top_agl;

    let top_logp = if top_pressure > 0.0 {
        top_pressure.log10()
    } else {
        f64::NAN
    };
    let top_u_pressure = prepared.logp_to_u.scalar(top_logp, false);
    let top_v_pressure = prepared.logp_to_v.scalar(top_logp, false);
    let top_u_height = prepared.height_to_u.scalar(target_hght, false);
    let top_v_height = prepared.height_to_v.scalar(target_hght, false);

    let (mean_u, mean_npw_u) =
        samples.means(&samples.u_prefix, top_pressure, top_u_pressure, missing);
    let (mean_v, mean_npw_v) =
        samples.means(&samples.v_prefix, top_pressure, top_v_pressure, missing);

    BasicLayer {
        top_agl,
        top_pressure,
        top_u_pressure,
        top_v_pressure,
        pressure_shear_u: difference(top_u_pressure, prepared.surface_u_pressure),
        pressure_shear_v: difference(top_v_pressure, prepared.surface_v_pressure),
        height_shear_u: difference(top_u_height, prepared.surface_u_height),
        height_shear_v: difference(top_v_height, prepared.surface_v_height),
        mean_u,
        mean_v,
        mean_npw_u,
        mean_npw_v,
    }
}

fn bunkers_motion(layer: BasicLayer) -> [f64; 4] {
    let values = [
        layer.mean_npw_u,
        layer.mean_npw_v,
        layer.pressure_shear_u,
        layer.pressure_shear_v,
    ];
    if values.iter().any(|value| !value.is_finite()) {
        return NAN4;
    }
    let [mean_u, mean_v, shear_u, shear_v] = values;
    let magnitude = shear_u.hypot(shear_v);
    if magnitude == 0.0 || !magnitude.is_finite() {
        return NAN4;
    }
    let deviation = (7.5 * KTS_PER_MS) / magnitude;
    [
        mean_u + deviation * shear_v,
        mean_v - deviation * shear_u,
        mean_u - deviation * shear_v,
        mean_v + deviation * shear_u,
    ]
}

#[allow(clippy::too_many_arguments)]
fn helicity(
    pres: &[f64],
    u: &[f64],
    v: &[f64],
    prepared: &PreparedKinematics,
    basics: &BasicLayer,
    stu: f64,
    stv: f64,
    missing: Option<f64>,
) -> [f64; 3] {
    if !basics.top_agl.is_finite() || !stu.is_finite() || !stv.is_finite() {
        return [f64::NAN; 3];
    }
    if basics.top_agl == 0.0 {
        return [0.0; 3];
    }

    let plower = prepared.surface_pressure_from_height;
    let pupper = basics.top_pressure;
    if !plower.is_finite() || !pupper.is_finite() {
        return [f64::NAN; 3];
    }

    let Some(ind1) = prepared.helicity_ind1 else {
        return [f64::NAN; 3];
    };
    let ind2 = if prepared.clean_descending_pres {
        let past = pres.partition_point(|&value| value >= pupper);
        (past > 0).then(|| past - 1)
    } else {
        pres.iter()
            .rposition(|&value| !is_missing(value, missing) && pupper <= value)
    };
    let Some(ind2) = ind2 else {
        return [f64::NAN; 3];
    };
    if ind2 < ind1 {
        return [f64::NAN; 3];
    }

    let u1 = prepared.helicity_lower_u;
    let v1 = prepared.helicity_lower_v;
    let u2 = basics.top_u_pressure;
    let v2 = basics.top_v_pressure;
    if [u1, v1, u2, v2].iter().any(|value| !value.is_finite()) {
        return [f64::NAN; 3];
    }

    let mut positive = 0.0;
    let mut negative = 0.0;
    let mut first_u = (u1 - stu) / KTS_PER_MS;
    let mut first_v = (v1 - stv) / KTS_PER_MS;
    let mut step = |next_u: f64, next_v: f64| {
        let second_u = (next_u - stu) / KTS_PER_MS;
        let second_v = (next_v - stv) / KTS_PER_MS;
        let contribution = second_u * first_v - first_u * second_v;
        if contribution > 0.0 {
            positive += contribution;
        } else if contribution < 0.0 {
            negative += contribution;
        }
        first_u = second_u;
        first_v = second_v;
    };

    for index in ind1..=ind2 {
        let ui = u[index];
        let vi = v[index];
        if !is_missing(ui, missing) && !is_missing(vi, missing) {
            step(ui, vi);
        }
    }
    step(u2, v2);
    [positive + negative, positive, negative]
}

/// Compute all requested surface layers and one shared Bunkers motion vector.
pub fn profile_kinematics(
    pres: &[f64],
    hght: &[f64],
    u: &[f64],
    v: &[f64],
    layer_tops_agl: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> Result<ProfileKinematics, String> {
    if !(pres.len() == hght.len() && pres.len() == u.len() && pres.len() == v.len()) {
        return Err(format!(
            "profile kinematics column lengths differ: pres={}, hght={}, u={}, v={}",
            pres.len(),
            hght.len(),
            u.len(),
            v.len()
        ));
    }
    if layer_tops_agl
        .iter()
        .any(|top| !top.is_finite() || *top < 0.0)
    {
        return Err("layer_tops_agl must contain finite, non-negative heights".to_string());
    }
    if pres.len() < 2 {
        if sfc != 0 {
            return Err("sfc is outside the profile".to_string());
        }
        return Ok(ProfileKinematics {
            storm_motion: NAN4,
            layers: layer_tops_agl
                .iter()
                .map(|top| {
                    let mut row = [f64::NAN; LAYER_WIDTH];
                    row[0] = *top;
                    row
                })
                .collect(),
        });
    }
    if sfc >= pres.len() {
        return Err("sfc is outside the profile".to_string());
    }

    let logp: Vec<f64> = pres
        .iter()
        .map(|pressure| {
            if !is_missing(*pressure, missing) && *pressure > 0.0 {
                pressure.log10()
            } else {
                f64::NAN
            }
        })
        .collect();
    let prepared = PreparedKinematics::new(pres, hght, &logp, u, v, sfc, missing)?;
    let pressure_at = |top| prepared.height_to_logp.scalar(hght[sfc] + top, true);
    let six_km_pressure = pressure_at(6_000.0);
    let tops: Vec<_> = layer_tops_agl.iter().map(|&top| pressure_at(top)).collect();
    let deepest = tops.iter().copied().fold(six_km_pressure, f64::min);
    let samples = LayerSamples::new(pres[sfc], deepest, &prepared, missing)?;
    let six_km = layer_basics(
        &samples,
        &prepared,
        hght[sfc],
        6_000.0,
        six_km_pressure,
        missing,
    );
    let storm_motion = bunkers_motion(six_km);
    let [rstu, rstv, _, _] = storm_motion;

    let mut layers = Vec::with_capacity(layer_tops_agl.len());
    for (&top, pressure) in layer_tops_agl.iter().zip(tops) {
        let basics = if top == 6_000.0 {
            six_km
        } else {
            layer_basics(&samples, &prepared, hght[sfc], top, pressure, missing)
        };
        let [srh_total, srh_positive, srh_negative] =
            helicity(pres, u, v, &prepared, &basics, rstu, rstv, missing);
        let storm_relative_mean_u = if basics.mean_u.is_finite() && rstu.is_finite() {
            basics.mean_u - rstu
        } else {
            f64::NAN
        };
        let storm_relative_mean_v = if basics.mean_v.is_finite() && rstv.is_finite() {
            basics.mean_v - rstv
        } else {
            f64::NAN
        };
        layers.push([
            basics.top_agl,
            basics.top_pressure,
            basics.pressure_shear_u,
            basics.pressure_shear_v,
            basics.height_shear_u,
            basics.height_shear_v,
            basics.mean_u,
            basics.mean_v,
            basics.mean_npw_u,
            basics.mean_npw_v,
            srh_total,
            srh_positive,
            srh_negative,
            storm_relative_mean_u,
            storm_relative_mean_v,
        ]);
    }
    Ok(ProfileKinematics {
        storm_motion,
        layers,
    })
}

#[cfg(test)]
mod tests {
    use super::{pressure_samples, profile_kinematics};

    #[test]
    fn layer_samples_end_exactly_at_the_layer_top() {
        // Fractional layer depth: the last whole step must not overshoot the
        // top, and the exact top must be the final sample.
        let samples = pressure_samples(1_004.0, 479.017_644_789_354_56).unwrap();
        assert_eq!(*samples.last().unwrap(), 479.017_644_789_354_56);
        assert_eq!(samples.len(), 526);
        assert!(samples.iter().all(|value| *value >= 479.017_644_789_354_56));

        // Whole-hectopascal depth keeps the historical sample set.
        let whole = pressure_samples(1_000.0, 500.0).unwrap();
        assert_eq!(whole.len(), 501);
        assert_eq!(*whole.first().unwrap(), 1_000.0);
        assert_eq!(*whole.last().unwrap(), 500.0);

        // Degenerate and inverted layers keep their previous behaviour.
        assert_eq!(pressure_samples(700.0, 700.0).unwrap(), vec![700.0]);
        assert!(pressure_samples(500.0, 700.0).unwrap().is_empty());
        assert!(pressure_samples(f64::NAN, 700.0).unwrap().is_empty());
    }

    #[test]
    fn shared_steps_match_individual_layers_with_fractional_tops_and_masked_winds() {
        let p: [f64; 6] = [1004.25, 937.5, 850.2, 717.0, 484.75, 312.3];
        let h = [210., 710., 1710., 3210., 6210., 9210.];
        let u = [8., -9999., 22., 12., 34., 40.];
        let v = [3., 15., 25., f64::NAN, 35., 56.];
        let tops = [7500., 500., 6000., 0., 1500., 10000., 500.];
        let result = profile_kinematics(&p, &h, &u, &v, &tops, 0, Some(-9999.)).unwrap();
        let logp = p.map(f64::log10);
        for (layer, top) in result.layers.iter().zip(tops) {
            assert_eq!(layer[0], top);
            let samples = pressure_samples(p[0], layer[1]).unwrap();
            if samples.is_empty() {
                assert!(layer[6..10].iter().all(|x| x.is_nan()));
                continue;
            }
            let targets: Vec<_> = samples.iter().map(|p| p.log10()).collect();
            for (i, winds) in [u, v].iter().enumerate() {
                let values = crate::interpolation::interpolate_1d(
                    &targets,
                    &logp,
                    winds,
                    Some(-9999.),
                    false,
                )
                .unwrap();
                let weighted: f64 = values.iter().zip(&samples).map(|(w, p)| w * p).sum();
                assert_eq!(layer[6 + i], weighted / samples.iter().sum::<f64>());
                assert_eq!(
                    layer[8 + i],
                    values.iter().sum::<f64>() / samples.len() as f64
                );
            }
        }
    }

    #[test]
    fn helicity_streaming_matches_reference_on_clean_and_masked_profiles() {
        // Exercise both `clean_descending_pres == true` (partition_point path)
        // and `clean_descending_pres == false` (rposition fallback with sentinel pressures and winds).
        let hght: [f64; 7] = [150.0, 400.0, 850.0, 1_400.0, 2_500.0, 4_200.0, 6_500.0];
        let pres: Vec<f64> = hght
            .iter()
            .map(|&z| 1_010.0 * (-(z - 150.0) / 8_000.0).exp())
            .collect();
        let u = [-2.0, 4.0, 10.0, 15.0, 22.0, 31.0, 42.0];
        let v = [8.0, 14.0, 19.0, 16.0, 20.0, 26.0, 30.0];
        let tops = [500.0, 1_000.0, 3_000.0, 6_000.0];

        let clean = profile_kinematics(&pres, &hght, &u, &v, &tops, 0, Some(-9999.0)).unwrap();

        // Insert a masked level above 3 km so `clean_descending_pres` becomes false while
        // the 0-500 m and 0-1 km SRH layers remain unchanged.
        let mut masked_p = pres.clone();
        let mut masked_h = hght.to_vec();
        let mut masked_u = u.to_vec();
        let mut masked_v = v.to_vec();
        masked_p.insert(5, -9999.0);
        masked_h.insert(5, 3_500.0);
        masked_u.insert(5, -9999.0);
        masked_v.insert(5, -9999.0);
        let masked = profile_kinematics(
            &masked_p,
            &masked_h,
            &masked_u,
            &masked_v,
            &tops,
            0,
            Some(-9999.0),
        )
        .unwrap();

        assert_eq!(clean.storm_motion, masked.storm_motion);
        for layer_idx in 0..tops.len() {
            for col in 0..super::LAYER_WIDTH {
                assert_eq!(
                    clean.layers[layer_idx][col].to_bits(),
                    masked.layers[layer_idx][col].to_bits(),
                    "layer {layer_idx} col {col}"
                );
            }
        }
    }

    #[test]
    fn linear_profile_produces_all_requested_layers() {
        let hght = [0.0, 500.0, 1_000.0, 3_000.0, 6_000.0, 9_000.0];
        let pres: Vec<f64> = hght
            .iter()
            .map(|height| 1_000.0_f64 * (-*height / 8_000.0_f64).exp())
            .collect();
        let u = [0.0, 5.0, 10.0, 30.0, 60.0, 90.0];
        let v = [5.0, 7.0, 9.0, 15.0, 25.0, 35.0];
        let result = profile_kinematics(
            &pres,
            &hght,
            &u,
            &v,
            &[500.0, 1_000.0, 3_000.0, 6_000.0],
            0,
            None,
        )
        .unwrap();

        assert_eq!(result.layers.len(), 4);
        assert!(result.storm_motion.iter().all(|value| value.is_finite()));
        assert!((result.layers[0][4] - 5.0).abs() < 1.0e-12);
        assert!((result.layers[0][5] - 2.0).abs() < 1.0e-12);
        assert!(result.layers[0][10].is_finite());
    }

    #[test]
    fn shallow_profile_keeps_layer_shape_and_marks_motion_missing() {
        let result = profile_kinematics(
            &[1_000.0, 900.0],
            &[0.0, 1_000.0],
            &[0.0, 10.0],
            &[5.0, 10.0],
            &[500.0],
            0,
            None,
        )
        .unwrap();

        assert_eq!(result.layers.len(), 1);
        assert!(result.storm_motion.iter().all(|value| value.is_nan()));
        assert!(result.layers[0][4].is_finite());
        assert!(result.layers[0][10].is_nan());
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        assert!(profile_kinematics(
            &[1_000.0, 900.0],
            &[0.0],
            &[0.0, 10.0],
            &[0.0, 10.0],
            &[500.0],
            0,
            None,
        )
        .is_err());
        assert!(profile_kinematics(
            &[1_000.0, 900.0],
            &[0.0, 1_000.0],
            &[0.0, 10.0],
            &[0.0, 10.0],
            &[-1.0],
            0,
            None,
        )
        .is_err());
    }
}
