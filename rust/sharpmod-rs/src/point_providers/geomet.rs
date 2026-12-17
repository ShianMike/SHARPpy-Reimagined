use super::*;
use rayon::prelude::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    OnceLock,
};

#[derive(Clone, Copy)]
enum ValueSlot {
    Surface(usize),
    Level(usize, usize),
    Omega(u16),
    Unused,
}

struct FetchTask<'a> {
    variable: &'a str,
    level: Option<u16>,
    slot: ValueSlot,
    use_run_time: bool,
}

pub(super) struct SharedSlot {
    pool: OnceLock<rayon::ThreadPool>,
    pool_pid: AtomicU32,
    in_use: AtomicBool,
}

impl SharedSlot {
    const fn new() -> Self {
        Self {
            pool: OnceLock::new(),
            pool_pid: AtomicU32::new(0),
            in_use: AtomicBool::new(false),
        }
    }
}

pub(super) struct SharedLease {
    slot: &'static SharedSlot,
    pool: &'static rayon::ThreadPool,
}

impl Drop for SharedLease {
    fn drop(&mut self) {
        self.slot.in_use.store(false, Ordering::Release);
    }
}

pub(super) enum GeometPool {
    InlineSingle,
    Shared(SharedLease),
    Owned(rayon::ThreadPool),
}

impl GeometPool {
    pub(super) fn thread_pool(&self) -> Option<&rayon::ThreadPool> {
        match self {
            Self::InlineSingle => None,
            Self::Shared(lease) => Some(lease.pool),
            Self::Owned(pool) => Some(pool),
        }
    }
}

fn current_process_id() -> u32 {
    std::process::id().max(1)
}

fn build_owned_pool(workers: usize) -> PyResult<GeometPool> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .map(GeometPool::Owned)
        .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))
}

pub(super) fn acquire_geomet_pool(workers: usize) -> PyResult<GeometPool> {
    acquire_geomet_pool_for_pid(workers, current_process_id())
}

pub(super) fn acquire_geomet_pool_for_pid(
    workers: usize,
    current_pid: u32,
) -> PyResult<GeometPool> {
    static POOLS: [SharedSlot; 7] = [
        SharedSlot::new(),
        SharedSlot::new(),
        SharedSlot::new(),
        SharedSlot::new(),
        SharedSlot::new(),
        SharedSlot::new(),
        SharedSlot::new(),
    ];
    if workers == 1 {
        return Ok(GeometPool::InlineSingle);
    }
    if (2..=8).contains(&workers) {
        let slot = &POOLS[workers - 2];
        let owner_pid = slot.pool_pid.load(Ordering::Acquire);
        if owner_pid != 0 && owner_pid != current_pid {
            // Child processes forked after pool creation must never reuse inherited parent worker threads.
            return build_owned_pool(workers);
        }
        if slot
            .in_use
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let owner_pid = slot.pool_pid.load(Ordering::Acquire);
            if owner_pid != 0 && owner_pid != current_pid {
                slot.in_use.store(false, Ordering::Release);
                return build_owned_pool(workers);
            }
            let pool = if let Some(pool) = slot.pool.get() {
                pool
            } else {
                match rayon::ThreadPoolBuilder::new().num_threads(workers).build() {
                    Ok(built) => {
                        slot.pool_pid.store(current_pid, Ordering::Release);
                        let _ = slot.pool.set(built);
                        slot.pool.get().expect("pool initialized above")
                    }
                    Err(e) => {
                        slot.in_use.store(false, Ordering::Release);
                        return Err(pyo3::exceptions::PyRuntimeError::new_err(e.to_string()));
                    }
                }
            };
            return Ok(GeometPool::Shared(SharedLease { slot, pool }));
        }
    }
    build_owned_pool(workers)
}

pub(super) fn median_total_cmp(values: &[f64], scratch: &mut Vec<f64>) -> f64 {
    scratch.clear();
    scratch.extend_from_slice(values);
    let n = scratch.len();
    let mid = n / 2;
    let (left, &mut upper, _) = scratch.select_nth_unstable_by(mid, f64::total_cmp);
    if n.is_multiple_of(2) {
        let lower = left
            .iter()
            .copied()
            .max_by(f64::total_cmp)
            .expect("even non-empty slice has lower half");
        (lower + upper) * 0.5
    } else {
        upper
    }
}

pub(super) fn build_geomet_profile_rows(
    levels: &[u16],
    level_data: &[[f64; 6]],
    surface_height: f64,
) -> (Vec<[f64; 9]>, usize) {
    let mut rows = Vec::with_capacity(levels.len());
    let mut terrain_removed = 0_usize;
    for (&level, fields) in levels.iter().zip(level_data) {
        let gh = fields[0];
        if gh.partial_cmp(&surface_height) != Some(std::cmp::Ordering::Greater) {
            terrain_removed += 1;
            continue;
        }
        let p = f64::from(level);
        let q = fields[2];
        let vapor = q * p / (0.622 + 0.378 * q);
        let l = (vapor.max(1e-6) / 6.112).ln();
        let dew = 243.04 * l / (17.625 - l);
        let dir = fields[3];
        let speed = fields[4];
        let r = dir.to_radians();
        rows.push([
            p,
            gh,
            fields[1],
            dew,
            dir,
            speed * 1.94384449,
            fields[5],
            -speed * r.sin(),
            -speed * r.cos(),
        ]);
    }
    (rows, terrain_removed)
}

#[inline]
fn extract_py_float(py: Python<'_>, obj: Bound<'_, PyAny>) -> PyResult<f64> {
    if let Ok(number) = obj.cast_exact::<pyo3::types::PyFloat>() {
        Ok(number.value())
    } else if obj.cast_exact::<pyo3::types::PyInt>().is_ok() {
        obj.extract::<f64>()
    } else {
        py.get_type::<pyo3::types::PyFloat>()
            .call1((obj,))?
            .extract::<f64>()
    }
}

#[pyfunction]
#[allow(clippy::too_many_arguments)] // Keep the existing provider adapter signature.
pub(super) fn geomet_point_value<'py>(
    py: Python<'py>,
    capability: &Bound<'py, PyAny>,
    variable: &str,
    level: Option<u16>,
    lat: f64,
    lon: f64,
    valid: &Bound<'py, PyAny>,
    reference: &Bound<'py, PyAny>,
    request_get: &Bound<'py, PyAny>,
    cancelled: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let api = PyModule::import(py, "sharpmod.providers.eccc_geomet")?;
    let params = api.call_method1(
        pyo3::intern!(py, "build_feature_info_params"),
        (capability, variable, level, lat, lon, valid, reference),
    )?;
    let kwargs = PyDict::new(py);
    kwargs.set_item(pyo3::intern!(py, "params"), &params)?;
    kwargs.set_item(pyo3::intern!(py, "cancelled"), cancelled)?;
    let response = api
        .getattr(pyo3::intern!(py, "_request"))?
        .call((request_get,), Some(&kwargs))?;
    let parsed = (|| {
        let feature = response
            .call_method0(pyo3::intern!(py, "json"))?
            .get_item(pyo3::intern!(py, "features"))?
            .get_item(0)?;
        let props = feature.get_item(pyo3::intern!(py, "properties"))?;
        let coords = feature
            .get_item(pyo3::intern!(py, "geometry"))?
            .get_item(pyo3::intern!(py, "coordinates"))?;
        let val = extract_py_float(py, props.get_item(pyo3::intern!(py, "value"))?)?;
        let slat = extract_py_float(py, coords.get_item(1)?)?;
        let slon = extract_py_float(py, coords.get_item(0)?)?;
        let as_utc = api.getattr(pyo3::intern!(py, "_as_utc"))?;
        Ok::<_, PyErr>((
            val,
            slat,
            slon,
            as_utc.call1((props.get_item(pyo3::intern!(py, "time"))?,))?,
            as_utc.call1((props.get_item(pyo3::intern!(py, "dim_reference_time"))?,))?,
            as_utc,
        ))
    })()
    .map_err(|e| {
        error(
            &api,
            "RetrievalError",
            format!(
                "GeoMet returned no usable point value for {}",
                params.get_item(pyo3::intern!(py, "LAYERS")).unwrap()
            ),
        )
        .unwrap_or(e)
    })?;
    let (value, selected_lat, selected_lon, returned_valid, returned_reference, as_utc) = parsed;
    if !value.is_finite() {
        return Err(error(
            &api,
            "RetrievalError",
            format!(
                "GeoMet returned a non-finite value for {}",
                params.get_item(pyo3::intern!(py, "LAYERS"))?
            ),
        )?);
    }
    if !selected_lat.is_finite() || !selected_lon.is_finite() || selected_lat.abs() > 90. {
        return Err(error(
            &api,
            "RetrievalError",
            "GeoMet returned invalid point coordinates".into(),
        )?);
    }
    for (actual, expected, label) in [
        (&returned_valid, valid, "valid time"),
        (&returned_reference, reference, "run"),
    ] {
        if !actual.eq(as_utc.call1((expected,))?)? {
            let iso = api.getattr(pyo3::intern!(py, "_iso"))?;
            return Err(error(
                &api,
                "RetrievalError",
                format!(
                    "GeoMet selected {label} {} instead of {}",
                    iso.call1((actual,))?,
                    iso.call1((expected,))?
                ),
            )?);
        }
    }
    let fields = PyDict::new(py);
    fields.set_item(pyo3::intern!(py, "variable"), variable)?;
    fields.set_item(pyo3::intern!(py, "level"), level)?;
    fields.set_item(pyo3::intern!(py, "value"), value)?;
    fields.set_item(pyo3::intern!(py, "selected_lat"), selected_lat)?;
    fields.set_item(
        pyo3::intern!(py, "selected_lon"),
        (selected_lon + 180.).rem_euclid(360.) - 180.,
    )?;
    fields.set_item(pyo3::intern!(py, "valid_time"), returned_valid)?;
    fields.set_item(pyo3::intern!(py, "reference_time"), returned_reference)?;
    api.getattr(pyo3::intern!(py, "_PointValue"))?
        .call((), Some(&fields))
}

#[pyfunction]
fn fetch_geomet_point<'py>(
    py: Python<'py>,
    model: &Bound<'py, PyAny>,
    lat: f64,
    lon: f64,
    options: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let api = PyModule::import(py, "sharpmod.providers.eccc_geomet")?;
    let capability = api.call_method1("get_capability", (model,))?;
    let label = capability.getattr("label")?.extract::<String>()?;
    let lon = (lon + 180.).rem_euclid(360.) - 180.;
    if !(-90. ..=90.).contains(&lat) {
        return Err(error(
            &api,
            "ParameterRangeError",
            format!("latitude {lat:.4} is outside [-90, 90]"),
        )?);
    }
    if !api
        .call_method1(
            "point_in_domain",
            (capability.getattr("model_key")?, lat, lon),
        )?
        .is_truthy()?
    {
        return Err(error(
            &api,
            "ParameterRangeError",
            format!("{label} does not cover {lat:.4}, {lon:.4}"),
        )?);
    }
    let fxx: i64 = options
        .get_item("fxx")?
        .map(|v| v.extract())
        .transpose()?
        .unwrap_or(0);
    if !capability.getattr("forecast_hours")?.contains(fxx)? {
        return Err(error(
            &api,
            "ParameterRangeError",
            format!("{label} forecast hour F{fxx:03} is unavailable"),
        )?);
    }
    let request = options
        .get_item("request_get")?
        .filter(|v| !v.is_none())
        .unwrap_or(api.getattr("_default_get")?);
    let cancelled = options
        .get_item("cancelled")?
        .unwrap_or_else(|| py.None().into_bound(py));
    let progress = options
        .get_item("progress_callback")?
        .unwrap_or_else(|| py.None().into_bound(py));
    api.call_method1("_emit", (&progress, "locating"))?;
    let run = if let Some(run) = options.get_item("run_time")?.filter(|v| !v.is_none()) {
        api.call_method1("_floor_cycle", (run, capability.getattr("cycles")?))?
    } else {
        let kw = PyDict::new(py);
        kw.set_item("request_get", &request)?;
        kw.set_item("cancelled", &cancelled)?;
        api.getattr("latest_reference_time")?
            .call((&capability,), Some(&kw))?
    };
    let kw = PyDict::new(py);
    kw.set_item("hours", fxx)?;
    let valid = run.call_method1(
        "__add__",
        (PyModule::import(py, "datetime")?
            .getattr("timedelta")?
            .call((), Some(&kw))?,),
    )?;
    let workers: usize = api
        .call_method1("worker_count", (options.get_item("max_workers")?,))?
        .extract()?;
    let pool = acquire_geomet_pool(workers)?;
    api.call_method1("_emit", (&progress, "downloading"))?;
    let analysis: Vec<String> = api
        .getattr("_ANALYSIS_ONLY_SURFACE")?
        .try_iter()?
        .map(|v| v?.extract())
        .collect::<PyResult<_>>()?;
    let fetch_value_fn = api.getattr(pyo3::intern!(py, "_fetch_value"))?.unbind();
    let cancelled_cls = PyModule::import(py, "sharpmod.models.model_transport")?
        .getattr(pyo3::intern!(py, "DownloadCancelled"))?
        .unbind();
    let execute = |tasks: &[FetchTask<'_>]| -> PyResult<Vec<(ValueSlot, Py<PyAny>)>> {
        let cap = capability.clone().unbind();
        let request = request.clone().unbind();
        let cancelled = cancelled.clone().unbind();
        let run = run.clone().unbind();
        let valid = valid.clone().unbind();
        let run_one = |py: Python<'_>, task: &FetchTask<'_>| -> PyResult<(ValueSlot, Py<PyAny>)> {
            let cancelled_bound = cancelled.bind(py);
            if !cancelled_bound.is_none() && cancelled_bound.call0()?.is_truthy()? {
                return Err(PyErr::from_value(
                    cancelled_cls
                        .bind(py)
                        .call1(("ECCC GeoMet extraction cancelled",))?,
                ));
            }
            let kwargs = PyDict::new(py);
            kwargs.set_item(pyo3::intern!(py, "request_get"), request.bind(py))?;
            kwargs.set_item(pyo3::intern!(py, "cancelled"), cancelled_bound)?;
            let when = if task.use_run_time {
                run.bind(py)
            } else {
                valid.bind(py)
            };
            fetch_value_fn
                .bind(py)
                .call(
                    (
                        cap.bind(py),
                        task.variable,
                        task.level,
                        lat,
                        lon,
                        when,
                        run.bind(py),
                    ),
                    Some(&kwargs),
                )
                .map(|p| (task.slot, p.unbind()))
        };
        let results: Vec<_> = match pool.thread_pool() {
            None => tasks.iter().map(|task| run_one(py, task)).collect(),
            Some(tp) => py.detach(|| {
                tp.install(|| {
                    tasks
                        .par_iter()
                        .map(|task| Python::attach(|py| run_one(py, task)))
                        .collect()
                })
            }),
        };
        let cancelled_type = cancelled_cls.bind(py);
        let mut values = Vec::with_capacity(tasks.len());
        for (task, result) in tasks.iter().zip(results) {
            match result {
                Ok(value) => values.push(value),
                Err(failure) => {
                    if failure.is_instance(py, cancelled_type) {
                        return Err(failure);
                    }
                    if task.variable == "VerticalVelocity" {
                        continue;
                    }
                    let message = if let Some(level) = task.level {
                        format!(
                            "{label} point profile is incomplete at {level} mb ({}): {}",
                            task.variable,
                            failure.value(py)
                        )
                    } else {
                        format!(
                            "{label} verified surface is incomplete ({}): {}",
                            task.variable,
                            failure.value(py)
                        )
                    };
                    return Err(error(&api, "RetrievalError", message)?);
                }
            }
        }
        Ok(values)
    };
    let surface_names: Vec<String> = api.getattr("_SURFACE_VARIABLES")?.extract()?;
    let surface_tasks: Vec<FetchTask<'_>> = surface_names
        .iter()
        .map(|name| {
            let slot = match name.as_str() {
                "SurfacePressure" => ValueSlot::Surface(0),
                "SurfaceHeight" => ValueSlot::Surface(1),
                "SurfaceTemperature" => ValueSlot::Surface(2),
                "SurfaceDewpoint" => ValueSlot::Surface(3),
                "SurfaceWindDir" => ValueSlot::Surface(4),
                "SurfaceWindSpeed" => ValueSlot::Surface(5),
                _ => ValueSlot::Unused,
            };
            FetchTask {
                variable: name.as_str(),
                level: None,
                slot,
                use_run_time: analysis.iter().any(|a| a == name),
            }
        })
        .collect();
    let mut points = execute(&surface_tasks)?;
    let value_attr = pyo3::intern!(py, "value");
    let mut surface_data = [f64::NAN; 6];
    let mut has_surface_pressure = false;
    for &(slot, ref p) in &points {
        let v: f64 = p.bind(py).getattr(value_attr)?.extract()?;
        if let ValueSlot::Surface(idx) = slot {
            surface_data[idx] = v;
            if idx == 0 {
                has_surface_pressure = true;
            }
        }
    }
    if !has_surface_pressure {
        return Err(error(
            &api,
            "RetrievalError",
            format!("{label} verified surface is missing SurfacePressure"),
        )?);
    }
    let mut pressure = surface_data[0];
    if pressure > 2000. {
        pressure /= 100.;
    }
    let requested: Vec<u16> = capability.getattr("pressure_levels")?.extract()?;
    let levels: Vec<_> = requested
        .iter()
        .copied()
        .filter(|&p| f64::from(p) < pressure)
        .collect();
    if levels.is_empty() {
        return Err(error(
            &api,
            "RetrievalError",
            format!("{label} surface pressure {pressure:.1} hPa leaves no atmospheric levels"),
        )?);
    }
    let required: Vec<String> = api.getattr("_REQUIRED_VARIABLES")?.extract()?;
    let omega_levels: Vec<u16> = capability.getattr("omega_levels")?.extract()?;
    let mut tasks = Vec::with_capacity(levels.len() * required.len() + omega_levels.len());
    for (level_idx, &level) in levels.iter().enumerate() {
        for name in &required {
            let slot = match name.as_str() {
                "GeopotentialHeight" => ValueSlot::Level(level_idx, 0),
                "AirTemp" => ValueSlot::Level(level_idx, 1),
                "SpecificHumidity" => ValueSlot::Level(level_idx, 2),
                "WindDir" => ValueSlot::Level(level_idx, 3),
                "WindSpeed" => ValueSlot::Level(level_idx, 4),
                _ => ValueSlot::Unused,
            };
            tasks.push(FetchTask {
                variable: name.as_str(),
                level: Some(level),
                slot,
                use_run_time: false,
            });
        }
    }
    for level in omega_levels {
        if levels.contains(&level) {
            tasks.push(FetchTask {
                variable: "VerticalVelocity",
                level: Some(level),
                slot: ValueSlot::Omega(level),
                use_run_time: false,
            });
        }
    }
    let result = execute(&tasks)?;
    let mut level_data = vec![[f64::NAN; 6]; levels.len()];
    for &(slot, ref p) in &result {
        let v: f64 = p.bind(py).getattr(value_attr)?.extract()?;
        match slot {
            ValueSlot::Level(li, vi) => level_data[li][vi] = v,
            ValueSlot::Omega(target) => {
                for (li, &lvl) in levels.iter().enumerate() {
                    if lvl == target {
                        level_data[li][5] = v;
                    }
                }
            }
            ValueSlot::Surface(_) | ValueSlot::Unused => {}
        }
    }
    points.extend(result);
    let lat_attr = pyo3::intern!(py, "selected_lat");
    let lon_attr = pyo3::intern!(py, "selected_lon");
    let mut lats = Vec::with_capacity(points.len());
    let mut lons = Vec::with_capacity(points.len());
    for (_, point) in &points {
        let bound = point.bind(py);
        lats.push(bound.getattr(lat_attr)?.extract::<f64>()?);
        lons.push(bound.getattr(lon_attr)?.extract::<f64>()?);
    }
    let mut median_scratch = Vec::with_capacity(points.len());
    let selected_lat = median_total_cmp(&lats, &mut median_scratch);
    let selected_lon = median_total_cmp(&lons, &mut median_scratch);
    if lats.iter().zip(&lons).any(|(a, b)| {
        (a - selected_lat).abs() > 0.25
            || ((b - selected_lon + 180.).rem_euclid(360.) - 180.).abs() > 0.25
    }) {
        return Err(error(
            &api,
            "RetrievalError",
            "GeoMet layers selected inconsistent grid points".into(),
        )?);
    }
    let surface_height = surface_data[1];
    let (rows, terrain_removed) = build_geomet_profile_rows(&levels, &level_data, surface_height);
    let speed = surface_data[5];
    let dir = surface_data[4].to_radians();
    let merge = merged(
        py,
        &rows,
        [
            pressure,
            surface_height,
            surface_data[2],
            surface_data[3],
            -speed * dir.sin(),
            -speed * dir.cos(),
        ],
    )?;
    if merge.is_none() {
        return Err(error(
            &api,
            "RetrievalError",
            format!("{label} verified surface fields failed physical validation"),
        )?);
    }
    api.call_method1("_emit", (&progress, "extracting"))?;
    let fields = PyDict::new(py);
    fields.set_item("capability", capability)?;
    fields.set_item("columns", merge.getattr("columns")?)?;
    for (k, v) in [
        ("requested_lat", lat),
        ("requested_lon", lon),
        ("selected_lat", selected_lat),
        ("selected_lon", selected_lon),
    ] {
        fields.set_item(k, v)?;
    }
    fields.set_item("run_time", run)?;
    fields.set_item("valid_time", valid)?;
    fields.set_item("fxx", fxx)?;
    fields.set_item("request_count", surface_tasks.len() + tasks.len())?;
    fields.set_item("max_workers", workers)?;
    fields.set_item("surface_pressure_hpa", merge.getattr("surface_pressure")?)?;
    fields.set_item(
        "below_ground_levels_removed",
        requested.len() - levels.len()
            + terrain_removed
            + merge.getattr("removed_levels")?.extract::<usize>()?,
    )?;
    api.getattr("GeoMetPointDataset")?.call((), Some(&fields))
}
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(fetch_geomet_point, module)?)?;
    module.add_function(wrap_pyfunction!(geomet_point_value, module)?)
}

#[cfg(test)]
mod tests {
    use super::build_geomet_profile_rows;
    use crate::model_surface::{merge, GroundLevel};
    use crate::quality_control::profile_qc;

    #[test]
    fn geomet_removes_terrain_levels_and_keeps_aloft_inversions_for_qc() {
        let missing = -9999.;
        let surface = [1015.1291, 113.41721, 10., 8., 5., 0.];
        let ground = GroundLevel::verified(surface, Some(missing)).unwrap();
        let levels = [1015_u16, 1010, 1000, 975];
        let level_data = [
            [99.742554, 10., 0.0068, 270., 5.14444, -0.1],
            [surface[1], 10., 0.0068, 270., 5.14444, -0.2],
            [220., 9., 0.0064, 270., 6.17333, -0.3],
            [210., 8., 0.0060, 270., 7.20222, -0.4],
        ];

        let (rows, terrain_removed) = build_geomet_profile_rows(&levels, &level_data, surface[1]);
        assert_eq!(terrain_removed, 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0], 1000.);
        assert_eq!(rows[0][1], 220.);
        assert_eq!(rows[1][0], 975.);
        assert_eq!(rows[1][1], 210.);

        let columns = std::array::from_fn(|i| rows.iter().map(|row| row[i]).collect());
        let merged = merge(columns, ground, missing);
        assert_eq!(merged.columns[0], [surface[0], 1000., 975.]);
        let core = std::array::from_fn(|i| merged.columns[i].as_slice());
        let qc = profile_qc(core, Some(missing), true).unwrap();
        assert_eq!(qc.issues, ["height_not_strictly_increasing"]);
    }
}
