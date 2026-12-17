use pyo3::exceptions::{PyOSError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple};
use ring::digest::{digest, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{Map, Number, Value};
use sharpmod_weather::bridge_cache::{
    collect_live_cache_entries, compress_gzip_level1, now_epoch_seconds,
    read_gzip_json_object_from_bytes, read_live_cache_file, scan_storage_files,
    write_bytes_atomically,
};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use time::OffsetDateTime;

const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
static LIVE_CACHE_LOCK: Mutex<()> = Mutex::new(());

fn py_to_json(obj: &Bound<'_, PyAny>, _sort_keys: bool) -> PyResult<Value> {
    if obj.is_none() {
        return Ok(Value::Null);
    }
    if obj.is_instance_of::<PyBool>() {
        return Ok(Value::Bool(obj.extract::<bool>()?));
    }
    if obj.is_instance_of::<PyInt>() {
        if let Ok(v) = obj.extract::<i64>() {
            return Ok(Value::Number(Number::from(v)));
        }
        if let Ok(v) = obj.extract::<u64>() {
            return Ok(Value::Number(Number::from(v)));
        }
        return Err(PyValueError::new_err("integer out of range for JSON"));
    }
    if obj.is_instance_of::<PyFloat>() {
        let v = obj.extract::<f64>()?;
        let Some(num) = Number::from_f64(v) else {
            return Err(PyValueError::new_err(
                "Out of range float values are not JSON compliant",
            ));
        };
        return Ok(Value::Number(num));
    }
    if let Ok(s) = obj.cast::<PyString>() {
        return Ok(Value::String(s.to_str()?.to_owned()));
    }
    if let Ok(dict) = obj.cast::<PyDict>() {
        // Without `serde_json/preserve_order`, `Map` is already a `BTreeMap`.
        let mut map = Map::new();
        for (k, v) in dict.iter() {
            let key_str = if let Some(s) = k.cast::<PyString>().ok().and_then(|s| s.to_str().ok()) {
                s.to_owned()
            } else if k.is_instance_of::<PyBool>()
                || k.is_instance_of::<PyInt>()
                || k.is_instance_of::<PyFloat>()
                || k.is_none()
            {
                k.str()?.to_str()?.to_owned()
            } else {
                return Err(PyTypeError::new_err(
                    "keys must be str, int, float, bool or None",
                ));
            };
            map.insert(key_str, py_to_json(&v, _sort_keys)?);
        }
        return Ok(Value::Object(map));
    }
    if obj.is_instance_of::<PyList>() || obj.is_instance_of::<PyTuple>() {
        let mut items = Vec::with_capacity(obj.len().unwrap_or(0));
        for elem in obj.try_iter()? {
            items.push(py_to_json(&elem?, _sort_keys)?);
        }
        return Ok(Value::Array(items));
    }
    if let Ok(v) = obj.extract::<i64>() {
        return Ok(Value::Number(Number::from(v)));
    }
    if let Ok(v) = obj.extract::<f64>() {
        let Some(num) = Number::from_f64(v) else {
            return Err(PyValueError::new_err(
                "Out of range float values are not JSON compliant",
            ));
        };
        return Ok(Value::Number(num));
    }
    Err(PyTypeError::new_err("Object is not JSON serializable"))
}

fn json_to_py(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    match value {
        Value::Null => Ok(py.None()),
        Value::Bool(b) => Ok(b.into_pyobject(py)?.to_owned().into_any().unbind()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i.into_pyobject(py)?.into_any().unbind())
            } else if let Some(u) = n.as_u64() {
                Ok(u.into_pyobject(py)?.into_any().unbind())
            } else if let Some(f) = n.as_f64() {
                Ok(f.into_pyobject(py)?.into_any().unbind())
            } else {
                Ok(py.None())
            }
        }
        Value::String(s) => Ok(s.into_pyobject(py)?.into_any().unbind()),
        Value::Array(items) => {
            let mut list_items = Vec::with_capacity(items.len());
            for item in items {
                list_items.push(json_to_py(py, item)?);
            }
            Ok(PyList::new(py, list_items)?.into_any().unbind())
        }
        Value::Object(map) => {
            let dict = PyDict::new(py);
            for (k, v) in map {
                dict.set_item(k, json_to_py(py, v)?)?;
            }
            Ok(dict.into_any().unbind())
        }
    }
}

fn json_map_to_py<'py>(py: Python<'py>, map: Map<String, Value>) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (k, v) in map {
        dict.set_item(k, json_to_py(py, &v)?)?;
    }
    Ok(dict)
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = Vec::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[usize::from(b >> 4)]);
        out.push(HEX[usize::from(b & 0x0F)]);
    }
    String::from_utf8(out).expect("hex table produces ASCII")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let out = digest(&SHA256, bytes);
    encode_hex_lower(out.as_ref())
}

fn random_hex8() -> Result<String, PyErr> {
    let mut bytes = [0u8; 8];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| PyOSError::new_err("system RNG unavailable"))?;
    Ok(encode_hex_lower(&bytes))
}

#[pyfunction]
fn live_cache_digest(method: &str, params: &Bound<'_, PyAny>) -> PyResult<String> {
    let params_json = py_to_json(params, true)?;
    let pair = Value::Array(vec![Value::String(method.to_string()), params_json]);
    let canonical = serde_json::to_vec(&pair).map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(sha256_hex(&canonical))
}

#[pyfunction]
fn live_cache_ttl(method: &str, params: &Bound<'_, PyAny>) -> f64 {
    if !matches!(
        method,
        "radar.mosaic" | "radar.site" | "satellite.goes" | "alerts.weather"
    ) {
        return 60.0;
    }
    let Ok(raw_obj) = params.get_item(pyo3::intern!(params.py(), "valid_time")) else {
        return 60.0;
    };
    let Ok(raw_str) = raw_obj.cast::<PyString>() else {
        return 60.0;
    };
    let Ok(raw_time) = raw_str.to_str() else {
        return 60.0;
    };
    let mut stack = [0u8; 64];
    let normalized: std::borrow::Cow<'_, str> = if let Some(prefix) = raw_time.strip_suffix('Z') {
        if !prefix.contains('Z') && prefix.len() + 6 <= stack.len() {
            stack[..prefix.len()].copy_from_slice(prefix.as_bytes());
            stack[prefix.len()..prefix.len() + 6].copy_from_slice(b"+00:00");
            let text = std::str::from_utf8(&stack[..prefix.len() + 6])
                .expect("stack timestamp buffer remains valid UTF-8");
            std::borrow::Cow::Borrowed(text)
        } else {
            std::borrow::Cow::Owned(raw_time.replace('Z', "+00:00"))
        }
    } else if raw_time.contains('Z') {
        std::borrow::Cow::Owned(raw_time.replace('Z', "+00:00"))
    } else {
        std::borrow::Cow::Borrowed(raw_time)
    };
    let when = if let Ok(dt) = OffsetDateTime::parse(
        normalized.as_ref(),
        &time::format_description::well_known::Iso8601::DEFAULT,
    ) {
        dt
    } else if let Ok(date_time) = time::PrimitiveDateTime::parse(
        normalized.as_ref(),
        &time::format_description::well_known::Iso8601::DEFAULT,
    ) {
        date_time.assume_utc()
    } else {
        return 60.0;
    };

    let now = OffsetDateTime::now_utc();
    let now_minute = now
        .replace_second(0)
        .and_then(|d| d.replace_nanosecond(0))
        .unwrap_or(now);
    let cutoff = now - time::Duration::minutes(15);
    if (method == "alerts.weather" && when < now_minute) || when <= cutoff {
        return f64::INFINITY;
    }
    60.0
}

#[pyfunction]
#[pyo3(signature = (path, ttl_seconds, now_epoch_s = None, max_bytes = MAX_RESPONSE_BYTES))]
fn live_cache_read<'py>(
    py: Python<'py>,
    path: PathBuf,
    ttl_seconds: f64,
    now_epoch_s: Option<f64>,
    max_bytes: usize,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let now = now_epoch_s.unwrap_or_else(now_epoch_seconds);
    let Some(map) = read_live_cache_file(&path, ttl_seconds, now, max_bytes) else {
        return Ok(None);
    };
    Ok(Some(json_map_to_py(py, map)?))
}

#[pyfunction]
#[pyo3(signature = (path, result, max_entries = 128, max_bytes = 128 * 1024 * 1024, max_response_bytes = MAX_RESPONSE_BYTES, unlink_cb = None))]
fn live_cache_write(
    py: Python<'_>,
    path: PathBuf,
    result: &Bound<'_, PyAny>,
    max_entries: usize,
    max_bytes: u64,
    max_response_bytes: usize,
    unlink_cb: Option<&Bound<'_, PyAny>>,
) -> PyResult<()> {
    let value = py_to_json(result, false)?;
    let encoded = serde_json::to_vec(&value).map_err(|e| PyValueError::new_err(e.to_string()))?;
    if encoded.len() > max_response_bytes {
        return Ok(());
    }
    let compressed =
        compress_gzip_level1(&encoded).map_err(|e| PyOSError::new_err(e.to_string()))?;
    if (compressed.len() as u64) > max_bytes {
        return Ok(());
    }

    let unlink_target = match unlink_cb {
        Some(cb) => Some((
            cb.clone().unbind(),
            py.import("pathlib")?
                .getattr(pyo3::intern!(py, "Path"))?
                .unbind(),
        )),
        None => None,
    };
    let suffix = random_hex8()?;
    py.detach(move || {
        let _guard = LIVE_CACHE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let search_root = parent.parent().unwrap_or(parent);
        let Ok(entries) = collect_live_cache_entries(search_root, &path) else {
            return;
        };
        let mut total: u64 = entries.iter().map(|e| e.size).sum();
        let mut count = entries.len();
        let compressed_len = compressed.len() as u64;

        for entry in entries {
            if count < max_entries && total + compressed_len <= max_bytes {
                break;
            }
            let unlinked = match unlink_target.as_ref() {
                Some((cb, path_cls)) => Python::attach(|py| {
                    let missing_ok_key = pyo3::intern!(py, "missing_ok");
                    let Ok(py_path) = path_cls
                        .bind(py)
                        .call1((entry.path.to_string_lossy().as_ref(),))
                    else {
                        return false;
                    };
                    let kwargs = PyDict::new(py);
                    let _ = kwargs.set_item(missing_ok_key, true);
                    cb.bind(py).call((py_path,), Some(&kwargs)).is_ok()
                }),
                None => match fs::remove_file(&entry.path) {
                    Ok(()) => true,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => true,
                    Err(_) => false,
                },
            };
            if !unlinked {
                continue;
            }
            count -= 1;
            total = total.saturating_sub(entry.size);
        }

        if count >= max_entries || total + compressed_len > max_bytes {
            return;
        }

        let _ = write_bytes_atomically(&path, &compressed, &suffix);
    });
    Ok(())
}

#[pyfunction]
fn frame_cache_version(kind: &str, model: &str, product: &str, legacy: usize) -> PyResult<u8> {
    let precipitation_type = matches!(product, "prate-ptype" | "qpf-1h-ptype" | "refd-1km-ptype");
    if kind == "contours" {
        let versions = match product {
            // Do not satisfy a pressure-and-wind request with a saved wind-only frame.
            "tmp-2m-wind" | "dpt-2m-wind" | "thetae-2m" => [8, 7, 7],
            "tmp-2m" | "dpt-2m" if model == "refs" => [8, 7, 6],
            _ if product == "mslp" || precipitation_type => [8, 6, 5],
            _ if product.starts_with("hgt-wind-") => [6, 3, 1],
            _ => [1, 1, 1],
        };
        return versions
            .get(legacy)
            .copied()
            .ok_or_else(|| PyValueError::new_err("invalid contour cache revision"));
    }
    Ok(match kind {
        "grid" if precipitation_type => {
            if legacy == 0 {
                4
            } else {
                3
            }
        }
        "grid" => {
            if legacy == 0 {
                3
            } else {
                2
            }
        }
        _ => 1,
    })
}

#[pyfunction]
#[pyo3(signature = (compressed, max_bytes = 64 * 1024 * 1024))]
fn frame_cache_read_gzip<'py>(
    py: Python<'py>,
    compressed: &[u8],
    max_bytes: usize,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let Some(map) = read_gzip_json_object_from_bytes(compressed, max_bytes) else {
        return Ok(None);
    };
    Ok(Some(json_map_to_py(py, map)?))
}

#[pyfunction]
fn frame_cache_compress_gzip<'py>(
    py: Python<'py>,
    value: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyBytes>> {
    let json_val = py_to_json(value, false)?;
    let encoded =
        serde_json::to_vec(&json_val).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let compressed =
        compress_gzip_level1(&encoded).map_err(|e| PyOSError::new_err(e.to_string()))?;
    Ok(PyBytes::new(py, &compressed))
}

#[pyfunction]
fn storage_scan_files(
    root: Option<PathBuf>,
    patterns: Vec<String>,
    now_epoch_s: Option<f64>,
) -> PyResult<Vec<(String, u64, bool)>> {
    let Some(root_path) = root else {
        return Ok(Vec::new());
    };
    let cutoff = now_epoch_s.unwrap_or_else(now_epoch_seconds) - 3600.0;
    let items = scan_storage_files(&root_path, &patterns, cutoff)
        .map_err(|e| PyOSError::new_err(e.to_string()))?;
    Ok(items
        .into_iter()
        .map(|entry| {
            (
                entry.path.to_string_lossy().into_owned(),
                entry.size,
                entry.ready,
            )
        })
        .collect())
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(live_cache_digest, module)?)?;
    module.add_function(wrap_pyfunction!(live_cache_ttl, module)?)?;
    module.add_function(wrap_pyfunction!(live_cache_read, module)?)?;
    module.add_function(wrap_pyfunction!(live_cache_write, module)?)?;
    module.add_function(wrap_pyfunction!(frame_cache_version, module)?)?;
    module.add_function(wrap_pyfunction!(frame_cache_read_gzip, module)?)?;
    module.add_function(wrap_pyfunction!(frame_cache_compress_gzip, module)?)?;
    module.add_function(wrap_pyfunction!(storage_scan_files, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_frames_refresh_and_fall_back_only_to_saved_pressure_geometry() {
        for product in ["tmp-2m-wind", "dpt-2m-wind", "thetae-2m"] {
            for legacy in 0..3 {
                assert_eq!(
                    frame_cache_version("contours", "hrrr", product, legacy).unwrap(),
                    [8, 7, 7][legacy]
                );
            }
            assert_eq!(frame_cache_version("grid", "hrrr", product, 0).unwrap(), 3);
        }
        for (model, product, expected) in [
            ("refs", "tmp-2m", [8, 7, 6]),
            ("refs-m5", "qpf-1h-ptype", [8, 6, 5]),
            ("gfs", "prate-ptype", [8, 6, 5]),
            ("hrrr", "refd-1km-ptype", [8, 6, 5]),
            ("icon", "mslp", [8, 6, 5]),
            ("gfs", "hgt-wind-500", [6, 3, 1]),
            ("hrrr", "tmp-2m", [1, 1, 1]),
        ] {
            for (legacy, version) in expected.into_iter().enumerate() {
                assert_eq!(
                    frame_cache_version("contours", model, product, legacy).unwrap(),
                    version,
                    "{model} {product}"
                );
            }
        }
    }

    #[test]
    fn canonical_json_digest_is_order_independent() {
        Python::initialize();
        Python::attach(|py| {
            let d1 = PyDict::new(py);
            d1.set_item("b", 2).unwrap();
            d1.set_item("a", 1).unwrap();
            let d2 = PyDict::new(py);
            d2.set_item("a", 1).unwrap();
            d2.set_item("b", 2).unwrap();
            let h1 = live_cache_digest("radar.mosaic", d1.as_any()).unwrap();
            let h2 = live_cache_digest("radar.mosaic", d2.as_any()).unwrap();
            assert_eq!(h1, h2);
        });
    }

    #[test]
    fn hex_encoding_digest_edge_cases_and_ttl_match_expected() {
        Python::initialize();
        Python::attach(|py| {
            let bytes = [0x00u8, 0x0f, 0x10, 0x9a, 0xff];
            assert_eq!(encode_hex_lower(&bytes), "000f109aff");
            let digest = sha256_hex(b"sharppy");
            assert_eq!(digest.len(), 64);
            assert!(digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
            let rand1 = random_hex8().unwrap();
            let rand2 = random_hex8().unwrap();
            assert_eq!(rand1.len(), 16);
            assert!(rand1
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
            assert_ne!(rand1, rand2);

            let nested_a = PyDict::new(py);
            let sub_a = PyDict::new(py);
            sub_a.set_item("z", vec![true, false]).unwrap();
            sub_a.set_item("a", 1.5_f64).unwrap();
            nested_a.set_item("sub", sub_a).unwrap();
            nested_a.set_item(1_i64, "one").unwrap();

            let nested_b = PyDict::new(py);
            let sub_b = PyDict::new(py);
            sub_b.set_item("a", 1.5_f64).unwrap();
            sub_b.set_item("z", vec![true, false]).unwrap();
            nested_b.set_item(1_i64, "one").unwrap();
            nested_b.set_item("sub", sub_b).unwrap();
            assert_eq!(
                live_cache_digest("radar.mosaic", nested_a.as_any()).unwrap(),
                live_cache_digest("radar.mosaic", nested_b.as_any()).unwrap()
            );

            let bad_float = PyDict::new(py);
            bad_float.set_item("x", f64::NAN).unwrap();
            assert!(live_cache_digest("radar.mosaic", bad_float.as_any()).is_err());

            let expired = PyDict::new(py);
            expired
                .set_item("valid_time", "2020-01-01T00:00:00Z")
                .unwrap();
            assert!(live_cache_ttl("radar.mosaic", expired.as_any()).is_infinite());

            let future = PyDict::new(py);
            future
                .set_item("valid_time", "2099-01-01T00:00:00+00:00")
                .unwrap();
            assert_eq!(live_cache_ttl("radar.mosaic", future.as_any()), 60.0);

            let multi_z = PyDict::new(py);
            multi_z
                .set_item("valid_time", "2020-01-01T00:00:00ZZ")
                .unwrap();
            assert_eq!(live_cache_ttl("radar.mosaic", multi_z.as_any()), 60.0);

            let raw_surr = py.eval(c"{chr(0xD800): 1}", None, None).unwrap();
            let err = live_cache_digest("radar.mosaic", raw_surr.as_any()).unwrap_err();
            assert!(err.is_instance_of::<PyTypeError>(py));
        });
    }

    #[test]
    fn live_cache_write_does_not_deadlock_when_unlink_callback_releases_gil() {
        Python::initialize();
        let root =
            std::env::temp_dir().join(format!("sharppy-live-cache-gil-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let entry_dir = root.join("radar.mosaic");
        fs::create_dir_all(&entry_dir).unwrap();
        for idx in 0..3 {
            let file = entry_dir.join(format!("seed_{idx}.json.gz"));
            fs::write(&file, b"seed").unwrap();
        }
        let paths = [
            entry_dir
                .join("new_0.json.gz")
                .to_string_lossy()
                .into_owned(),
            entry_dir
                .join("new_1.json.gz")
                .to_string_lossy()
                .into_owned(),
        ];

        Python::attach(|py| {
            let locals = PyDict::new(py);
            py.run(
                c"
import time
def slow_unlink(path, missing_ok=False):
    time.sleep(0.02)
    path.unlink(missing_ok=missing_ok)
",
                None,
                Some(&locals),
            )
            .unwrap();
            let slow_unlink = locals.get_item("slow_unlink").unwrap().unwrap().unbind();
            let handles: Vec<_> = paths
                .into_iter()
                .map(|path| {
                    let cb = slow_unlink.clone_ref(py);
                    std::thread::spawn(move || {
                        Python::attach(|py| {
                            let payload = PyDict::new(py);
                            payload.set_item("ok", true).unwrap();
                            live_cache_write(
                                py,
                                PathBuf::from(&path),
                                payload.as_any(),
                                1,
                                8 * 1024 * 1024,
                                8 * 1024 * 1024,
                                Some(cb.bind(py)),
                            )
                            .unwrap();
                        });
                    })
                })
                .collect();
            py.detach(|| {
                for handle in handles {
                    handle.join().unwrap();
                }
            });
        });

        let _ = fs::remove_dir_all(&root);
    }
}
