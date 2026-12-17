//! Bounded opened-profile registry; a request keeps its source files alive.
use pyo3::{
    exceptions::{PyKeyError, PyValueError},
    prelude::*,
};
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

fn ordinary(path: &Path) -> io::Result<bool> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let link = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let link = metadata.file_type().is_symlink();
    if link {
        return Err(io::Error::other(
            "sounding cleanup refuses links and junctions",
        ));
    }
    if !metadata.is_file() && !metadata.is_dir() {
        return Err(io::Error::other("sounding cleanup refuses special files"));
    }
    Ok(metadata.is_dir())
}

fn remove(path: &Path) -> io::Result<()> {
    if ordinary(path)? {
        // Validate the whole disposable tree before changing any descendant.
        let mut pending = vec![path.to_owned()];
        while let Some(directory) = pending.pop() {
            for child in fs::read_dir(directory)? {
                let child = child?.path();
                if ordinary(&child)? {
                    pending.push(child);
                }
            }
        }
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn valid_id(id: &str) -> PyResult<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(PyValueError::new_err("invalid cache-owned sounding ID"));
    }
    Ok(())
}

fn cleanup(root: &Path, renders: &Path, id: &str) -> io::Result<()> {
    let id_bytes = id.as_bytes();
    for (directory, rendering) in [(root, false), (renders, true)] {
        if !ordinary(directory)? {
            return Err(io::Error::other("sounding cache root is not a directory"));
        }
        let mut paths = Vec::new();
        for item in fs::read_dir(directory)? {
            let item = item?;
            let name = item.file_name();
            let Some(suffix) = name.as_encoded_bytes().strip_prefix(id_bytes) else {
                continue;
            };
            let owned = if rendering {
                suffix.starts_with(b"-")
            } else {
                suffix.is_empty() || suffix.starts_with(b".") || suffix.starts_with(b"-")
            };
            if owned {
                paths.push(item.path());
            }
        }
        for path in paths {
            match remove(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                other => other?,
            }
        }
    }
    Ok(())
}

struct CacheDirs {
    root: PathBuf,
    renders: PathBuf,
}

#[derive(Default)]
struct OwnerState {
    in_flight: usize,
    committed: bool,
    abandoned: bool,
}

#[pyclass(frozen, module = "sharpmod_rs")]
struct SoundingFiles {
    dirs: Arc<CacheDirs>,
    id: Arc<str>,
    state: Mutex<OwnerState>,
}

impl SoundingFiles {
    fn state(&self) -> MutexGuard<'_, OwnerState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn is_committed(&self) -> bool {
        self.state().committed
    }

    fn try_adopt(&self) -> bool {
        let mut state = self.state();
        if state.abandoned {
            return false;
        }
        state.in_flight += 1;
        true
    }

    fn commit_adoption(&self) {
        let mut state = self.state();
        state.in_flight -= 1;
        state.committed = true;
    }

    fn abandon_adoption(&self) -> bool {
        let mut state = self.state();
        state.in_flight -= 1;
        if !state.committed && state.in_flight == 0 && !state.abandoned {
            state.abandoned = true;
            true
        } else {
            false
        }
    }
}

impl Drop for SoundingFiles {
    fn drop(&mut self) {
        if !self.is_committed() {
            return;
        }
        if let Err(error) = cleanup(&self.dirs.root, &self.dirs.renders, &self.id) {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("sounding file cleanup failed for {}: {error}", self.id);
            }
        }
    }
}

fn rollback_owner(
    py: Python<'_>,
    entry: &Bound<'_, PyAny>,
    cache_files_attr: &Bound<'_, pyo3::types::PyString>,
    owner_py: &Py<SoundingFiles>,
) {
    if owner_py.get().abandon_adoption() {
        if let Ok(Some(cur)) = entry.getattr_opt(cache_files_attr) {
            if cur.is(owner_py.bind(py)) {
                let _ = entry.delattr(cache_files_attr);
            }
        }
    }
}

struct CachedProfile {
    id: Arc<str>,
    value: Py<PyAny>,
    retained: bool,
}

#[derive(Default)]
struct Entries {
    profiles: VecDeque<CachedProfile>,
    retained_count: usize,
}

#[pyclass(module = "sharpmod_rs")]
struct SoundingEntries {
    dirs: Arc<CacheDirs>,
    maximum: usize,
    entries: Mutex<Entries>,
}

impl SoundingEntries {
    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }
}

#[pymethods]
impl SoundingEntries {
    #[new]
    fn new(root: PathBuf, renders: PathBuf, maximum: usize) -> PyResult<Self> {
        if maximum == 0 {
            return Err(PyValueError::new_err(
                "sounding cache capacity must be positive",
            ));
        }
        Ok(Self {
            dirs: Arc::new(CacheDirs {
                root: fs::canonicalize(root)?,
                renders: fs::canonicalize(renders)?,
            }),
            maximum,
            entries: Mutex::new(Entries::default()),
        })
    }

    fn add(&self, py: Python<'_>, entry: &Bound<'_, PyAny>) -> PyResult<()> {
        let id_obj = entry.getattr(pyo3::intern!(py, "sounding_id"))?;
        let id: &str = id_obj.extract()?;
        valid_id(id)?;
        {
            let mut entries = self.entries();
            if let Some(position) = entries.profiles.iter().rposition(|item| &*item.id == id) {
                if !entries.profiles[position].value.bind(py).is(entry) {
                    return Err(PyValueError::new_err(
                        "a different sounding already owns this ID",
                    ));
                }
                if position + 1 != entries.profiles.len() {
                    let same = entries.profiles.remove(position).unwrap();
                    entries.profiles.push_back(same);
                }
                return Ok(());
            }
            if entries.profiles.len() >= self.maximum
                && entries.retained_count >= entries.profiles.len()
            {
                return Err(PyValueError::new_err(
                    "sounding cache is full of retained profiles",
                ));
            }
        }
        let cache_files_attr = pyo3::intern!(py, "_cache_files");
        let existing_owner = match entry.getattr_opt(cache_files_attr)? {
            Some(owner) => {
                let owner_cell = owner.cast::<SoundingFiles>()?;
                let owner_ref = owner_cell.get();
                if owner_ref.try_adopt() {
                    let owner_py = owner_cell.clone().unbind();
                    let same_dirs = Arc::ptr_eq(&owner_ref.dirs, &self.dirs)
                        || (owner_ref.dirs.root == self.dirs.root
                            && owner_ref.dirs.renders == self.dirs.renders);
                    if &*owner_ref.id != id || !same_dirs {
                        rollback_owner(py, entry, cache_files_attr, &owner_py);
                        return Err(PyValueError::new_err(
                            "sounding already belongs to another cache",
                        ));
                    }
                    Some((Arc::clone(&owner_ref.id), owner_py))
                } else {
                    None
                }
            }
            None => None,
        };
        let (shared_id, owner_py) = if let Some(adopted) = existing_owner {
            adopted
        } else {
            let shared_id: Arc<str> = Arc::from(id);
            let owner_py = Py::new(
                py,
                SoundingFiles {
                    dirs: Arc::clone(&self.dirs),
                    id: Arc::clone(&shared_id),
                    state: Mutex::new(OwnerState {
                        in_flight: 1,
                        committed: false,
                        abandoned: false,
                    }),
                },
            )?;
            if let Err(err) = entry.setattr(cache_files_attr, owner_py.bind(py)) {
                rollback_owner(py, entry, cache_files_attr, &owner_py);
                return Err(err);
            }
            (shared_id, owner_py)
        };
        enum Lock2Outcome {
            Commit(Option<CachedProfile>),
            Reject(&'static str),
        }
        let outcome = {
            let mut entries = self.entries();
            if let Some(position) = entries
                .profiles
                .iter()
                .rposition(|item| item.id == shared_id)
            {
                if !entries.profiles[position].value.bind(py).is(entry) {
                    Lock2Outcome::Reject("a different sounding already owns this ID")
                } else {
                    if position + 1 != entries.profiles.len() {
                        let same = entries.profiles.remove(position).unwrap();
                        entries.profiles.push_back(same);
                    }
                    owner_py.get().commit_adoption();
                    Lock2Outcome::Commit(None)
                }
            } else if entries.profiles.len() >= self.maximum
                && entries.retained_count >= entries.profiles.len()
            {
                Lock2Outcome::Reject("sounding cache is full of retained profiles")
            } else {
                entries.profiles.push_back(CachedProfile {
                    id: shared_id,
                    value: entry.clone().unbind(),
                    retained: false,
                });
                let evicted = if entries.profiles.len() > self.maximum {
                    let position = entries
                        .profiles
                        .iter()
                        .position(|item| !item.retained)
                        .unwrap();
                    entries.profiles.remove(position)
                } else {
                    None
                };
                owner_py.get().commit_adoption();
                Lock2Outcome::Commit(evicted)
            }
        };
        match outcome {
            Lock2Outcome::Commit(evicted) => {
                // A renderer/snapshot request holds the Entry itself. Only releasing
                // the final owner drops SoundingFiles and removes this profile's data.
                drop(evicted);
                Ok(())
            }
            Lock2Outcome::Reject(msg) => {
                rollback_owner(py, entry, cache_files_attr, &owner_py);
                Err(PyValueError::new_err(msg))
            }
        }
    }

    fn get(&self, py: Python<'_>, id: &str) -> PyResult<Py<PyAny>> {
        let mut entries = self.entries();
        let position = entries
            .profiles
            .iter()
            .rposition(|item| &*item.id == id)
            .ok_or_else(|| PyKeyError::new_err(id.to_owned()))?;
        let result = entries.profiles[position].value.clone_ref(py);
        if position + 1 != entries.profiles.len() {
            let entry = entries.profiles.remove(position).unwrap();
            entries.profiles.push_back(entry);
        }
        Ok(result)
    }

    fn ids(&self) -> Vec<String> {
        self.entries()
            .profiles
            .iter()
            .map(|item| item.id.as_ref().to_owned())
            .collect()
    }

    fn retain(&self, ids: Vec<String>) -> PyResult<()> {
        if ids.len() > self.maximum.min(24) {
            return Err(PyValueError::new_err("too many retained sounding IDs"));
        }
        for id in &ids {
            valid_id(id)?;
        }
        let mut entries = self.entries();
        for item in &mut entries.profiles {
            item.retained = false;
        }
        entries.retained_count = 0;
        for id in &ids {
            if let Some(item) = entries
                .profiles
                .iter_mut()
                .rfind(|item| &*item.id == id.as_str())
            {
                if !item.retained {
                    item.retained = true;
                    entries.retained_count += 1;
                }
            }
        }
        Ok(())
    }

    fn remove_files(&self, py: Python<'_>, id: &str) -> PyResult<()> {
        valid_id(id)?;
        py.detach(|| cleanup(&self.dirs.root, &self.dirs.renders, id))?;
        Ok(())
    }
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<SoundingEntries>()?;
    module.add_function(wrap_pyfunction!(retain_soundings, module)?)
}

#[pyfunction]
fn retain_soundings<'py>(
    py: Python<'py>,
    params: &Bound<'py, pyo3::types::PyDict>,
) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
    let validators = PyModule::import(py, "sharpmod.bridge.params")?;
    let key = pyo3::intern!(py, "sounding_ids");
    validators.call_method1(pyo3::intern!(py, "keys"), (params, (key,)))?;
    let cache = PyModule::import(py, "sharpmod.bridge.sounding_cache")?
        .call_method0(pyo3::intern!(py, "cache"))?;
    cache
        .getattr(pyo3::intern!(py, "_entries"))?
        .call_method1(
            pyo3::intern!(py, "retain"),
            (params.get_item(key)?.unwrap(),),
        )
        .map_err(|error| {
            if error.is_instance_of::<PyValueError>(py)
                || error.is_instance_of::<pyo3::exceptions::PyTypeError>(py)
            {
                validators
                    .call_method1(
                        pyo3::intern!(py, "invalid"),
                        ("sounding_ids must contain up to 24 valid sounding IDs",),
                    )
                    .map(PyErr::from_value)
                    .unwrap_or(error)
            } else {
                error
            }
        })?;
    let result = pyo3::types::PyDict::new(py);
    result.set_item(pyo3::intern!(py, "retained"), true)?;
    Ok(result)
}

#[cfg(test)]
mod tests;
