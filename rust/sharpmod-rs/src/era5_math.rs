//! Native ports of the pure math contracts in ``sharpmod.tools.era5_extract``.
//!
//! The functions mirror the module-level helpers of the ERA5 point-sounding
//! extractor: great-circle distance against a request point, nearest
//! grid-point selection on regular (separable) and curvilinear grids, the
//! Magnus dewpoint conversions, the bottom-most relative-vorticity lookup
//! that feeds the surface merge, and the metre-scale east-west/north-south
//! spacings used by the wind-gradient fallback.

use std::borrow::Cow;

use numpy::{PyArray1, PyReadonlyArray1, PyReadonlyArray2};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use rayon::prelude::*;

const EARTH_RADIUS_KM: f64 = 6371.0088;
const EARTH_RADIUS_M: f64 = 6_371_008.8;
const EARTH_ROTATION_RATE: f64 = 7.2921159e-5;
const MAGNUS_A: f64 = 17.625;
const MAGNUS_B: f64 = 243.04;
/// Saturation vapor pressure at 0 degrees C, in hPa.
const SATURATION_VAPOR_PRESSURE_HPA: f64 = 6.112;

/// Borrow contiguous NumPy data directly, and copy only when the array is
/// non-contiguous (so sliced views stay correct).
fn slice_or_vec<'a>(arr: &'a PyReadonlyArray1<'_, f64>) -> Cow<'a, [f64]> {
    match arr.as_slice() {
        Ok(slice) => Cow::Borrowed(slice),
        Err(_) => Cow::Owned(arr.as_array().iter().copied().collect()),
    }
}

/// Index of the maximum, matching ``np.argmax`` semantics: the first NaN wins
/// over any value, and the first occurrence wins on ties.
#[cfg(test)]
fn arg_max(values: &[f64]) -> usize {
    let mut best_index = 0;
    let mut best_value = values[0];
    for (index, &value) in values.iter().enumerate().skip(1) {
        if best_value.is_nan() {
            break;
        }
        if value.is_nan() || value > best_value {
            best_index = index;
            best_value = value;
        }
    }
    best_index
}

/// Index of the minimum, matching ``np.argmin`` semantics: the first NaN wins
/// over any value, and the first occurrence wins on ties.
#[cfg(test)]
fn arg_min(values: impl IndexedParallelIterator<Item = f64>) -> Option<usize> {
    values
        .enumerate()
        .min_by(|(i, a), (j, b)| {
            a.partial_cmp(b)
                .unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
                .then_with(|| i.cmp(j))
        })
        .map(|(index, _)| index)
}

#[inline(always)]
pub(crate) fn haversine_distance_km(lat1: f64, lon1: f64, cos_lat1: f64, la: f64, lo: f64) -> f64 {
    let lat2r = la.to_radians();
    let dlat = (la - lat1).to_radians();
    let dlon = (lo - lon1).to_radians();
    let s_lat = (dlat / 2.0).sin();
    let s_lon = (dlon / 2.0).sin();
    let a = s_lat * s_lat + cos_lat1 * lat2r.cos() * s_lon * s_lon;
    2.0 * EARTH_RADIUS_KM * a.clamp(0.0, 1.0).sqrt().asin()
}

// ---------------------------------------------------------------------------
// Great-circle distance
// ---------------------------------------------------------------------------

/// Port of ``era5_extract.great_circle_distance_km``: haversine distance in
/// kilometres from a scalar request point to each ``(lat, lon)`` pair.  The
/// formula handles longitude wrap-around naturally, so mixed 0..360 /
/// -180..180 conventions are safe.
pub(crate) fn great_circle_distance_km_core(
    lat1: f64,
    lon1: f64,
    lat2_values: &[f64],
    lon2_values: &[f64],
) -> Vec<f64> {
    distances(lat1, lon1, lat2_values, lon2_values).collect()
}

fn distances<'a>(
    lat1: f64,
    lon1: f64,
    lat2_values: &'a [f64],
    lon2_values: &'a [f64],
) -> impl IndexedParallelIterator<Item = f64> + 'a {
    let cos_lat1 = lat1.to_radians().cos();
    lat2_values
        .par_iter()
        .zip(lon2_values.par_iter())
        .with_min_len(4096)
        .map(move |(&la, &lo)| haversine_distance_km(lat1, lon1, cos_lat1, la, lo))
}

#[pyfunction]
fn era5_great_circle_distance_km<'py>(
    py: Python<'py>,
    lat1: f64,
    lon1: f64,
    lat2: PyReadonlyArray1<'py, f64>,
    lon2: PyReadonlyArray1<'py, f64>,
) -> PyResult<Bound<'py, PyArray1<f64>>> {
    let lat2_values = slice_or_vec(&lat2);
    let lon2_values = slice_or_vec(&lon2);
    if lat2_values.len() != lon2_values.len() {
        return Err(PyValueError::new_err(format!(
            "lat2 and lon2 must have the same length ({} != {})",
            lat2_values.len(),
            lon2_values.len()
        )));
    }
    Ok(PyArray1::from_vec(
        py,
        great_circle_distance_km_core(lat1, lon1, &lat2_values, &lon2_values),
    ))
}

// ---------------------------------------------------------------------------
// Nearest grid-point selection
// ---------------------------------------------------------------------------

/// Port of the separable branch of
/// ``era5_extract.select_nearest_grid_point`` for 1-D latitude/longitude
/// coordinate vectors: the longitude maximizing ``cos(delta_lon)`` is optimal
/// for every latitude because ``cos(latitude)`` is non-negative over the
/// geographic range, which makes the spherical dot product separable without
/// allocating the full great-circle mesh.
pub(crate) fn select_nearest_grid_point_1d_core(
    lats: &[f64],
    lons: &[f64],
    lat0: f64,
    lon0: f64,
) -> Option<((usize, usize), f64, f64)> {
    if lats.is_empty() || lons.is_empty() {
        return None;
    }
    let lat0r = lat0.to_radians();
    let sin_lat0 = lat0r.sin();
    let cos_lat0 = lat0r.cos();

    let mut ilon = 0;
    let mut lon_score = (lons[0] - lon0).to_radians().cos();
    if !lon_score.is_nan() {
        for (index, &lon) in lons.iter().enumerate().skip(1) {
            let score = (lon - lon0).to_radians().cos();
            if score.is_nan() {
                ilon = index;
                lon_score = score;
                break;
            }
            if score > lon_score {
                ilon = index;
                lon_score = score;
            }
        }
    }

    let mut ilat = 0;
    let latr0 = lats[0].to_radians();
    let mut best_lat_score = sin_lat0 * latr0.sin() + cos_lat0 * latr0.cos() * lon_score;
    if !best_lat_score.is_nan() {
        for (index, &lat) in lats.iter().enumerate().skip(1) {
            let latr = lat.to_radians();
            let score = sin_lat0 * latr.sin() + cos_lat0 * latr.cos() * lon_score;
            if score.is_nan() {
                ilat = index;
                break;
            }
            if score > best_lat_score {
                ilat = index;
                best_lat_score = score;
            }
        }
    }
    Some(((ilat, ilon), lats[ilat], lons[ilon]))
}

#[pyfunction]
fn era5_select_nearest_grid_point_1d(
    lats: PyReadonlyArray1<'_, f64>,
    lons: PyReadonlyArray1<'_, f64>,
    lat0: f64,
    lon0: f64,
) -> PyResult<((usize, usize), f64, f64)> {
    let lats_values = slice_or_vec(&lats);
    let lons_values = slice_or_vec(&lons);
    select_nearest_grid_point_1d_core(&lats_values, &lons_values, lat0, lon0)
        .ok_or_else(|| PyValueError::new_err("lats and lons must be non-empty arrays"))
}

/// Safe angular pruning bounds `(max_dlat_deg, max_dlon_deg)` for a known
/// finite upper bound `best_dist` (km) when `|lat0| <= 90` and `cos_lat0 >= 0`.
/// Any finite cell with `|la| <= 90` outside these bounds has a haversine
/// distance strictly greater than `best_dist`, even accounting for rounding.
#[inline]
fn pruning_bounds_deg(lat0: f64, cos_lat0: f64, best_dist: f64) -> (f64, f64) {
    if !best_dist.is_finite() || best_dist >= std::f64::consts::PI * EARTH_RADIUS_KM {
        return (180.0, 180.0);
    }
    const SAFETY_DEG: f64 = 1.0e-6;
    let max_dlat_deg = (best_dist / EARTH_RADIUS_KM).to_degrees() + SAFETY_DEG;
    if max_dlat_deg >= 180.0 {
        return (180.0, 180.0);
    }
    let max_abs_lat = (lat0.abs() + max_dlat_deg).min(90.0);
    let cos_prod_min = cos_lat0 * max_abs_lat.to_radians().cos();
    let max_dlon_deg = if cos_prod_min > 0.0 {
        let ratio = (max_dlat_deg.to_radians() * 0.5).sin() / cos_prod_min.sqrt();
        if ratio < 1.0 {
            (2.0 * ratio.asin().to_degrees() + SAFETY_DEG).min(180.0)
        } else {
            180.0
        }
    } else {
        180.0
    };
    (max_dlat_deg, max_dlon_deg)
}

#[inline(always)]
fn better_candidate(a: (usize, f64), b: (usize, f64)) -> (usize, f64) {
    match (a.1.is_nan(), b.1.is_nan()) {
        (true, true) => {
            if a.0 <= b.0 {
                a
            } else {
                b
            }
        }
        (true, false) => a,
        (false, true) => b,
        (false, false) => {
            if a.1 < b.1 || (a.1 == b.1 && a.0 <= b.0) {
                a
            } else {
                b
            }
        }
    }
}

/// Port of the 2-D branch of ``era5_extract.select_nearest_grid_point`` for
/// curvilinear grids: pure haversine distances over a row-major grid with the
/// first minimum winning, then unravelled into ``(iy, ix)``.
pub(crate) fn select_nearest_grid_point_2d_core(
    lats: &[f64],
    lons: &[f64],
    shape: (usize, usize),
    lat0: f64,
    lon0: f64,
) -> Option<((usize, usize), f64, f64)> {
    let (rows, cols) = shape;
    if rows == 0 || cols == 0 {
        return None;
    }
    let total = rows.checked_mul(cols)?;
    assert_eq!(lats.len(), total);
    assert_eq!(lons.len(), total);

    let cos_lat0 = lat0.to_radians().cos();
    // Exact unpruned fallback for non-geographic query coordinates (NaN, Inf, |lat0| > 90).
    if !lat0.is_finite() || !lon0.is_finite() || lat0.abs() > 90.0 || cos_lat0 < 0.0 {
        let (flat, _) = distances(lat0, lon0, lats, lons)
            .enumerate()
            .reduce_with(better_candidate)?;
        return Some(((flat / cols, flat % cols), lats[flat], lons[flat]));
    }

    // Coarse 2D seed sample to tighten the angular bounding box before scanning.
    let mut seed_dist = f64::INFINITY;
    let mut seed_pos = (0usize, 0usize);
    if total >= 1024 {
        let r_step = (rows / 24).max(1);
        let c_step = (cols / 24).max(1);
        for r in (0..rows).step_by(r_step) {
            let row_off = r * cols;
            for c in (0..cols).step_by(c_step) {
                let idx = row_off + c;
                let d = haversine_distance_km(lat0, lon0, cos_lat0, lats[idx], lons[idx]);
                if d < seed_dist {
                    seed_dist = d;
                    seed_pos = (r, c);
                }
            }
        }
        // One local refinement pass around the best coarse sample.
        let r_ref = (r_step / 4).max(1);
        let c_ref = (c_step / 4).max(1);
        let r_lo = seed_pos.0.saturating_sub(r_step);
        let r_hi = (seed_pos.0 + r_step).min(rows - 1);
        let c_lo = seed_pos.1.saturating_sub(c_step);
        let c_hi = (seed_pos.1 + c_step).min(cols - 1);
        for r in (r_lo..=r_hi).step_by(r_ref) {
            let row_off = r * cols;
            for c in (c_lo..=c_hi).step_by(c_ref) {
                let idx = row_off + c;
                let d = haversine_distance_km(lat0, lon0, cos_lat0, lats[idx], lons[idx]);
                if d < seed_dist {
                    seed_dist = d;
                }
            }
        }
    }

    let (seed_dlat, seed_dlon) = pruning_bounds_deg(lat0, cos_lat0, seed_dist);
    let scan_chunk = |base: usize, lat_chunk: &[f64], lon_chunk: &[f64]| -> Option<(usize, f64)> {
        let mut best_idx = usize::MAX;
        let mut best_dist = f64::INFINITY;
        let mut bound_dist = seed_dist;
        let mut max_dlat = seed_dlat;
        let mut max_dlon = seed_dlon;
        for (offset, (&la, &lo)) in lat_chunk.iter().zip(lon_chunk.iter()).enumerate() {
            let mut dlon = (lo - lon0).abs();
            if (-90.0..=90.0).contains(&la) && dlon.is_finite() {
                if (la - lat0).abs() > max_dlat {
                    continue;
                }
                if dlon > 180.0 {
                    dlon = (dlon - 360.0).abs();
                }
                if dlon > max_dlon && dlon <= 180.0 {
                    continue;
                }
            }
            let d = haversine_distance_km(lat0, lon0, cos_lat0, la, lo);
            if d.is_nan() {
                // First NaN in this chunk beats every later value (finite or NaN).
                return Some((base + offset, f64::NAN));
            }
            if d < best_dist {
                best_dist = d;
                best_idx = base + offset;
                if d < bound_dist {
                    bound_dist = d;
                    let (dlat, dlon) = pruning_bounds_deg(lat0, cos_lat0, bound_dist);
                    max_dlat = dlat;
                    max_dlon = dlon;
                }
            }
        }
        (best_idx != usize::MAX).then_some((best_idx, best_dist))
    };

    const CHUNK_SIZE: usize = 16_384;
    let best = if total >= CHUNK_SIZE * 2 {
        lats.par_chunks(CHUNK_SIZE)
            .zip(lons.par_chunks(CHUNK_SIZE))
            .enumerate()
            .filter_map(|(chunk_idx, (lat_chunk, lon_chunk))| {
                scan_chunk(chunk_idx * CHUNK_SIZE, lat_chunk, lon_chunk)
            })
            .reduce_with(better_candidate)
    } else {
        scan_chunk(0, lats, lons)
    };
    let (flat, _) = best?;
    Some(((flat / cols, flat % cols), lats[flat], lons[flat]))
}

#[pyfunction]
fn era5_select_nearest_grid_point_2d(
    lats: PyReadonlyArray2<'_, f64>,
    lons: PyReadonlyArray2<'_, f64>,
    lat0: f64,
    lon0: f64,
) -> PyResult<((usize, usize), f64, f64)> {
    // ``as_array`` handles non-contiguous sliced views cleanly, and keeping the
    // GIL held lets contiguous row-major buffers stay borrowed without copying.
    let lats_view = lats.as_array();
    let lons_view = lons.as_array();
    let shape = lats_view.dim();
    if lons_view.dim() != shape {
        return Err(PyValueError::new_err(format!(
            "lats and lons must have the same shape ({shape:?} != {:?})",
            lons_view.dim()
        )));
    }
    let lats_values = lats_view.as_standard_layout();
    let lons_values = lons_view.as_standard_layout();
    select_nearest_grid_point_2d_core(
        lats_values.as_slice().expect("row-major latitudes"),
        lons_values.as_slice().expect("row-major longitudes"),
        shape,
        lat0,
        lon0,
    )
    .ok_or_else(|| PyValueError::new_err("lats and lons must be non-empty arrays"))
}

// ---------------------------------------------------------------------------
// Dewpoint conversions
// ---------------------------------------------------------------------------

/// Port of ``era5_extract.dewpoint_from_rh``: dewpoint (deg C) from
/// temperature (deg C) and relative humidity (%).  Uses the Magnus-Tetens
/// approximation; NaNs propagate as NaN so the caller can mark the level
/// missing.
fn dewpoint_from_rh_core(tmpc: &[f64], rh: &[f64], pressure_level: bool) -> Vec<f64> {
    use crate::grib::humidity::{bounded_dewpoint_from_rh, dewpoint_from_rh};
    let convert = if pressure_level {
        dewpoint_from_rh
    } else {
        bounded_dewpoint_from_rh
    };
    tmpc.iter()
        .zip(rh.iter())
        .map(|(&t, &r)| convert(t, r))
        .collect()
}

#[pyfunction]
#[pyo3(signature = (tmpc, rh, *, pressure_level=false))]
fn era5_dewpoint_from_rh<'py>(
    py: Python<'py>,
    tmpc: PyReadonlyArray1<'py, f64>,
    rh: PyReadonlyArray1<'py, f64>,
    pressure_level: bool,
) -> PyResult<Bound<'py, PyArray1<f64>>> {
    let tmpc_values = slice_or_vec(&tmpc);
    let rh_values = slice_or_vec(&rh);
    if tmpc_values.len() != rh_values.len() {
        return Err(PyValueError::new_err(format!(
            "tmpc and rh must have the same length ({} != {})",
            tmpc_values.len(),
            rh_values.len()
        )));
    }
    Ok(PyArray1::from_vec(
        py,
        dewpoint_from_rh_core(&tmpc_values, &rh_values, pressure_level),
    ))
}

/// Port of ``era5_extract.dewpoint_from_specific_humidity``: dewpoint (deg C)
/// from specific humidity (kg/kg) and pressure (hPa).
pub(crate) fn dewpoint_from_specific_humidity_core(q: &[f64], pres_hpa: &[f64]) -> Vec<f64> {
    q.iter()
        .zip(pres_hpa.iter())
        .map(|(&qv, &p)| {
            // Vapor pressure (hPa) from specific humidity.
            let e = (qv * p) / (0.622 + 0.378 * qv);
            // ``np.clip(e, 1e-6, None)``: NaN stays NaN, else the lower bound.
            let e = if e.is_nan() { e } else { e.max(1e-6) };
            let ln = (e / SATURATION_VAPOR_PRESSURE_HPA).ln();
            (MAGNUS_B * ln) / (MAGNUS_A - ln)
        })
        .collect()
}

#[pyfunction]
fn era5_dewpoint_from_specific_humidity<'py>(
    py: Python<'py>,
    q: PyReadonlyArray1<'py, f64>,
    pres_hpa: PyReadonlyArray1<'py, f64>,
) -> PyResult<Bound<'py, PyArray1<f64>>> {
    let q_values = slice_or_vec(&q);
    let pres_values = slice_or_vec(&pres_hpa);
    if q_values.len() != pres_values.len() {
        return Err(PyValueError::new_err(format!(
            "q and pres_hpa must have the same length ({} != {})",
            q_values.len(),
            pres_values.len()
        )));
    }
    Ok(PyArray1::from_vec(
        py,
        dewpoint_from_specific_humidity_core(&q_values, &pres_values),
    ))
}

// ---------------------------------------------------------------------------
// Surface relative vorticity
// ---------------------------------------------------------------------------

/// Ascending comparison with NaN sorting last, matching ``np.argsort``.
fn f64_cmp_nan_last(a: f64, b: f64) -> std::cmp::Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
    }
}

/// Port of ``era5_extract._surface_relative_vorticity_from_column``: the
/// bottom-most relative-vorticity value from a level column.  With
/// ``absolute`` set the input is absolute vorticity and the Coriolis term is
/// removed before the lookup; with ``surface_pressure`` given, levels below
/// the verified ground cannot be used.  A pressure level exactly coincident
/// with the ground is still a valid near-surface sample.
pub(crate) fn surface_relative_vorticity_core(
    values: &[f64],
    levels: &[f64],
    latitude: Option<f64>,
    absolute: bool,
    surface_pressure: Option<f64>,
    missing: f64,
) -> Option<f64> {
    if values.is_empty() || values.len() != levels.len() {
        return None;
    }
    let coriolis = if absolute {
        let latitude = latitude?;
        2.0 * EARTH_ROTATION_RATE * latitude.to_radians().sin()
    } else {
        0.0
    };
    // Bottom-up order: descending pressure level, matching np.argsort(-lev).
    // NaN levels sort last and ties keep their original order.
    let mut best: Option<(f64, f64)> = None;
    for (&raw, &level) in values.iter().zip(levels.iter()) {
        if let Some(sp) = surface_pressure {
            // NumPy semantics: a NaN level compares false and is dropped.
            if level.is_nan() || level > sp {
                continue;
            }
        }
        if raw == missing {
            continue;
        }
        let value = if absolute { raw - coriolis } else { raw };
        if !value.is_finite() {
            continue;
        }
        if best.is_none_or(|(best_level, _)| {
            f64_cmp_nan_last(-level, -best_level) == std::cmp::Ordering::Less
        }) {
            best = Some((level, value));
        }
    }
    best.map(|(_, value)| value)
}

#[pyfunction]
#[pyo3(signature = (values, levels, latitude = None, absolute = false, surface_pressure = None, missing = -9999.0))]
fn era5_surface_relative_vorticity(
    values: PyReadonlyArray1<'_, f64>,
    levels: PyReadonlyArray1<'_, f64>,
    latitude: Option<f64>,
    absolute: bool,
    surface_pressure: Option<f64>,
    missing: f64,
) -> PyResult<Option<f64>> {
    let values_col = slice_or_vec(&values);
    let levels_col = slice_or_vec(&levels);
    Ok(surface_relative_vorticity_core(
        &values_col,
        &levels_col,
        latitude,
        absolute,
        surface_pressure,
        missing,
    ))
}

// ---------------------------------------------------------------------------
// Neighbour spacing
// ---------------------------------------------------------------------------

/// Signed longitude delta from ``lon1`` to ``lon2`` in degrees.
fn wrapped_lon_delta(lon1: f64, lon2: f64) -> f64 {
    ((lon2 - lon1 + 180.0).rem_euclid(360.0)) - 180.0
}

/// Port of ``era5_extract._east_west_distance_m``: approximate signed
/// east-west distance between two longitudes at a latitude, in metres.
#[pyfunction]
fn era5_east_west_distance_m(lat: f64, lon1: f64, lon2: f64) -> f64 {
    EARTH_RADIUS_M * lat.to_radians().cos() * wrapped_lon_delta(lon1, lon2).to_radians()
}

/// Port of ``era5_extract._north_south_distance_m``: approximate signed
/// north-south distance between two latitudes, in metres.
#[pyfunction]
fn era5_north_south_distance_m(lat1: f64, lat2: f64) -> f64 {
    EARTH_RADIUS_M * (lat2 - lat1).to_radians()
}

// ---------------------------------------------------------------------------
// Module registration
// ---------------------------------------------------------------------------

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(era5_great_circle_distance_km, module)?)?;
    module.add_function(wrap_pyfunction!(era5_select_nearest_grid_point_1d, module)?)?;
    module.add_function(wrap_pyfunction!(era5_select_nearest_grid_point_2d, module)?)?;
    module.add_function(wrap_pyfunction!(era5_dewpoint_from_rh, module)?)?;
    module.add_function(wrap_pyfunction!(
        era5_dewpoint_from_specific_humidity,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(era5_surface_relative_vorticity, module)?)?;
    module.add_function(wrap_pyfunction!(era5_east_west_distance_m, module)?)?;
    module.add_function(wrap_pyfunction!(era5_north_south_distance_m, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn great_circle_distance_matches_reference() {
        let d = great_circle_distance_km_core(0.0, 0.0, &[0.0], &[1.0]);
        assert_eq!(d.len(), 1);
        assert!((d[0] - 111.195_08).abs() < 1.0e-3);
        // A two-degree hop across the antimeridian.
        let d = great_circle_distance_km_core(0.0, 179.0, &[0.0], &[-179.0]);
        assert!((d[0] - 222.390_17).abs() < 1.0e-2);
        // Antipodal points clamp to half the circumference: pi * R.
        let d = great_circle_distance_km_core(0.0, 0.0, &[0.0], &[180.0]);
        assert!((d[0] - std::f64::consts::PI * EARTH_RADIUS_KM).abs() < 1.0e-9);
        // Zero distance at the identical point.
        assert_eq!(
            great_circle_distance_km_core(35.0, -97.0, &[35.0], &[-97.0])[0],
            0.0
        );
    }

    #[test]
    fn great_circle_distance_propagates_nan() {
        let d = great_circle_distance_km_core(0.0, 0.0, &[f64::NAN, 1.0], &[1.0, f64::NAN]);
        assert!(d[0].is_nan());
        assert!(d[1].is_nan());
    }

    #[test]
    fn select_1d_picks_nearest_axes_independently() {
        let lats = [-10.0, 0.0, 10.0];
        let lons = [-10.0, 0.0, 10.0];
        assert_eq!(
            select_nearest_grid_point_1d_core(&lats, &lons, 1.0, 1.0),
            Some(((1, 1), 0.0, 0.0))
        );
        assert_eq!(
            select_nearest_grid_point_1d_core(&lats, &lons, -8.0, 9.0),
            Some(((0, 2), -10.0, 10.0))
        );
    }

    #[test]
    fn select_1d_first_maximum_wins_on_ties() {
        // Identical coordinates tie on both axes; the first index must win,
        // exactly like np.argmax.
        let lats = [10.0, 10.0];
        let lons = [-5.0, -5.0];
        assert_eq!(
            select_nearest_grid_point_1d_core(&lats, &lons, 0.0, 0.0),
            Some(((0, 0), 10.0, -5.0))
        );
    }

    #[test]
    fn select_1d_first_nan_wins_like_np_argmax() {
        let lats = [f64::NAN, 0.0];
        let lons = [0.0, 0.0];
        assert_eq!(
            select_nearest_grid_point_1d_core(&lats, &lons, 0.0, 0.0)
                .unwrap()
                .0,
            (0, 0)
        );
    }

    #[test]
    fn select_1d_rejects_empty_axes() {
        assert_eq!(
            select_nearest_grid_point_1d_core(&[], &[0.0], 0.0, 0.0),
            None
        );
        assert_eq!(
            select_nearest_grid_point_1d_core(&[0.0], &[], 0.0, 0.0),
            None
        );
    }

    #[test]
    fn select_2d_picks_row_major_nearest_point() {
        let lats = [0.0, 0.0, 10.0, 10.0];
        let lons = [0.0, 10.0, 0.0, 10.0];
        assert_eq!(
            select_nearest_grid_point_2d_core(&lats, &lons, (2, 2), 1.0, 1.0),
            Some(((0, 0), 0.0, 0.0))
        );
        assert_eq!(
            select_nearest_grid_point_2d_core(&lats, &lons, (2, 2), 9.0, 9.0),
            Some(((1, 1), 10.0, 10.0))
        );
    }

    #[test]
    fn select_2d_first_minimum_wins_on_row_major_ties() {
        // Identical cells tie exactly; row-major order makes the first cell
        // the winner, exactly like np.argmin + unravel_index.
        let lats = [5.0, 5.0, 5.0, 5.0];
        let lons = [5.0, 5.0, 5.0, 5.0];
        assert_eq!(
            select_nearest_grid_point_2d_core(&lats, &lons, (2, 2), 5.0, 5.0),
            Some(((0, 0), 5.0, 5.0))
        );
    }

    #[test]
    fn select_2d_agrees_with_separable_search_on_a_product_grid() {
        let lats_axis = [-10.0, 0.0, 10.0];
        let lons_axis = [-10.0, 0.0, 10.0];
        let mut lats2d = Vec::with_capacity(9);
        let mut lons2d = Vec::with_capacity(9);
        for &lat in &lats_axis {
            for &lon in &lons_axis {
                lats2d.push(lat);
                lons2d.push(lon);
            }
        }
        let from_1d = select_nearest_grid_point_1d_core(&lats_axis, &lons_axis, 1.2, -0.7);
        let from_2d = select_nearest_grid_point_2d_core(&lats2d, &lons2d, (3, 3), 1.2, -0.7);
        assert_eq!(from_1d, from_2d);
        assert_eq!(from_2d, Some(((1, 1), 0.0, 0.0)));
    }

    #[test]
    fn dewpoint_from_rh_matches_magnus_reference() {
        let d = dewpoint_from_rh_core(&[20.0], &[50.0], false);
        assert!((d[0] - 9.261_2).abs() < 1.0e-2);
        // 100% relative humidity round-trips the temperature.
        let temperatures = [20.0, 4.150000000000034, 3.750000000000057, -17.8];
        let d = dewpoint_from_rh_core(&temperatures, &[100.0; 4], false);
        assert_eq!(d, temperatures);
        let reported = dewpoint_from_rh_core(&[20.; 3], &[99.9, 100., 150.], true);
        assert!(reported[0] < 20.);
        assert_eq!(reported[1], 20.);
        assert!(reported[2] > 20.);
    }

    #[test]
    fn dewpoint_from_rh_clamps_and_propagates_nan() {
        // Out-of-range relative humidity is clipped to [1e-3, 100] first.
        let clamped_low = dewpoint_from_rh_core(&[20.0], &[f64::NEG_INFINITY], false);
        let at_floor = dewpoint_from_rh_core(&[20.0], &[1e-3], false);
        assert_eq!(clamped_low[0], at_floor[0]);
        let clamped_high = dewpoint_from_rh_core(&[20.0], &[250.0], false);
        let at_ceiling = dewpoint_from_rh_core(&[20.0], &[100.0], false);
        assert_eq!(clamped_high[0], at_ceiling[0]);
        // NaN humidity stays NaN so the caller can mark the level missing.
        let d = dewpoint_from_rh_core(&[20.0], &[f64::NAN], false);
        assert!(d[0].is_nan());
    }

    #[test]
    fn dewpoint_from_specific_humidity_matches_reference() {
        // 7.6 g/kg at 1000 hPa is roughly 12.16 hPa of vapor pressure,
        // which is a dewpoint near 9.9 deg C.
        let d = dewpoint_from_specific_humidity_core(&[0.007_6], &[1000.0]);
        assert!((d[0] - 9.869_5).abs() < 2.0e-2);
        // Dry or non-physical humidity floors at the 1e-6 hPa vapor
        // pressure lower bound instead of going through the logarithm
        // with a negative value.
        let d = dewpoint_from_specific_humidity_core(&[0.0], &[1000.0]);
        let floored = dewpoint_from_specific_humidity_core(&[-0.5], &[1000.0]);
        assert!((d[0] - floored[0]).abs() < 1.0e-12);
        // NaN inputs keep NaN, mirroring np.clip(e, 1e-6, None).
        let d = dewpoint_from_specific_humidity_core(&[f64::NAN], &[1000.0]);
        assert!(d[0].is_nan());
    }

    #[test]
    fn surface_vorticity_returns_bottom_most_level() {
        // Highest pressure first, regardless of the order stored.
        assert_eq!(
            surface_relative_vorticity_core(
                &[1e-5, 2e-5, 3e-5],
                &[1000.0, 850.0, 700.0],
                None,
                false,
                None,
                -9999.0,
            ),
            Some(1e-5)
        );
        assert_eq!(
            surface_relative_vorticity_core(
                &[3e-5, 1e-5, 2e-5],
                &[700.0, 1000.0, 850.0],
                None,
                false,
                None,
                -9999.0,
            ),
            Some(1e-5)
        );
    }

    #[test]
    fn surface_vorticity_respects_surface_pressure() {
        // Levels below the verified ground are dropped; a level exactly at
        // the ground is still a valid near-surface sample.
        assert_eq!(
            surface_relative_vorticity_core(
                &[1e-5, 2e-5, 3e-5],
                &[1000.0, 850.0, 700.0],
                None,
                false,
                Some(800.0),
                -9999.0,
            ),
            Some(3e-5)
        );
        assert_eq!(
            surface_relative_vorticity_core(
                &[1e-5, 2e-5, 3e-5],
                &[1000.0, 850.0, 700.0],
                None,
                false,
                Some(900.0),
                -9999.0,
            ),
            Some(2e-5)
        );
        assert_eq!(
            surface_relative_vorticity_core(
                &[1e-5, 2e-5],
                &[1000.0, 850.0],
                None,
                false,
                Some(1000.0),
                -9999.0,
            ),
            Some(1e-5)
        );
    }

    #[test]
    fn surface_vorticity_marks_non_finite_and_allows_sentinel_equality() {
        // A non-finite value becomes the sentinel and is skipped.
        assert_eq!(
            surface_relative_vorticity_core(
                &[f64::NAN, 2e-5, 3e-5],
                &[1000.0, 850.0, 700.0],
                None,
                false,
                None,
                -9999.0,
            ),
            Some(2e-5)
        );
        // A genuine value equal to the sentinel is treated as missing too.
        assert_eq!(
            surface_relative_vorticity_core(
                &[-9999.0, 2e-5],
                &[1000.0, 850.0],
                None,
                false,
                None,
                -9999.0,
            ),
            Some(2e-5)
        );
        // Nothing usable in the column.
        assert_eq!(
            surface_relative_vorticity_core(
                &[f64::NAN, f64::INFINITY],
                &[1000.0, 850.0],
                None,
                false,
                None,
                -9999.0,
            ),
            None
        );
    }

    #[test]
    fn absolute_vorticity_skips_missing_values_before_conversion() {
        let value = surface_relative_vorticity_core(
            &[-9999., 0.0001],
            &[1000., 850.],
            Some(30.),
            true,
            None,
            -9999.,
        )
        .unwrap();
        assert!((value - (0.0001 - EARTH_ROTATION_RATE)).abs() < 1e-14);
    }

    #[test]
    fn surface_vorticity_removes_coriolis_for_absolute_input() {
        // The input is absolute vorticity: the bottom-most value has the
        // planetary term 2 * Omega * sin(lat) removed first.
        let d = surface_relative_vorticity_core(
            &[1e-5, 5e-5],
            &[1000.0, 850.0],
            Some(30.0),
            true,
            None,
            -9999.0,
        );
        let coriolis = 2.0 * EARTH_ROTATION_RATE * 30.0_f64.to_radians().sin();
        assert!((d.unwrap() - (1e-5 - coriolis)).abs() < 1.0e-15);
        // At the equator the Coriolis parameter is zero.
        let d = surface_relative_vorticity_core(&[1e-5], &[1000.0], Some(0.0), true, None, -9999.0);
        assert_eq!(d, Some(1e-5));
        // Absolute input without a latitude cannot be converted.
        assert_eq!(
            surface_relative_vorticity_core(&[1e-5], &[1000.0], None, true, None, -9999.0),
            None
        );
    }

    #[test]
    fn surface_vorticity_rejects_misaligned_columns() {
        assert_eq!(
            surface_relative_vorticity_core(&[1e-5], &[1000.0, 850.0], None, false, None, -9999.0),
            None
        );
        assert_eq!(
            surface_relative_vorticity_core(&[], &[], None, false, None, -9999.0),
            None
        );
    }

    #[test]
    fn spacing_helpers_match_reference_distances() {
        // One degree of latitude at the mean Earth radius.
        let ns = era5_north_south_distance_m(0.0, 1.0);
        assert!((ns - 111_195.08).abs() < 0.5);
        // One degree of longitude at the equator; halved at 60 degrees.
        let ew = era5_east_west_distance_m(0.0, 0.0, 1.0);
        assert!((ew - 111_195.08).abs() < 0.5);
        let ew = era5_east_west_distance_m(60.0, 0.0, 1.0);
        assert!((ew - 55_597.54).abs() < 0.5);
        // Longitude wrap-around keeps a two-degree hop across the
        // antimeridian short, and carries the sign of the direction.
        let ew = era5_east_west_distance_m(0.0, 179.0, -179.0);
        assert!((ew - 222_390.16).abs() < 1.0);
        let ew = era5_east_west_distance_m(0.0, -179.0, 179.0);
        assert!((ew + 222_390.16).abs() < 1.0);
        // The north-south distance carries its sign as well.
        let ns = era5_north_south_distance_m(1.0, 0.0);
        assert!((ns + 111_195.08).abs() < 0.5);
    }

    #[test]
    fn curvilinear_search_preserves_the_first_tie_and_the_first_nan_across_chunks() {
        let mut lats = vec![15.; 256 * 128];
        let mut lons = vec![0.; lats.len()];
        lats[321] = 0.;
        lats[20_100] = 0.;
        let nearest = |latitudes: &[f64], longitudes: &[f64]| {
            select_nearest_grid_point_2d_core(latitudes, longitudes, (256, 128), 0., 0.)
                .unwrap()
                .0
        };
        assert_eq!(nearest(&lats, &lons), (2, 65));
        lons[30_000] = f64::NAN;
        lats[8193] = f64::NAN;
        assert_eq!(nearest(&lats, &lons), (64, 1));
    }

    #[test]
    fn curvilinear_search_pairs_logical_cells_across_different_strides() {
        use numpy::{ndarray::array, IntoPyArray, PyArrayMethods};
        Python::initialize();
        Python::attach(|py| {
            let lat = array![[20., 20., 20.], [10., 10., 10.]].into_pyarray(py);
            let lon = array![[90., 80.], [70., 60.], [50., 40.]]
                .reversed_axes()
                .into_pyarray(py);
            let result =
                era5_select_nearest_grid_point_2d(lat.readonly(), lon.readonly(), 10., 60.)
                    .unwrap();
            assert_eq!(result, ((1, 1), 10., 60.));
        });
    }

    #[test]
    fn overflowing_longitude_difference_uses_exact_path_and_matches_numpy_reference() {
        use numpy::{ndarray::array, IntoPyArray, PyArrayMethods};

        // Finite longitudes whose difference overflows to infinity produce NaN
        // distance and must win as the earliest NaN rather than being pruned by
        // the latitude check.
        let lats = [0.0, 60.0];
        let lons = [-1e308, 1e308];
        let want_flat = arg_min(distances(0.0, -1e308, &lats, &lons)).unwrap();
        let got = select_nearest_grid_point_2d_core(&lats, &lons, (1, 2), 0.0, -1e308).unwrap();
        assert_eq!(want_flat, 1);
        assert_eq!(got, ((0, 1), 60.0, 1e308));

        // Opposite sign overflow and non-overflowing large finite longitude.
        let rev_lons = [1e308, -1e308];
        let got_rev =
            select_nearest_grid_point_2d_core(&lats, &rev_lons, (1, 2), 0.0, 1e308).unwrap();
        assert_eq!(got_rev, ((0, 1), 60.0, -1e308));
        let finite_lons = [0.0, 1e308];
        let got_finite =
            select_nearest_grid_point_2d_core(&lats, &finite_lons, (1, 2), 0.0, 0.0).unwrap();
        assert_eq!(got_finite, ((0, 0), 0.0, 0.0));

        // Multi-chunk parallel path (> 32,768 cells) with coarse seeding must
        // also keep overflowing longitude differences on the exact path.
        let (rows, cols) = (256, 160);
        let mut grid_lats = vec![60.0; rows * cols];
        let mut grid_lons = vec![-1e308; rows * cols];
        grid_lats[0] = 0.0;
        let overflow_later = 33_000;
        let overflow_first = 18_500;
        grid_lons[overflow_later] = 1e308;
        grid_lons[overflow_first] = 1e308;
        let want_multi = arg_min(distances(0.0, -1e308, &grid_lats, &grid_lons)).unwrap();
        let got_multi =
            select_nearest_grid_point_2d_core(&grid_lats, &grid_lons, (rows, cols), 0.0, -1e308)
                .unwrap();
        assert_eq!(want_multi, overflow_first);
        assert_eq!(got_multi.0, (overflow_first / cols, overflow_first % cols));

        // Verify the PyO3 wrappers match the exact Python/NumPy haversine formula.
        Python::initialize();
        Python::attach(|py| {
            let lat_arr = array![[0.0_f64, 60.0]].into_pyarray(py);
            let lon_arr = array![[-1e308_f64, 1e308]].into_pyarray(py);
            let py_result = era5_select_nearest_grid_point_2d(
                lat_arr.readonly(),
                lon_arr.readonly(),
                0.0,
                -1e308,
            )
            .unwrap();
            assert_eq!(py_result, ((0, 1), 60.0, 1e308));

            let lat_1d = array![0.0_f64, 60.0].into_pyarray(py);
            let lon_1d = array![-1e308_f64, 1e308].into_pyarray(py);
            let dists = era5_great_circle_distance_km(
                py,
                0.0,
                -1e308,
                lat_1d.readonly(),
                lon_1d.readonly(),
            )
            .unwrap();
            let dists_slice = dists.readonly();
            let dists_vals = dists_slice.as_slice().unwrap();
            assert_eq!(dists_vals[0], 0.0);
            assert!(dists_vals[1].is_nan());

            // Cross-check against NumPy's reference haversine + argmin in Python.
            let globals = pyo3::types::PyDict::new(py);
            globals.set_item("lats", &lat_arr).unwrap();
            globals.set_item("lons", &lon_arr).unwrap();
            py.run(
                cr#"
import numpy as np
lat1, lon1 = 0.0, -1e308
with np.errstate(over="ignore", invalid="ignore"):
    lat1r, lat2r = np.radians(lat1), np.radians(lats)
    dlat = np.radians(lats - lat1)
    dlon = np.radians(lons - lon1)
    a = np.sin(dlat / 2.0) ** 2 + np.cos(lat1r) * np.cos(lat2r) * np.sin(dlon / 2.0) ** 2
    d = 2.0 * 6371.0088 * np.arcsin(np.sqrt(np.clip(a, 0.0, 1.0)))
iy, ix = np.unravel_index(int(np.argmin(d)), d.shape)
assert (int(iy), int(ix)) == (0, 1), (iy, ix)
"#,
                Some(&globals),
                None,
            )
            .unwrap();

            // Strided 1-D inputs through era5_great_circle_distance_km stay accurate.
            let strided_lat = array![0.0_f64, 99.0, 0.0].into_pyarray(py);
            let strided_lon = array![0.0_f64, 99.0, 1.0].into_pyarray(py);
            let sliced_lat: PyReadonlyArray1<'_, f64> = strided_lat
                .as_any()
                .call_method1("__getitem__", (pyo3::types::PySlice::new(py, 0, 3, 2),))
                .unwrap()
                .extract()
                .unwrap();
            let sliced_lon: PyReadonlyArray1<'_, f64> = strided_lon
                .as_any()
                .call_method1("__getitem__", (pyo3::types::PySlice::new(py, 0, 3, 2),))
                .unwrap()
                .extract()
                .unwrap();
            let strided_d =
                era5_great_circle_distance_km(py, 0.0, 0.0, sliced_lat, sliced_lon).unwrap();
            let strided_ro = strided_d.readonly();
            let vals = strided_ro.as_slice().unwrap();
            assert_eq!(vals.len(), 2);
            assert_eq!(vals[0], 0.0);
            assert!((vals[1] - 111.195_08).abs() < 1.0e-3);
        });
    }

    #[test]
    fn pruned_2d_search_matches_brute_force_across_edges_wraps_nans_and_out_of_range() {
        let (rows, cols) = (91, 180);
        let mut lats = Vec::with_capacity(rows * cols);
        let mut lons = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            let lat = 90.0 - r as f64 * 2.0;
            for c in 0..cols {
                lats.push(lat);
                // Mix 0..360 and -180..180 conventions across hemispheres.
                let lon = if c % 2 == 0 {
                    c as f64 * 2.0
                } else {
                    c as f64 * 2.0 - 360.0
                };
                lons.push(lon);
            }
        }
        let brute_force = |la: &[f64], lo: &[f64], lat0: f64, lon0: f64| {
            let flat = arg_min(distances(lat0, lon0, la, lo)).unwrap();
            ((flat / cols, flat % cols), la[flat], lo[flat])
        };

        for (lat0, lon0) in [
            (35.22, -97.44),
            (0.0, 179.9),
            (0.0, -179.9),
            (89.9, 123.4),
            (-89.8, -45.2),
            (90.0, 0.0),
            (-90.0, 180.0),
            (35.0, 360.0 + 97.4),
            (f64::NAN, 0.0),
            (35.0, f64::INFINITY),
            (120.0, 10.0),
        ] {
            let want = brute_force(&lats, &lons, lat0, lon0);
            let got =
                select_nearest_grid_point_2d_core(&lats, &lons, (rows, cols), lat0, lon0).unwrap();
            assert_eq!(got.0, want.0, "query ({lat0}, {lon0})");
            assert_eq!(got.1.to_bits(), want.1.to_bits());
            assert_eq!(got.2.to_bits(), want.2.to_bits());
        }

        // Multi-revolution longitude (720 deg) and out-of-range latitude (> 90 deg)
        let mut tricky_lats = lats.clone();
        let mut tricky_lons = lons.clone();
        tricky_lats[rows * cols - 17] = 35.22;
        tricky_lons[rows * cols - 17] = -97.44 + 720.0;
        let want = brute_force(&tricky_lats, &tricky_lons, 35.22, -97.44);
        let got = select_nearest_grid_point_2d_core(
            &tricky_lats,
            &tricky_lons,
            (rows, cols),
            35.22,
            -97.44,
        )
        .unwrap();
        assert_eq!(got.0, want.0);

        // Out-of-range latitude where cos(la) < 0 must not be wrongly pruned.
        tricky_lats[rows * cols - 5] = 180.0;
        tricky_lons[rows * cols - 5] = 0.0;
        let want = brute_force(&tricky_lats, &tricky_lons, 0.0, 180.0);
        let got =
            select_nearest_grid_point_2d_core(&tricky_lats, &tricky_lons, (rows, cols), 0.0, 180.0)
                .unwrap();
        assert_eq!(got.0, want.0);

        // Infinity in longitude produces NaN and must win as earliest NaN.
        let mut inf_lons = lons.clone();
        inf_lons[12_345] = f64::INFINITY;
        inf_lons[500] = f64::NEG_INFINITY;
        let want = brute_force(&lats, &inf_lons, 35.22, -97.44);
        let got = select_nearest_grid_point_2d_core(&lats, &inf_lons, (rows, cols), 35.22, -97.44)
            .unwrap();
        assert_eq!(got.0, want.0);
        assert_eq!(got.0, (500 / cols, 500 % cols));
    }

    #[test]
    fn arg_extremes_match_numpy_tie_and_nan_rules() {
        // First occurrence wins on ties.
        assert_eq!(arg_max(&[1.0, 2.0, 2.0, 1.5]), 1);
        assert_eq!(arg_min([2.0, 1.0, 1.0, 1.5].into_par_iter()), Some(1));
        // The first NaN displaces everything, in either direction.
        assert_eq!(arg_max(&[1.0, f64::NAN, 2.0]), 1);
        assert_eq!(arg_min([5.0, f64::NAN, 0.0].into_par_iter()), Some(1));
        assert_eq!(arg_max(&[f64::NAN, 1.0]), 0);
    }
}
