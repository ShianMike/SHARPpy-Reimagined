//! Compatibility calls release the interpreter while native weather work runs.

use numpy::ndarray::Array2;
use numpy::{IntoPyArray, PyArray2};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyList;
use sharpmod_weather::outlook_discussion::OutlookDiscussion;
use sharpmod_weather::radar::VelocityInventory;
use sharpmod_weather::spc_outlook::OutlookLayer;
use std::sync::{Arc, OnceLock};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

static INVENTORY: OnceLock<VelocityInventory> = OnceLock::new();
static ALERTS: OnceLock<sharpmod_weather::alerts::AlertsClient> = OnceLock::new();
pyo3::create_exception!(sharpmod_rs, WeatherHistoryUnavailable, PyValueError);
pyo3::create_exception!(sharpmod_rs, WeatherRadarScanMissing, PyRuntimeError);
pyo3::create_exception!(sharpmod_rs, UwyoStationUnavailable, PyValueError);

pub(crate) fn runtime() -> PyResult<&'static tokio::runtime::Runtime> {
    static RUNTIME: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(PyRuntimeError::new_err)
}

#[pyfunction(signature = (site, valid_time=None))]
fn radar_velocity_tilts(
    py: Python<'_>,
    site: String,
    valid_time: Option<&str>,
) -> PyResult<String> {
    let site = sharpmod_weather::radar_sites::sites()
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(&site))
        .ok_or_else(|| PyValueError::new_err("unknown radar site"))?;
    let target = valid_time
        .map(|value| OffsetDateTime::parse(value, &Rfc3339))
        .transpose()
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let runtime = runtime()?;
    py.detach(move || {
        let inventory = INVENTORY.get_or_init(VelocityInventory::new);
        let result = runtime
            .block_on(inventory.availability(site, target, OffsetDateTime::now_utc()))
            .map_err(PyValueError::new_err)?;
        serde_json::to_string(&result).map_err(|error| PyRuntimeError::new_err(error.to_string()))
    })
}

#[pyfunction(signature = (site, product="reflectivity", valid_time=None, cache_dir=None))]
fn radar_level2_tilts(
    py: Python<'_>,
    site: String,
    product: &str,
    valid_time: Option<&str>,
    cache_dir: Option<String>,
) -> PyResult<String> {
    let site = sharpmod_weather::radar_sites::sites()
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(&site) && entry.country.is_none())
        .ok_or_else(|| PyValueError::new_err("unknown radar site"))?;
    let product = product.to_owned();
    let target = valid_time
        .map(|value| OffsetDateTime::parse(value, &Rfc3339))
        .transpose()
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let runtime = runtime()?;
    py.detach(move || {
        let result = runtime
            .block_on(sharpmod_weather::nexrad_level2::client().availability(
                site,
                &product,
                target,
                OffsetDateTime::now_utc(),
                cache_dir.as_deref().map(std::path::Path::new),
            ))
            .map_err(|error| match error {
                sharpmod_weather::radar_provider::Error::Invalid(message) => {
                    PyValueError::new_err(message)
                }
                sharpmod_weather::radar_provider::Error::ScanMissing => {
                    WeatherRadarScanMissing::new_err(error.to_string())
                }
                sharpmod_weather::radar_provider::Error::Fetch(message) => {
                    PyRuntimeError::new_err(message)
                }
            })?;
        serde_json::to_string(&result).map_err(|error| PyRuntimeError::new_err(error.to_string()))
    })
}

#[pyfunction(signature = (request, pixels=None, cache_dir=None))]
fn radar_level2_frame(
    py: Python<'_>,
    request: &str,
    pixels: Option<usize>,
    cache_dir: Option<String>,
) -> PyResult<Option<String>> {
    let request: sharpmod_weather::radar_provider::Request = serde_json::from_str(request)
        .map_err(|error| PyValueError::new_err(format!("Invalid radar request: {error}")))?;
    let site = sharpmod_weather::radar_provider::resolve(&request)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let Some(site) = site.filter(|entry| entry.country.is_none()) else {
        return Ok(None);
    };
    let runtime = runtime()?;
    py.detach(move || {
        let frame = runtime
            .block_on(
                sharpmod_weather::nexrad_level2::client().fetch_site_with_pixels(
                    request,
                    OffsetDateTime::now_utc(),
                    site,
                    pixels.unwrap_or(4096),
                    cache_dir.as_deref().map(std::path::Path::new),
                ),
            )
            .map_err(|error| match error {
                sharpmod_weather::radar_provider::Error::Invalid(message) => {
                    PyValueError::new_err(message)
                }
                sharpmod_weather::radar_provider::Error::ScanMissing => {
                    WeatherRadarScanMissing::new_err(error.to_string())
                }
                sharpmod_weather::radar_provider::Error::Fetch(message) => {
                    PyRuntimeError::new_err(message)
                }
            })?;
        frame
            .map(|frame| {
                serde_json::to_string(frame.as_ref())
                    .map_err(|error| PyRuntimeError::new_err(error.to_string()))
            })
            .transpose()
    })
}

#[pyfunction]
fn clear_weather_cache() {
    if let Some(inventory) = INVENTORY.get() {
        inventory.clear();
    }
    sharpmod_weather::radar_provider::clear();
    sharpmod_weather::spc_outlook::client().clear();
    sharpmod_weather::wpc_outlook::client().clear();
    sharpmod_weather::wpc_winter_outlook::client().clear();
}

#[pyfunction(signature = (public=false, include_discovered=true))]
fn radar_sites(py: Python<'_>, public: bool, include_discovered: bool) -> PyResult<String> {
    let result = if public {
        let sites = if include_discovered {
            let runtime = runtime()?;
            py.detach(move || runtime.block_on(sharpmod_weather::radar_provider::sites()))
        } else {
            sharpmod_weather::radar_sites::sites().to_vec()
        };
        let sites: Vec<_> = sites
            .iter()
            .map(|site| {
                let mut entry =
                    serde_json::json!({ "id": site.id, "lat": site.lat, "lon": site.lon });
                if let Some(name) = &site.name {
                    entry["name"] = serde_json::json!(name);
                }
                if site.country.is_some() {
                    entry["country"] = serde_json::json!(site.country);
                    entry["products"] = serde_json::json!(site.products);
                }
                if let Some(provider) = &site.provider {
                    entry["provider"] = serde_json::json!(provider);
                }
                entry
            })
            .collect();
        serde_json::json!({"sites": sites})
    } else {
        serde_json::json!({"sites": sharpmod_weather::radar_sites::sites()})
    };
    serde_json::to_string(&result).map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

#[pyfunction]
fn australian_radar_frame(py: Python<'_>, request: &str) -> PyResult<Option<String>> {
    let request = serde_json::from_str(request)
        .map_err(|error| PyValueError::new_err(format!("Invalid radar request: {error}")))?;
    let runtime = runtime()?;
    py.detach(move || {
        let frame = runtime
            .block_on(sharpmod_weather::radar_provider::fetch_international(
                request,
                OffsetDateTime::now_utc(),
            ))
            .map_err(|error| match error {
                sharpmod_weather::radar_provider::Error::Invalid(message) => {
                    PyValueError::new_err(message)
                }
                sharpmod_weather::radar_provider::Error::ScanMissing => {
                    WeatherRadarScanMissing::new_err(error.to_string())
                }
                sharpmod_weather::radar_provider::Error::Fetch(message) => {
                    PyRuntimeError::new_err(message)
                }
            })?;
        frame
            .map(|frame| {
                serde_json::to_string(frame.as_ref())
                    .map_err(|error| PyRuntimeError::new_err(error.to_string()))
            })
            .transpose()
    })
}

#[pyfunction]
fn radar_site_frame(py: Python<'_>, request: &str) -> PyResult<Option<String>> {
    let request = serde_json::from_str(request)
        .map_err(|error| PyValueError::new_err(format!("Invalid radar request: {error}")))?;
    let runtime = runtime()?;
    py.detach(move || {
        let frame = runtime
            .block_on(sharpmod_weather::radar_provider::fetch(
                request,
                OffsetDateTime::now_utc(),
            ))
            .map_err(|error| match error {
                sharpmod_weather::radar_provider::Error::Invalid(message) => {
                    PyValueError::new_err(message)
                }
                sharpmod_weather::radar_provider::Error::ScanMissing => {
                    WeatherRadarScanMissing::new_err(error.to_string())
                }
                sharpmod_weather::radar_provider::Error::Fetch(message) => {
                    PyRuntimeError::new_err(message)
                }
            })?;
        frame
            .map(|frame| {
                serde_json::to_string(frame.as_ref())
                    .map_err(|error| PyRuntimeError::new_err(error.to_string()))
            })
            .transpose()
    })
}

#[pyfunction]
fn radar_level3_scans(payload: &[u8]) -> PyResult<Vec<(i64, String)>> {
    let entries = sharpmod_weather::radar::scan_entries(payload).map_err(PyValueError::new_err)?;
    Ok(entries
        .into_iter()
        .map(|(dt, name)| (dt.unix_timestamp(), name))
        .collect())
}

#[pyfunction]
fn weather_alerts(py: Python<'_>, valid_time: &str) -> PyResult<String> {
    let valid_time = OffsetDateTime::parse(valid_time, &Rfc3339)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let runtime = runtime()?;
    py.detach(move || {
        let alerts = ALERTS.get_or_init(Default::default);
        let result = runtime
            .block_on(alerts.fetch(valid_time, OffsetDateTime::now_utc()))
            .map_err(|error| {
                if error == sharpmod_weather::alerts::HISTORY_UNAVAILABLE {
                    WeatherHistoryUnavailable::new_err(error)
                } else {
                    PyValueError::new_err(error)
                }
            })?;
        serde_json::to_string(&result).map_err(|error| PyRuntimeError::new_err(error.to_string()))
    })
}

#[pyfunction]
fn weather_alert_detail<'py>(
    py: Python<'py>,
    params: &Bound<'py, pyo3::types::PyDict>,
) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
    let id = params
        .get_item("alert_id")?
        .filter(|_| params.len() == 1)
        .and_then(|value| value.extract::<String>().ok())
        .ok_or_else(|| bridge_invalid(py, "expected an alert_id string"))?;
    let runtime = runtime()?;
    let result = py.detach(|| runtime.block_on(ALERTS.get_or_init(Default::default).detail(&id)));
    let detail = match result {
        Ok(detail) => detail,
        Err(reason) if reason == sharpmod_weather::alerts::INVALID_ALERT_ID => {
            return Err(bridge_invalid(py, &reason));
        }
        Err(_) => {
            let error = PyModule::import(py, "sharpmod.bridge.errors")?.call_method1(
                "BridgeError",
                (
                    "OVERLAY_FETCH_FAILED",
                    "The NWS alert text could not be loaded.",
                    true,
                ),
            )?;
            return Err(PyErr::from_value(error));
        }
    };
    let data = pyo3::types::PyDict::new(py);
    data.set_item("id", detail.id)?;
    data.set_item("sender_name", detail.sender_name)?;
    data.set_item("area_desc", detail.area_desc)?;
    data.set_item("description", detail.description)?;
    data.set_item("instruction", detail.instruction)?;
    Ok(data)
}

#[pyfunction]
fn spotter_positions(py: Python<'_>) -> PyResult<String> {
    let runtime = runtime()?;
    py.detach(|| {
        let positions = runtime
            .block_on(sharpmod_weather::spotter_network::fetch_positions())
            .map_err(PyRuntimeError::new_err)?;
        serde_json::to_string(&positions)
            .map_err(|_| PyRuntimeError::new_err("Could not encode Spotter Network positions."))
    })
}

#[pyfunction]
fn place_labels_json() -> PyResult<String> {
    sharpmod_weather::place_names::place_labels_json().map_err(PyRuntimeError::new_err)
}

#[pyfunction]
fn is_conus_point(lat: f64, lon: f64) -> bool {
    sharpmod_weather::place_names::is_conus_point(lat, lon)
}

#[pyfunction(signature = (lat, lon, max_distance_km=200.0))]
fn offline_conus_town_name(lat: f64, lon: f64, max_distance_km: f64) -> String {
    sharpmod_weather::place_names::offline_conus_town_name(lat, lon, max_distance_km)
}

#[pyfunction(signature = (valid_time, now=None, product="cat"))]
fn spc_outlook_candidates(valid_time: &str, now: Option<&str>, product: &str) -> PyResult<String> {
    let valid_time = OffsetDateTime::parse(valid_time, &Rfc3339)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let now = now
        .map(|value| OffsetDateTime::parse(value, &Rfc3339))
        .transpose()
        .map_err(|error| PyValueError::new_err(error.to_string()))?
        .unwrap_or_else(OffsetDateTime::now_utc);
    let items = sharpmod_weather::spc_outlook::candidates_for(valid_time, now, product);
    serde_json::to_string(&items).map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

#[pyfunction(signature = (payload, source_url="", day=1, label="", product="cat", require_qualified=false))]
fn spc_outlook_parse(
    py: Python<'_>,
    payload: &[u8],
    source_url: &str,
    day: u8,
    label: &str,
    product: &str,
    require_qualified: bool,
) -> PyResult<String> {
    let payload = payload.to_vec();
    let source_url = source_url.to_owned();
    let label = label.to_owned();
    let product = product.to_owned();
    let layer = py
        .detach(move || {
            let parsed = sharpmod_weather::spc_outlook::parse_outlook(
                &payload,
                &source_url,
                day,
                &label,
                &product,
            )?;
            if require_qualified && !parsed.qualifies_for_client() {
                return Err("the outlook has no valid issuance window".to_owned());
            }
            Ok(parsed)
        })
        .map_err(PyValueError::new_err)?;
    serde_json::to_string(&layer).map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

#[pyfunction(signature = (valid_time, now=None, product="cat", day=None))]
fn spc_outlook_fetch(
    py: Python<'_>,
    valid_time: &str,
    now: Option<&str>,
    product: &str,
    day: Option<u8>,
) -> PyResult<Option<String>> {
    let valid_time = OffsetDateTime::parse(valid_time, &Rfc3339)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let now = now
        .map(|value| OffsetDateTime::parse(value, &Rfc3339))
        .transpose()
        .map_err(|error| PyValueError::new_err(error.to_string()))?
        .unwrap_or_else(OffsetDateTime::now_utc);
    let product = product.to_owned();
    let runtime = runtime()?;
    py.detach(move || {
        let client = sharpmod_weather::spc_outlook::client();
        let layer = runtime
            .block_on(async {
                match day {
                    Some(day) => client.fetch_latest(day, &product).await,
                    None => client.fetch(valid_time, now, &product).await,
                }
            })
            .map_err(PyRuntimeError::new_err)?;
        layer
            .map(|item| {
                let result = if day.is_some() {
                    item.latest_json()
                } else {
                    serde_json::to_string(item.as_ref())
                };
                result.map_err(|error| PyRuntimeError::new_err(error.to_string()))
            })
            .transpose()
    })
}

#[pyfunction]
fn spc_outlook_clear_cache() {
    sharpmod_weather::spc_outlook::client().clear();
    sharpmod_weather::wpc_outlook::client().clear();
    sharpmod_weather::wpc_winter_outlook::client().clear();
}

#[pyfunction]
fn spc_outlook_discussion(py: Python<'_>, day: u8) -> PyResult<Option<String>> {
    let runtime = runtime()?;
    py.detach(move || {
        let discussion =
            runtime.block_on(sharpmod_weather::spc_outlook::client().fetch_discussion(day, None));
        discussion
            .map(|item| serde_json::to_string(&item))
            .transpose()
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    })
}

fn bridge_invalid(py: Python<'_>, message: &str) -> PyErr {
    match PyModule::import(py, "sharpmod.bridge.params")
        .and_then(|module| module.call_method1("invalid", (message,)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

#[pyfunction]
fn wpc_outlook_bridge<'py>(
    py: Python<'py>,
    params: &Bound<'py, pyo3::types::PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let json_mod = PyModule::import(py, "json")?;
    let raw: String = json_mod.call_method1("dumps", (params,))?.extract()?;
    let args: serde_json::Map<String, serde_json::Value> =
        sharpmod_weather::bridge_cache::deserialize_literal_json_map(raw.as_bytes())
            .map_err(|error| bridge_invalid(py, &error.to_string()))?;
    for key in args.keys() {
        if key != "valid_time" && key != "day" && key != "product" {
            return Err(bridge_invalid(py, &format!("unexpected parameter {key}")));
        }
    }
    let product = match args.get("product") {
        None => "ero".to_owned(),
        Some(value) => {
            let Some(p) = value.as_str() else {
                return Err(bridge_invalid(py, "product must be a string"));
            };
            if p != "ero" && sharpmod_weather::wpc_winter_outlook::winter_product_spec(p).is_none()
            {
                return Err(bridge_invalid(py, "unknown WPC outlook product"));
            }
            p.to_owned()
        }
    };
    let Some(valid_time_str) = args.get("valid_time").and_then(serde_json::Value::as_str) else {
        return Err(bridge_invalid(py, "valid_time must be an RFC 3339 string"));
    };
    let when = OffsetDateTime::parse(valid_time_str, &Rfc3339)
        .map_err(|_| bridge_invalid(py, "valid_time must be an RFC 3339 timestamp"))?;
    let day = match args.get("day") {
        None => None,
        Some(value) => {
            let parsed = value
                .as_i64()
                .filter(|&n| (1..=3).contains(&n) && !value.is_boolean());
            match parsed {
                Some(n) => Some(n as u8),
                None => return Err(bridge_invalid(py, "day must be 1, 2, or 3")),
            }
        }
    };
    let runtime = runtime()?;
    let product_for_fetch = product.clone();
    let fetched = py.detach(move || {
        runtime.block_on(async {
            if product_for_fetch == "ero" {
                let client = sharpmod_weather::wpc_outlook::client();
                match day {
                    Some(d) => client.fetch_latest(d).await,
                    None => client
                        .fetch(when, OffsetDateTime::now_utc())
                        .await
                        .map(|opt| opt.map(|layer| (layer, None))),
                }
            } else {
                let client = sharpmod_weather::wpc_winter_outlook::client();
                match day {
                    Some(d) => client.fetch_latest(d, &product_for_fetch).await,
                    None => client
                        .fetch(when, OffsetDateTime::now_utc(), &product_for_fetch)
                        .await
                        .map(|opt| opt.map(|layer| (layer, None))),
                }
            }
        })
    });
    let resolved = match fetched {
        Ok(value) => value,
        Err(reason) => {
            let short = reason.lines().next().unwrap_or("request failed");
            let truncated: String = short.chars().take(200).collect();
            return match PyModule::import(py, "sharpmod.bridge.errors").and_then(|module| {
                module.call_method1(
                    "BridgeError",
                    (
                        "OVERLAY_FETCH_FAILED",
                        format!("The WPC outlook could not be read: {truncated}."),
                        true,
                    ),
                )
            }) {
                Ok(error) => Err(PyErr::from_value(error)),
                Err(error) => Err(error),
            };
        }
    };
    wpc_outlook_response(py, &json_mod, &product, when, day.is_some(), resolved)
}

fn wpc_outlook_response<'py>(
    py: Python<'py>,
    json_mod: &Bound<'py, PyModule>,
    product: &str,
    when: OffsetDateTime,
    latest: bool,
    resolved: Option<(Arc<OutlookLayer>, Option<OutlookDiscussion>)>,
) -> PyResult<Bound<'py, PyAny>> {
    let outlook = resolved.as_ref().map(|(layer, discussion)| {
        let areas: Vec<serde_json::Value> = layer
            .areas
            .iter()
            .map(|area| {
                serde_json::json!({
                    "label": area.label,
                    "description": area.description,
                    "fill": area.fill,
                    "stroke": area.stroke,
                    "rank": area.rank,
                    "hatch": area.hatch,
                    "hatch_level": area.hatch_level,
                    "rings": [],
                })
            })
            .collect();
        let mut obj = serde_json::json!({
            "title": layer.title,
            "subtitle": layer.subtitle,
            "valid_from": layer.valid_from,
            "valid_to": layer.valid_to,
            "issued": layer.issued,
            "covers": layer.covers(when),
            "source_url": layer.source_url,
            "attribution": layer.attribution,
            "areas": areas,
        });
        if latest {
            obj["affected_states"] = serde_json::json!(layer.affected_states());
        }
        if let Some(disc) = discussion {
            obj["discussion"] = serde_json::json!(disc);
        }
        obj
    });
    let payload = serde_json::json!({
        "product": product,
        "valid_time": sharpmod_weather::format_rfc3339_utc(when),
        "outlook": outlook,
    });
    let serialized = serde_json::to_string(&payload)
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
    let result = json_mod.call_method1("loads", (serialized,))?;
    if let Some((layer, _)) = resolved {
        // Keep the metadata and key order from Serde. Fill the rings in the
        // same area order without serializing and reparsing every coordinate.
        let areas = result.get_item("outlook")?.get_item("areas")?;
        let round4 = |v: f64| (v * 10_000.0).round() / 10_000.0;
        for (index, area) in layer.areas.iter().enumerate() {
            let rings = PyList::empty(py);
            for ring in &area.rings {
                let points = ring.iter().map(|&[lon, lat]| [round4(lon), round4(lat)]);
                rings.append(PyList::new(py, points)?)?;
            }
            areas.get_item(index)?.set_item("rings", rings)?;
        }
    }
    Ok(result)
}

#[pyfunction]
fn radar_wms_capabilities(py: Python<'_>, payload: &[u8]) -> PyResult<String> {
    let bytes = payload.to_vec();
    let layers = py
        .detach(move || sharpmod_weather::radar_time::parse_capabilities(&bytes))
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let mapped: std::collections::HashMap<String, Vec<String>> = layers
        .into_iter()
        .map(|(key, times)| {
            (
                key,
                times
                    .into_iter()
                    .map(sharpmod_weather::format_rfc3339_utc)
                    .collect(),
            )
        })
        .collect();
    serde_json::to_string(&mapped).map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

#[pyfunction(signature = (product=None, valid_time=None))]
fn radar_mosaic_frame(
    py: Python<'_>,
    product: Option<&str>,
    valid_time: Option<&str>,
) -> PyResult<String> {
    let product = product.map(str::to_owned);
    let valid_time = valid_time
        .map(|value| OffsetDateTime::parse(value, &Rfc3339))
        .transpose()
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let runtime = runtime()?;
    py.detach(move || {
        let frame = runtime
            .block_on(sharpmod_weather::radar_mosaic::client().fetch(
                product.as_deref(),
                valid_time,
                OffsetDateTime::now_utc(),
            ))
            .map_err(|error| match error {
                sharpmod_weather::radar_mosaic::MosaicError::Invalid(msg) => {
                    PyValueError::new_err(msg)
                }
                sharpmod_weather::radar_mosaic::MosaicError::ScanMissing(msg) => {
                    WeatherRadarScanMissing::new_err(msg)
                }
                sharpmod_weather::radar_mosaic::MosaicError::Fetch(msg) => {
                    PyRuntimeError::new_err(msg)
                }
            })?;
        frame.to_json().map_err(PyRuntimeError::new_err)
    })
}

#[pyfunction]
fn uwyo_parse_stations(raw: &[u8]) -> PyResult<String> {
    let records = sharpmod_weather::uwyo::parse_station_list(raw).map_err(PyValueError::new_err)?;
    serde_json::to_string(&records).map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

type PyUwyoDecoded<'py> = (Bound<'py, PyArray2<f64>>, Option<String>, String, f64, f64);

#[pyfunction]
fn uwyo_decode_text<'py>(py: Python<'py>, text: String) -> PyResult<PyUwyoDecoded<'py>> {
    let decoded = py
        .detach(move || sharpmod_weather::uwyo::decode_uwyo_text(&text))
        .map_err(|error| match error {
            sharpmod_weather::uwyo::DecodeError::Unavailable(msg) => {
                UwyoStationUnavailable::new_err(msg)
            }
            sharpmod_weather::uwyo::DecodeError::Parse(msg) => PyValueError::new_err(msg),
        })?;
    let levels = decoded.pres.len();
    let mut flat = Vec::with_capacity(6 * levels);
    flat.extend(decoded.pres);
    flat.extend(decoded.hght);
    flat.extend(decoded.tmpc);
    flat.extend(decoded.dwpc);
    flat.extend(decoded.wdir);
    flat.extend(decoded.wspd);
    let matrix = Array2::from_shape_vec((6, levels), flat)
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
    Ok((
        matrix.into_pyarray(py),
        decoded.valid_iso,
        decoded.loc,
        decoded.lat,
        decoded.lon,
    ))
}

#[pyfunction]
fn threshold_metrics_catalog() -> PyResult<String> {
    serde_json::to_string(&sharpmod_weather::threshold_catalog::metrics_catalog())
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

type PyMetricControl = (String, String, String, u8, f64, f64, f64, f64, bool);

#[pyfunction]
fn threshold_control_for(key: &str) -> PyMetricControl {
    let entry = sharpmod_weather::threshold_catalog::control_for(key);
    (
        entry.key,
        entry.label,
        entry.units,
        entry.decimals,
        entry.minimum,
        entry.maximum,
        entry.step,
        entry.suggested,
        entry.derived,
    )
}

#[pyfunction]
fn threshold_fraction_text(numerator: isize, denominator: isize, decimals: usize) -> String {
    sharpmod_weather::threshold_catalog::fraction_text(numerator, denominator, decimals)
}

#[pyfunction]
#[pyo3(signature = (metric, operator, value, upper=None, units=""))]
fn threshold_condition_summary(
    metric: &str,
    operator: &str,
    value: f64,
    upper: Option<f64>,
    units: &str,
) -> String {
    sharpmod_weather::threshold_catalog::condition_summary(metric, operator, value, upper, units)
}

#[pyfunction]
#[pyo3(signature = (operator, value, upper, candidate))]
fn threshold_evaluate_condition(
    operator: &str,
    value: f64,
    upper: Option<f64>,
    candidate: f64,
) -> Option<bool> {
    sharpmod_weather::threshold_catalog::evaluate_condition(operator, value, upper, candidate)
}

#[pyfunction]
fn threshold_export_csv(results_json: &str) -> PyResult<String> {
    let results: Vec<sharpmod_weather::threshold_catalog::CsvResultInput> =
        serde_json::from_str(results_json)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
    sharpmod_weather::threshold_catalog::export_csv_text(&results).map_err(PyRuntimeError::new_err)
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(radar_velocity_tilts, module)?)?;
    module.add_function(wrap_pyfunction!(radar_level2_tilts, module)?)?;
    module.add_function(wrap_pyfunction!(radar_level2_frame, module)?)?;
    module.add_function(wrap_pyfunction!(radar_sites, module)?)?;
    module.add_function(wrap_pyfunction!(australian_radar_frame, module)?)?;
    module.add_function(wrap_pyfunction!(radar_site_frame, module)?)?;
    module.add_function(wrap_pyfunction!(radar_level3_scans, module)?)?;
    module.add_function(wrap_pyfunction!(clear_weather_cache, module)?)?;
    module.add_function(wrap_pyfunction!(weather_alerts, module)?)?;
    module.add_function(wrap_pyfunction!(weather_alert_detail, module)?)?;
    if std::env::var("SHARPPY_LOCAL_SPOTTER_NETWORK").as_deref() == Ok("1") {
        module.add_function(wrap_pyfunction!(spotter_positions, module)?)?;
    }
    module.add_function(wrap_pyfunction!(place_labels_json, module)?)?;
    module.add_function(wrap_pyfunction!(is_conus_point, module)?)?;
    module.add_function(wrap_pyfunction!(offline_conus_town_name, module)?)?;
    module.add_function(wrap_pyfunction!(spc_outlook_candidates, module)?)?;
    module.add_function(wrap_pyfunction!(spc_outlook_parse, module)?)?;
    module.add_function(wrap_pyfunction!(spc_outlook_fetch, module)?)?;
    module.add_function(wrap_pyfunction!(spc_outlook_clear_cache, module)?)?;
    module.add_function(wrap_pyfunction!(spc_outlook_discussion, module)?)?;
    module.add_function(wrap_pyfunction!(wpc_outlook_bridge, module)?)?;
    module.add_function(wrap_pyfunction!(uwyo_parse_stations, module)?)?;
    module.add_function(wrap_pyfunction!(uwyo_decode_text, module)?)?;
    module.add_function(wrap_pyfunction!(radar_wms_capabilities, module)?)?;
    module.add_function(wrap_pyfunction!(radar_mosaic_frame, module)?)?;
    module.add_function(wrap_pyfunction!(threshold_metrics_catalog, module)?)?;
    module.add_function(wrap_pyfunction!(threshold_control_for, module)?)?;
    module.add_function(wrap_pyfunction!(threshold_fraction_text, module)?)?;
    module.add_function(wrap_pyfunction!(threshold_condition_summary, module)?)?;
    module.add_function(wrap_pyfunction!(threshold_evaluate_condition, module)?)?;
    module.add_function(wrap_pyfunction!(threshold_export_csv, module)?)?;
    module.add(
        "WeatherHistoryUnavailable",
        module.py().get_type::<WeatherHistoryUnavailable>(),
    )?;
    module.add(
        "WeatherRadarScanMissing",
        module.py().get_type::<WeatherRadarScanMissing>(),
    )?;
    module.add(
        "UwyoStationUnavailable",
        module.py().get_type::<UwyoStationUnavailable>(),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlook_response_preserves_rings_and_optional_fields() {
        let input = br#"{"features":[{
            "geometry":{"type":"Polygon","coordinates":[
                [[-97.12346,35],[-96,35],[-96,36],[-97.12346,35]],
                [[-96.8,35.1],[-96.5,35.1],[-96.5,35.2],[-96.8,35.1]]
            ]},
            "properties":{"dn":1,"outlook":"Marginal (At Least 5%)",
                          "start_time":"2026-11-25 12:00:00","end_time":"2026-11-26 12:00:00"}
        }]}"#;
        let layer = sharpmod_weather::wpc_outlook::parse_wpc_geojson(input, 1, "test")
            .unwrap()
            .unwrap();
        let discussion = OutlookDiscussion {
            headline: "Rainfall".into(),
            summary: "Summary".into(),
            sections: Vec::new(),
            issued: None,
            source_url: "test".into(),
        };
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let json = PyModule::import(py, "json")?;
            let when = OffsetDateTime::UNIX_EPOCH;
            let response = wpc_outlook_response(
                py,
                &json,
                "ero",
                when,
                true,
                Some((Arc::new(layer), Some(discussion))),
            )?;
            let outlook = response.get_item("outlook")?;
            let rings = outlook.get_item("areas")?.get_item(0)?.get_item("rings")?;
            let expected = json.call_method1(
                "loads",
                ("[[[-97.1235,35],[-96,35],[-96,36]],[[-96.8,35.1],[-96.5,35.1],[-96.5,35.2]]]",),
            )?;
            assert!(rings.eq(expected)?);
            assert!(outlook.contains("affected_states")?);
            assert_eq!(
                outlook
                    .get_item("discussion")?
                    .get_item("headline")?
                    .extract::<String>()?,
                "Rainfall"
            );
            let empty = wpc_outlook_response(py, &json, "ero", when, false, None)?;
            assert!(empty.get_item("outlook")?.is_none());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn spc_outlook_parse_honours_require_qualified_flag() {
        let poly = serde_json::json!({
            "type": "Polygon",
            "coordinates": [[[-98.0, 35.0], [-95.0, 35.0], [-95.0, 37.0], [-98.0, 37.0], [-98.0, 35.0]]]
        });
        let mut features: Vec<serde_json::Value> = (0..256)
            .map(|_| {
                serde_json::json!({
                    "type": "Feature",
                    "properties": { "DN": 3, "LABEL": "MRGL" },
                    "geometry": poly
                })
            })
            .collect();
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": {
                "DN": 8,
                "LABEL": "HIGH",
                "VALID": "202303311630",
                "EXPIRE": "202304011200",
                "ISSUE": "202303311619"
            },
            "geometry": poly
        }));
        let late_only = serde_json::json!({
            "type": "FeatureCollection",
            "features": features
        })
        .to_string()
        .into_bytes();
        let intact = serde_json::json!({
            "type": "FeatureCollection",
            "features": [{
                "type": "Feature",
                "properties": {
                    "DN": 4,
                    "LABEL": "SLGT",
                    "VALID": "202303311300",
                    "EXPIRE": "202304011200",
                    "ISSUE": "202303311245"
                },
                "geometry": poly
            }]
        })
        .to_string()
        .into_bytes();

        Python::initialize();
        Python::attach(|py| {
            let direct = spc_outlook_parse(py, &late_only, "u", 1, "Day 1", "cat", false).unwrap();
            let parsed =
                sharpmod_weather::bridge_cache::deserialize_literal_json_str(&direct).unwrap();
            assert_eq!(parsed["valid_from"].as_str(), Some("2023-03-31T16:30:00Z"));
            assert_eq!(parsed["valid_to"].as_str(), Some("2023-04-01T12:00:00Z"));

            let err = spc_outlook_parse(py, &late_only, "u", 1, "Day 1", "cat", true).unwrap_err();
            assert!(err.is_instance_of::<PyValueError>(py));

            let ok = spc_outlook_parse(py, &intact, "u", 1, "Day 1", "cat", true).unwrap();
            let ok_val = sharpmod_weather::bridge_cache::deserialize_literal_json_str(&ok).unwrap();
            assert_eq!(ok_val["areas"].as_array().unwrap().len(), 1);
        });
    }
}
