//! Sounding views and PNG cache transactions through the existing Qt worker.
mod diagnostics;
mod files;
mod profile;
mod severe;
mod winter;
use files::{Image, ReadError, Staged};
use pyo3::{
    intern,
    prelude::*,
    types::{PyDict, PyString},
};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

const MAX_IMAGE_BYTES: usize = 6 * 1024 * 1024 - 4096;

fn bridge_error(py: Python<'_>, code: &str, message: impl ToString) -> PyErr {
    let message = message.to_string();
    match PyModule::import(py, intern!(py, "sharpmod.bridge.errors"))
        .and_then(|module| module.getattr(intern!(py, "BridgeError")))
        .and_then(|class| class.call1((code, &message, false)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(_) => pyo3::exceptions::PyValueError::new_err(message),
    }
}

fn failure(py: Python<'_>, message: impl ToString) -> PyErr {
    bridge_error(py, "RENDER_FAILED", message)
}

fn invalid_argument(py: Python<'_>, what: &str) -> PyErr {
    bridge_error(
        py,
        "INVALID_ARGUMENT",
        format!("The request was not valid: {what}."),
    )
}

fn read_error(py: Python<'_>, error: ReadError) -> PyErr {
    match error {
        ReadError::TooLarge => failure(py, "The sounding image is too large to send."),
        ReadError::Invalid(error) => failure(py, error),
        ReadError::Io(error) => {
            failure(py, format!("The sounding image could not be read: {error}"))
        }
    }
}

fn remove_file(py: Python<'_>, path: &Path) -> PyResult<()> {
    py.detach(|| match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    })
    .map_err(|error| {
        failure(
            py,
            format!("The cached sounding image could not be removed: {error}"),
        )
    })
}

fn cached_image(py: Python<'_>, path: &Path, limit: usize) -> PyResult<Option<Image>> {
    match py.detach(|| Image::read(path, limit)) {
        Ok(image) => Ok(Some(image)),
        Err(ReadError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(ReadError::Invalid(_) | ReadError::TooLarge) => {
            remove_file(py, path)?;
            Ok(None)
        }
        Err(error) => Err(read_error(py, error)),
    }
}

const RENDER_PARCELS: [&str; 5] = ["SFC", "ML", "FCST", "MU", "EFF"];
const IMAGE_MODES: [&str; 2] = ["hd", "uhd"];
const COLOR_STYLES: [&str; 3] = ["standard", "inverted", "protanopia"];

fn validate_choice(
    py: Python<'_>,
    value: Option<Bound<'_, PyAny>>,
    field_name: &str,
    allowed: &[&'static str],
    default: &'static str,
) -> PyResult<&'static str> {
    let Some(value) = value else {
        return Ok(default);
    };
    let reject = || {
        invalid_argument(
            py,
            &format!("{field_name} must be one of {}", allowed.join(", ")),
        )
    };
    let text = value.cast::<PyString>().map_err(|_| reject())?;
    let raw = text.to_str().map_err(|_| reject())?;
    allowed
        .iter()
        .copied()
        .find(|&choice| choice == raw)
        .ok_or_else(reject)
}

struct Request<'py> {
    cache: Bound<'py, PyAny>,
    entry: Bound<'py, PyAny>,
    source: PathBuf,
    root: PathBuf,
    parcel: &'static str,
    mode: &'static str,
    style: &'static str,
}

impl<'py> Request<'py> {
    fn new(py: Python<'py>, params: &Bound<'py, PyDict>, interactive: bool) -> PyResult<Self> {
        let required: &[&str] = if interactive {
            &["sounding_id", "view"]
        } else {
            &["sounding_id"]
        };
        let mut sounding_id_obj: Option<Bound<'py, PyAny>> = None;
        let mut parcel_obj: Option<Bound<'py, PyAny>> = None;
        let mut mode_obj: Option<Bound<'py, PyAny>> = None;
        let mut style_obj: Option<Bound<'py, PyAny>> = None;
        let mut has_view = false;
        let mut need_key_error = false;
        for (key, value) in params.iter() {
            if let Ok(key_py) = key.cast::<PyString>() {
                if let Ok(key_str) = key_py.to_str() {
                    match key_str {
                        "sounding_id" => sounding_id_obj = Some(value),
                        "view" if interactive => has_view = true,
                        "parcel" => parcel_obj = Some(value),
                        "image_mode" => mode_obj = Some(value),
                        "color_style" => style_obj = Some(value),
                        _ => {
                            need_key_error = true;
                            break;
                        }
                    }
                    continue;
                }
            }
            need_key_error = true;
            break;
        }
        if need_key_error || sounding_id_obj.is_none() || (interactive && !has_view) {
            let mut present = Vec::with_capacity(params.len());
            for key in params.keys() {
                let key = key
                    .extract::<String>()
                    .map_err(|_| invalid_argument(py, "object keys must be text"))?;
                present.push(key);
            }
            let req_vec: Vec<String> = required.iter().map(|s| (*s).to_owned()).collect();
            let opt_vec: Vec<String> = ["parcel", "image_mode", "color_style"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            crate::profile_and_progress_rules::param_keys_core(&present, &req_vec, &opt_vec)
                .map_err(|message| invalid_argument(py, &message))?;
        }
        let sounding_id =
            sounding_id_obj.ok_or_else(|| invalid_argument(py, "sounding_id must be text"))?;
        let cache = PyModule::import(py, intern!(py, "sharpmod.bridge.sounding_cache"))?
            .call_method0(intern!(py, "cache"))?;
        let entry = cache.call_method1(intern!(py, "get"), (sounding_id,))?;
        let parcel = validate_choice(py, parcel_obj, "parcel", &RENDER_PARCELS, "MU")?;
        let mode = validate_choice(
            py,
            mode_obj,
            "image_mode",
            &IMAGE_MODES,
            if interactive { "uhd" } else { "hd" },
        )?;
        let style = validate_choice(py, style_obj, "color_style", &COLOR_STYLES, "standard")?;
        Ok(Self {
            source: entry.getattr(intern!(py, "path"))?.extract()?,
            root: cache.getattr(intern!(py, "renders"))?.extract()?,
            cache,
            entry,
            parcel,
            mode,
            style,
        })
    }

    fn render_in_worker(
        &self,
        py: Python<'py>,
        staged: &Staged,
        view: Option<&Bound<'py, PyDict>>,
        mode: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let kwargs = PyDict::new(py);
        kwargs.set_item(intern!(py, "color_style"), self.style)?;
        if let Some(view) = view {
            kwargs.set_item(intern!(py, "view"), view)?;
        }
        let client = PyModule::import(py, intern!(py, "sharpmod.bridge.render_client"))?
            .call_method0(intern!(py, "client"))?;
        client.call_method(
            intern!(py, "render"),
            (&self.source, &staged.image, self.parcel, mode),
            Some(&kwargs),
        )
    }

    fn render(
        &self,
        py: Python<'py>,
        staged: &Staged,
        view: Option<&Bound<'py, PyDict>>,
        limit: usize,
    ) -> PyResult<(Image, Bound<'py, PyAny>)> {
        let metadata = self.render_in_worker(py, staged, view, self.mode)?;
        Ok((
            py.detach(|| Image::read(&staged.image, limit))
                .map_err(|error| read_error(py, error))?,
            metadata,
        ))
    }

    fn output(&self, parcel: &str) -> PyResult<PathBuf> {
        let py = self.cache.py();
        self.cache
            .call_method1(
                intern!(py, "render_path"),
                (
                    self.entry.getattr(intern!(py, "sounding_id"))?,
                    parcel,
                    self.mode,
                ),
            )?
            .extract()
    }
}

fn locked<'py, T>(
    entry: &Bound<'py, PyAny>,
    operation: impl FnOnce() -> PyResult<T>,
) -> PyResult<T> {
    let py = entry.py();
    let lock = entry.getattr(intern!(py, "render_lock"))?;
    lock.call_method0(intern!(py, "__enter__"))?;
    let result = operation();
    let released = lock.call_method1(intern!(py, "__exit__"), (py.None(), py.None(), py.None()));
    result.and_then(|value| {
        released?;
        Ok(value)
    })
}

fn publish(py: Python<'_>, staged: &Staged, output: &Path) -> PyResult<()> {
    py.detach(|| fs::rename(&staged.image, output))
        .map_err(|error| {
            failure(
                py,
                format!("The sounding image could not be cached: {error}"),
            )
        })
}

#[pyfunction]
#[pyo3(signature = (params, max_bytes=MAX_IMAGE_BYTES))]
fn render_sounding_png<'py>(
    py: Python<'py>,
    params: &Bound<'py, PyDict>,
    max_bytes: usize,
) -> PyResult<Bound<'py, PyDict>> {
    let request = Request::new(py, params, false)?;
    let limit = max_bytes.min(MAX_IMAGE_BYTES);
    let output = request.output(&format!("{}-{}", request.parcel, request.style))?;
    let image = locked(&request.entry, || {
        if let Some(image) = cached_image(py, &output, limit)? {
            return Ok(image);
        }
        let staged = py.detach(|| Staged::new(&request.root))?;
        let (image, _) = request.render(py, &staged, None, limit)?;
        publish(py, &staged, &output)?;
        Ok(image)
    })?;
    let (encoded, width, height, length) = py.detach(|| image.encoded());
    let result = PyDict::new(py);
    result.set_item(
        intern!(py, "sounding_id"),
        request.entry.getattr(intern!(py, "sounding_id"))?,
    )?;
    result.set_item(intern!(py, "parcel"), request.parcel)?;
    result.set_item(intern!(py, "image_mode"), request.mode)?;
    result.set_item(intern!(py, "width"), width)?;
    result.set_item(intern!(py, "height"), height)?;
    result.set_item(intern!(py, "byte_length"), length)?;
    result.set_item(intern!(py, "png_base64"), encoded)?;
    Ok(result)
}

fn image_keys<'py>(renders: &Bound<'py, PyAny>, path: &Path) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py = renders.py();
    let mut keys = Vec::new();
    for item in renders.call_method0(intern!(py, "items"))?.try_iter()? {
        let item = item?;
        if item.get_item(1)?.get_item(0)?.extract::<PathBuf>()? == path {
            keys.push(item.get_item(0)?);
        }
    }
    Ok(keys)
}

fn newest_image_key<'py>(
    renders: &Bound<'py, PyAny>,
    cached_out: &Bound<'py, PyAny>,
    path: &Path,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let py = renders.py();
    let items = renders
        .call_method0(intern!(py, "items"))?
        .call_method0(intern!(py, "__reversed__"))?;
    for item in items.try_iter()? {
        let item = item?;
        let item_out = item.get_item(1)?.get_item(0)?;
        let matches = if item_out.is(cached_out) {
            true
        } else if item_out.get_type().is(cached_out.get_type()) {
            item_out.eq(cached_out)?
        } else {
            item_out.extract::<PathBuf>()? == path
        };
        if matches {
            return Ok(Some(item.get_item(0)?));
        }
    }
    Ok(None)
}

fn prune(renders: &Bound<'_, PyAny>, max_images: usize) -> PyResult<()> {
    let py = renders.py();
    if renders.len()? <= max_images {
        return Ok(());
    }
    let mut kept = HashSet::new();
    let mut evicted = HashSet::new();
    let mut expired = Vec::new();
    let mut aliases_left = max_images - 1;
    // The newest key for each file is its resolved view. Extra request keys
    // have their own budget so they can never displace a resolved view.
    let items = renders
        .call_method0(intern!(py, "items"))?
        .call_method0(intern!(py, "__reversed__"))?;
    for item in items.try_iter()? {
        let item = item?;
        let path: PathBuf = item.get_item(1)?.get_item(0)?.extract()?;
        if kept.contains(&path) {
            if aliases_left > 0 {
                aliases_left -= 1;
                continue;
            }
        } else if kept.len() < max_images {
            kept.insert(path);
            continue;
        } else {
            evicted.insert(path);
        }
        expired.push(item.get_item(0)?);
    }
    for key in expired {
        renders.del_item(key)?;
    }
    for path in evicted {
        if let Err(error) = remove_file(py, &path) {
            PyModule::import(py, intern!(py, "logging"))?
                .call_method1(intern!(py, "getLogger"), (intern!(py, "sharpmod.bridge"),))?
                .call_method1(
                    intern!(py, "warning"),
                    (
                        "could not remove cached sounding image %s",
                        error.to_string(),
                    ),
                )?;
        }
    }
    Ok(())
}

#[pyfunction]
#[pyo3(signature = (params, max_bytes=MAX_IMAGE_BYTES, max_cached=4))]
fn render_sounding_view<'py>(
    py: Python<'py>,
    params: &Bound<'py, PyDict>,
    max_bytes: usize,
    max_cached: usize,
) -> PyResult<Bound<'py, PyDict>> {
    let request = Request::new(py, params, true)?;
    let view = crate::sounding_view::validate_sounding_view(
        py,
        &params.get_item(intern!(py, "view"))?.unwrap(),
    )?;
    let time: usize = view
        .get_item(intern!(py, "timeIndex"))?
        .unwrap()
        .extract()?;
    let count: usize = request
        .entry
        .getattr(intern!(py, "summary"))?
        .get_item(intern!(py, "time_count"))?
        .extract()?;
    if time >= count.max(1) {
        return Err(invalid_argument(
            py,
            "timeIndex is outside this sounding's times",
        ));
    }
    let profile_data = view.contains(intern!(py, "profileData"))?;
    if profile_data || view.contains(intern!(py, "measureWind"))? {
        return locked(&request.entry, || {
            // Use the same fresh configuration directory as an HD image render.
            let staged = py.detach(|| Staged::new(&request.root))?;
            let metadata = request.render_in_worker(py, &staged, Some(&view), "hd")?;
            let result = PyDict::new(py);
            let key = if profile_data {
                intern!(py, "profile")
            } else {
                intern!(py, "maximumWindKt")
            };
            result.set_item(key, metadata.get_item(key)?)?;
            Ok(result)
        });
    }
    let limit = max_bytes.min(MAX_IMAGE_BYTES);
    let api = PyModule::import(py, intern!(py, "sharpmod.bridge.sounding_view"))?;
    let render_key = intern!(py, "_render_key");
    let key: String = api
        .call_method1(
            render_key,
            (request.parcel, request.mode, &view, request.style),
        )?
        .extract()?;
    let k_view_renders = intern!(py, "view_renders");
    let k_move_to_end = intern!(py, "move_to_end");
    let k_edits = intern!(py, "edits");
    let (image, metadata) = locked(&request.entry, || {
        let renders = request.entry.getattr(k_view_renders)?;
        let cached = renders.call_method1(intern!(py, "get"), (&key,))?;
        if !cached.is_none() {
            let cached_out = cached.get_item(0)?;
            let output: PathBuf = cached_out.extract()?;
            if let Some(image) = cached_image(py, &output, limit)? {
                let resolved = newest_image_key(&renders, &cached_out, &output)?
                    .expect("cache hit is indexed");
                renders.call_method1(k_move_to_end, (&key,))?;
                if !resolved.eq(&key)? {
                    renders.call_method1(k_move_to_end, (resolved,))?;
                }
                return Ok((image, cached.get_item(1)?));
            }
            for key in image_keys(&renders, &output)? {
                renders.del_item(key)?;
            }
        }
        let staged = py.detach(|| Staged::new(&request.root))?;
        let (image, metadata) = request.render(py, &staged, Some(&view), limit)?;
        let resolved = view.copy()?;
        resolved.set_item(k_edits, metadata.get_item(k_edits)?)?;
        let k_drag = intern!(py, "drag");
        if resolved.contains(k_drag)? {
            resolved.del_item(k_drag)?;
        }
        let resolved_key: String = api
            .call_method1(
                render_key,
                (request.parcel, request.mode, &resolved, request.style),
            )?
            .extract()?;
        let output = request.output(&format!("{}-{resolved_key}", request.parcel))?;
        publish(py, &staged, &output)?;
        if key != resolved_key {
            renders.set_item(&key, (&output, &metadata))?;
            renders.call_method1(k_move_to_end, (&key,))?;
        }
        renders.set_item(&resolved_key, (&output, &metadata))?;
        renders.call_method1(k_move_to_end, (&resolved_key,))?;
        prune(&renders, max_cached.max(1))?;
        Ok((image, metadata))
    })?;
    let (encoded, width, height, _) = py.detach(|| image.encoded());
    let result = PyDict::new(py);
    result.set_item(intern!(py, "image"), encoded)?;
    result.set_item(intern!(py, "width"), width)?;
    result.set_item(intern!(py, "height"), height)?;
    result.update(metadata.cast::<PyDict>()?.as_mapping())?;
    Ok(result)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(profile::sounding_plot_data, module)?)?;
    module.add_function(wrap_pyfunction!(render_sounding_png, module)?)?;
    module.add_function(wrap_pyfunction!(render_sounding_view, module)?)
}

#[cfg(test)]
mod tests;
