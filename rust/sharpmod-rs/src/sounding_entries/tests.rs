use super::*;
use pyo3::types::PyDict;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn retention_uses_the_public_and_wire_protocol_with_native_argument_errors() {
    let _backend = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let args = PyDict::new(py);
        args.set_item("soundingIds", Vec::<String>::new())?;
        let translated = PyModule::import(py, "sharpmod.bridge.public")?
            .call_method1("bridge_request", ("retain_soundings", args))?;
        let method = translated.get_item(0)?;
        assert_eq!(method.extract::<String>()?, "soundings.retain");
        let params = translated.get_item(1)?;
        let protocol = PyModule::import(py, "sharpmod.bridge.protocol")?;
        let request = protocol.call_method1("Request", (1, &method, &params))?;
        protocol.call_method1("check_params", (request,))?;
        let handler = PyModule::import(py, "sharpmod.bridge.handlers")?
            .getattr("HANDLERS")?
            .get_item(method)?;
        assert!(handler
            .call1((&params,))?
            .get_item("retained")?
            .is_truthy()?);
        params.set_item("sounding_ids", "invalid non-list")?;
        let error = handler.call1((params,)).unwrap_err();
        assert_eq!(
            error.value(py).getattr("code")?.extract::<String>()?,
            "INVALID_ARGUMENT"
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn retained_open_profiles_survive_repeated_background_opens_and_release_when_closed() {
    let _backend = crate::lock_python_backend_test();
    Python::initialize();
    let root = std::env::temp_dir().join(format!(
        "sounding-retain-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let renders = root.join("renders");
    fs::create_dir_all(&renders).unwrap();
    Python::attach(|py| -> PyResult<()> {
        let cache = SoundingEntries::new(root.clone(), renders.clone(), 2)?;
        let constructor =
            PyModule::import(py, "sharpmod.bridge.sounding_cache")?.getattr("Entry")?;
        let first = root.join("first.npz");
        fs::write(&first, b"edited source").unwrap();
        cache.add(py, &constructor.call1(("first", &first, PyDict::new(py)))?)?;
        cache.retain(vec!["first".into()])?;
        for index in 0..100 {
            let id = format!("background{index}");
            let path = root.join(format!("{id}.npz"));
            fs::write(&path, b"background source").unwrap();
            cache.add(py, &constructor.call1((&id, &path, PyDict::new(py)))?)?;
            assert!(
                first.is_file(),
                "open profile disappeared at background open {index}"
            );
            assert!(cache.get(py, "first").is_ok());
        }
        assert_eq!(cache.ids().len(), 2);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        cache.retain(vec![])?;
        // Make the closed profile oldest, then apply cache pressure again.
        drop(cache.get(py, "background99")?);
        let path = root.join("final.npz");
        fs::write(&path, b"final source").unwrap();
        cache.add(py, &constructor.call1(("final", &path, PyDict::new(py)))?)?;
        assert!(!first.exists(), "closed source stayed pinned");
        Ok(())
    })
    .unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registry_eviction_preserves_in_flight_sources_until_the_last_request_releases_them() {
    let _backend = crate::lock_python_backend_test();
    Python::initialize();
    let root = std::env::temp_dir().join(format!(
        "sounding-lease-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    let renders = root.join("renders");
    fs::create_dir(&renders).unwrap();
    Python::attach(|py| -> PyResult<()> {
        let cache = SoundingEntries::new(root.clone(), renders.clone(), 1)?;
        let constructor =
            PyModule::import(py, "sharpmod.bridge.sounding_cache")?.getattr("Entry")?;
        let first = root.join("first.npz");
        let source = root.join("first-grib");
        fs::write(&first, b"measured profile").unwrap();
        fs::create_dir(&source).unwrap();
        fs::write(source.join("model.grib2"), b"GRIB").unwrap();
        let entry = constructor.call1(("first", &first, PyDict::new(py)))?;
        cache.add(py, &entry)?;
        drop(entry);
        let held = cache.get(py, "first")?;
        let second = root.join("second.npz");
        fs::write(&second, b"second profile").unwrap();
        let entry = constructor.call1(("second", &second, PyDict::new(py)))?;
        cache.add(py, &entry)?;
        assert!(cache.get(py, "first").is_err());
        assert!(
            first.is_file() && source.is_dir(),
            "eviction destroyed a request's source"
        );
        assert_eq!(cache.ids(), ["second"]);
        cache.add(py, held.bind(py))?;
        assert!(
            first.is_file(),
            "re-adding an evicted entry replaced its file owner"
        );
        cache.add(py, &entry)?;
        assert!(
            first.is_file(),
            "the active request lost its source after re-eviction"
        );
        drop(held);
        assert!(
            !first.exists() && !source.exists(),
            "released sources were not removed"
        );
        assert!(second.is_file());
        cache.add(py, &entry)?;
        assert!(
            second.is_file(),
            "re-adding the same entry deleted its source"
        );
        Ok(())
    })
    .unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cleanup_preserves_neighboring_ids_and_refuses_unsafe_cache_ids() {
    let root = std::env::temp_dir().join(format!(
        "sounding-cleanup-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    let renders = root.join("renders");
    fs::create_dir(&renders).unwrap();
    fs::write(root.join("first.npz"), b"old").unwrap();
    fs::write(root.join("first2.npz"), b"neighbor").unwrap();
    fs::write(renders.join("first-mu-hd.png"), b"old image").unwrap();
    fs::write(renders.join("first2-mu-hd.png"), b"neighbor image").unwrap();
    cleanup(&root, &renders, "first").unwrap();
    assert!(!root.join("first.npz").exists());
    assert!(!renders.join("first-mu-hd.png").exists());
    assert!(root.join("first2.npz").is_file());
    assert!(renders.join("first2-mu-hd.png").is_file());
    for id in ["", "../", "first*", "first/other", "file\\child"] {
        assert!(valid_id(id).is_err());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sounding_entries_lru_retention_and_errors_match_e898e956_reference() {
    struct RefRegistry {
        maximum: usize,
        profiles: VecDeque<(String, usize)>,
        retained: std::collections::HashSet<String>,
    }
    impl RefRegistry {
        fn add(&mut self, id: &str, token: usize) -> Result<(), &'static str> {
            if id.is_empty()
                || id.len() > 64
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err("invalid cache-owned sounding ID");
            }
            if let Some(pos) = self.profiles.iter().position(|(k, _)| k == id) {
                if self.profiles[pos].1 != token {
                    return Err("a different sounding already owns this ID");
                }
                let same = self.profiles.remove(pos).unwrap();
                self.profiles.push_back(same);
                return Ok(());
            }
            if self.profiles.len() >= self.maximum
                && self.profiles.iter().all(|(k, _)| self.retained.contains(k))
            {
                return Err("sounding cache is full of retained profiles");
            }
            self.profiles.push_back((id.to_owned(), token));
            if self.profiles.len() > self.maximum {
                let pos = self
                    .profiles
                    .iter()
                    .position(|(k, _)| !self.retained.contains(k))
                    .unwrap();
                self.profiles.remove(pos);
            }
            Ok(())
        }
        fn get(&mut self, id: &str) -> Result<usize, String> {
            let pos = self
                .profiles
                .iter()
                .position(|(k, _)| k == id)
                .ok_or_else(|| id.to_owned())?;
            let entry = self.profiles.remove(pos).unwrap();
            let tok = entry.1;
            self.profiles.push_back(entry);
            Ok(tok)
        }
        fn retain(&mut self, ids: Vec<String>) -> Result<(), &'static str> {
            if ids.len() > self.maximum.min(24) {
                return Err("too many retained sounding IDs");
            }
            for id in &ids {
                if id.is_empty()
                    || id.len() > 64
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                {
                    return Err("invalid cache-owned sounding ID");
                }
            }
            self.retained = ids
                .into_iter()
                .filter(|id| self.profiles.iter().any(|(k, _)| k == id))
                .collect();
            Ok(())
        }
        fn ids(&self) -> Vec<String> {
            self.profiles.iter().map(|(k, _)| k.clone()).collect()
        }
    }

    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    let root = std::env::temp_dir().join(format!(
        "sounding-parity-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let renders = root.join("renders");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&renders).unwrap();

    Python::attach(|py| -> PyResult<()> {
        let cls = PyModule::from_code(
            py,
            c"
class DummyEntry:
    def __init__(self, sounding_id, token):
        self.sounding_id = sounding_id
        self.token = token
",
            c"dummy_entry.py",
            c"dummy_entry",
        )?
        .getattr("DummyEntry")?;

        let cache = SoundingEntries::new(root.clone(), renders.clone(), 3)?;
        let mut reference = RefRegistry {
            maximum: 3,
            profiles: VecDeque::new(),
            retained: std::collections::HashSet::new(),
        };
        let mut pool: std::collections::HashMap<usize, Py<PyAny>> =
            std::collections::HashMap::new();
        for (tok, id) in [
            (1, "alpha"),
            (2, "alpha"),
            (3, "beta_2"),
            (4, "gamma-3"),
            (5, "delta"),
            (6, "epsilon"),
            (7, "bad/id"),
            (8, ""),
        ] {
            pool.insert(tok, cls.call1((id, tok))?.unbind());
        }

        for tok in [1, 1, 2, 7, 8, 3, 4] {
            let obj = pool[&tok].bind(py);
            let id: String = obj.getattr("sounding_id")?.extract()?;
            let r = reference.add(&id, tok);
            let o = cache.add(py, obj);
            match (r, o) {
                (Ok(()), Ok(())) => {}
                (Err(msg), Err(err)) => assert_eq!(err.value(py).to_string(), msg),
                (lhs, rhs) => panic!("add mismatch tok={tok}: ref={lhs:?} opt={rhs:?}"),
            }
            assert_eq!(cache.ids(), reference.ids());
        }

        for retain_set in [
            vec![
                "alpha".to_string(),
                "alpha".to_string(),
                "ghost".to_string(),
            ],
            vec![
                "alpha".to_string(),
                "beta_2".to_string(),
                "gamma-3".to_string(),
            ],
        ] {
            let r = reference.retain(retain_set.clone());
            let o = cache.retain(retain_set);
            match (r, o) {
                (Ok(()), Ok(())) => {}
                (Err(msg), Err(err)) => assert_eq!(err.value(py).to_string(), msg),
                (lhs, rhs) => panic!("retain mismatch: ref={lhs:?} opt={rhs:?}"),
            }
        }
        let full_ref = reference.add("delta", 5).unwrap_err();
        let full_opt = cache.add(py, pool[&5].bind(py)).unwrap_err();
        assert_eq!(full_opt.value(py).to_string(), full_ref);
        assert_eq!(full_ref, "sounding cache is full of retained profiles");

        for retain_set in [
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            vec!["alpha".to_string()],
        ] {
            let r = reference.retain(retain_set.clone());
            let o = cache.retain(retain_set);
            match (r, o) {
                (Ok(()), Ok(())) => {}
                (Err(msg), Err(err)) => assert_eq!(err.value(py).to_string(), msg),
                (lhs, rhs) => panic!("retain mismatch: ref={lhs:?} opt={rhs:?}"),
            }
        }

        for q in ["gamma-3", "gamma-3", "alpha", "missing", "beta_2"] {
            let r = reference.get(q);
            let o = cache.get(py, q);
            match (r, o) {
                (Ok(rt), Ok(obj)) => {
                    assert_eq!(obj.bind(py).getattr("token")?.extract::<usize>()?, rt);
                }
                (Err(_), Err(err)) => {
                    assert!(err.is_instance_of::<PyKeyError>(py));
                }
                (lhs, rhs) => panic!("get mismatch q={q}: ref={lhs:?} opt={rhs:?}"),
            }
            assert_eq!(cache.ids(), reference.ids());
        }

        for tok in [5, 6] {
            let obj = pool[&tok].bind(py);
            let id: String = obj.getattr("sounding_id")?.extract()?;
            assert_eq!(reference.add(&id, tok).is_ok(), cache.add(py, obj).is_ok());
            assert_eq!(cache.ids(), reference.ids());
        }
        Ok(())
    })
    .unwrap();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn lock2_rejection_disarms_newly_attached_sounding_files_and_preserves_disk_files() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    let root = std::env::temp_dir().join(format!(
        "sounding-toctou-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let renders = root.join("renders");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&renders).unwrap();

    Python::attach(|py| -> PyResult<()> {
        let mod_py = PyModule::from_code(
            py,
            c"
class SimpleEntry:
    def __init__(self, sounding_id):
        self.sounding_id = sounding_id

class ReentrantEntry:
    def __init__(self, sounding_id, hook):
        self.sounding_id = sounding_id
        self._hook = hook
    def __setattr__(self, name, value):
        super().__setattr__(name, value)
        if name == '_cache_files' and self._hook is not None:
            hook = self._hook
            self._hook = None
            hook()
",
            c"toctou_entry.py",
            c"toctou_entry",
        )?;
        let simple = mod_py.getattr("SimpleEntry")?;
        let reentrant = mod_py.getattr("ReentrantEntry")?;

        // Case 1: duplicate-ID race during _cache_files setattr
        let cache_dup = SoundingEntries::new(root.clone(), renders.clone(), 2)?;
        let winner_id = "race_winner";
        let winner_npz = root.join(format!("{winner_id}.npz"));
        let winner_png = renders.join(format!("{winner_id}-mu-hd.png"));
        fs::write(&winner_npz, b"winner").unwrap();
        fs::write(&winner_png, b"winner_png").unwrap();

        #[pyclass]
        struct FnHook(Box<dyn Fn() + Send + Sync>);
        #[pymethods]
        impl FnHook {
            fn __call__(&self) {
                (self.0)();
            }
        }
        let cache_dup_py = Py::new(py, cache_dup)?;
        let winner = simple.call1((winner_id,))?.unbind();
        let cache_dup_clone = cache_dup_py.clone_ref(py);
        let winner_clone = winner.clone_ref(py);
        let dup_hook = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    cache_dup_clone
                        .borrow(py)
                        .add(py, winner_clone.bind(py))
                        .unwrap();
                });
            })),
        )?;
        let loser = reentrant.call1((winner_id, dup_hook))?;
        let dup_err = cache_dup_py.borrow(py).add(py, &loser).unwrap_err();
        assert_eq!(
            dup_err.value(py).to_string(),
            "a different sounding already owns this ID"
        );
        assert!(!loser.hasattr("_cache_files")?);
        drop(loser);
        assert!(winner_npz.is_file());
        assert!(winner_png.is_file());
        drop(winner);
        drop(cache_dup_py);

        // Case 2: cache becomes full of retained entries during _cache_files setattr
        let full_id = "full_loser";
        let full_npz = root.join(format!("{full_id}.npz"));
        fs::write(&full_npz, b"full").unwrap();
        let cache_full = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 1)?)?;
        let p0 = simple.call1(("pinned0",))?.unbind();
        let cache_full_clone = cache_full.clone_ref(py);
        let p0_clone = p0.clone_ref(py);
        let full_hook = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    let c = cache_full_clone.borrow(py);
                    c.add(py, p0_clone.bind(py)).unwrap();
                    c.retain(vec!["pinned0".to_string()]).unwrap();
                });
            })),
        )?;
        let loser2 = reentrant.call1((full_id, full_hook))?;
        let full_err = cache_full.borrow(py).add(py, &loser2).unwrap_err();
        assert_eq!(
            full_err.value(py).to_string(),
            "sounding cache is full of retained profiles"
        );
        assert!(!loser2.hasattr("_cache_files")?);
        drop(loser2);
        assert!(full_npz.is_file());
        drop(p0);
        drop(cache_full);
        Ok(())
    })
    .unwrap();
    let _ = fs::remove_dir_all(root);
}
