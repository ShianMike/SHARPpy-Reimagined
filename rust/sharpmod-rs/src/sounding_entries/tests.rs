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

        // Duplicate retained IDs must deduplicate rather than inflate retained_count.
        let mut ref_dup = RefRegistry {
            maximum: 3,
            profiles: VecDeque::new(),
            retained: std::collections::HashSet::new(),
        };
        let cache_dup_ret = SoundingEntries::new(root.clone(), renders.clone(), 3)?;
        for (tok, id) in [
            (11, "alpha"),
            (12, "beta_2"),
            (13, "gamma-3"),
            (14, "delta"),
        ] {
            pool.insert(tok, cls.call1((id, tok))?.unbind());
        }
        for (tok, id) in [(11, "alpha"), (12, "beta_2"), (13, "gamma-3")] {
            ref_dup.add(id, tok).unwrap();
            cache_dup_ret.add(py, pool[&tok].bind(py))?;
        }
        let dup_ids = vec![
            "alpha".to_string(),
            "alpha".to_string(),
            "beta_2".to_string(),
        ];
        ref_dup.retain(dup_ids.clone()).unwrap();
        cache_dup_ret.retain(dup_ids)?;
        ref_dup.add("delta", 14).unwrap();
        cache_dup_ret.add(py, pool[&14].bind(py))?;
        assert_eq!(cache_dup_ret.ids(), ref_dup.ids());
        assert_eq!(cache_dup_ret.ids(), vec!["alpha", "beta_2", "delta"]);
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

class FailingSetattrEntry:
    def __init__(self, sounding_id, fail_once=True):
        self.sounding_id = sounding_id
        self._fail = fail_once
    def __setattr__(self, name, value):
        super().__setattr__(name, value)
        if name == '_cache_files' and self._fail:
            self._fail = False
            raise RuntimeError('transient setattr failure')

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

class StickyDelattrEntry:
    def __init__(self, sounding_id, fail_once=True):
        self.sounding_id = sounding_id
        self._fail = fail_once
    def __setattr__(self, name, value):
        super().__setattr__(name, value)
        if name == '_cache_files' and self._fail:
            self._fail = False
            raise RuntimeError('sticky setattr failure')
    def __delattr__(self, name):
        if name == '_cache_files':
            return
        super().__delattr__(name)
",
            c"toctou_entry.py",
            c"toctou_entry",
        )?;
        let simple = mod_py.getattr("SimpleEntry")?;
        let failing = mod_py.getattr("FailingSetattrEntry")?;
        let reentrant = mod_py.getattr("ReentrantEntry")?;
        let sticky = mod_py.getattr("StickyDelattrEntry")?;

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

        // Case 3: failed setattr rolls back _cache_files cleanly, and retry arms and cleans up files.
        let retry_id = "retry_armed";
        let retry_npz = root.join(format!("{retry_id}.npz"));
        let retry_png = renders.join(format!("{retry_id}-mu-hd.png"));
        fs::write(&retry_npz, b"retry").unwrap();
        fs::write(&retry_png, b"retry_png").unwrap();
        let cache_retry = SoundingEntries::new(root.clone(), renders.clone(), 1)?;
        let retry_entry = failing.call1((retry_id,))?;
        assert!(cache_retry.add(py, &retry_entry).is_err());
        assert!(!retry_entry.hasattr("_cache_files")?);
        assert!(retry_npz.is_file());
        cache_retry.add(py, &retry_entry)?;
        drop(retry_entry);
        let evictor = simple.call1(("retry_evictor",))?;
        cache_retry.add(py, &evictor)?;
        assert!(!retry_npz.exists());
        assert!(!retry_png.exists());
        drop(evictor);
        drop(cache_retry);

        // Case 4: outer Lock-2 rejection must preserve armed _cache_files owned by a sibling registry.
        let sib_id = "sibling_owned";
        let sib_npz = root.join(format!("{sib_id}.npz"));
        let sib_png = renders.join(format!("{sib_id}-mu-hd.png"));
        fs::write(&sib_npz, b"sib").unwrap();
        fs::write(&sib_png, b"sib_png").unwrap();
        let cache_a = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 1)?)?;
        let cache_b = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 2)?)?;
        let pinned_a = simple.call1(("pinned_a",))?.unbind();
        let sib_entry_cell: std::sync::Arc<std::sync::Mutex<Option<Py<PyAny>>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let cache_a_clone = cache_a.clone_ref(py);
        let cache_b_clone = cache_b.clone_ref(py);
        let pinned_a_clone = pinned_a.clone_ref(py);
        let cell_clone = std::sync::Arc::clone(&sib_entry_cell);
        let sib_hook = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    let ca = cache_a_clone.borrow(py);
                    ca.add(py, pinned_a_clone.bind(py)).unwrap();
                    ca.retain(vec!["pinned_a".to_string()]).unwrap();
                    let guard = cell_clone.lock().unwrap();
                    let entry_ref = guard.as_ref().unwrap().bind(py);
                    cache_b_clone.borrow(py).add(py, entry_ref).unwrap();
                });
            })),
        )?;
        let sib_entry = reentrant.call1((sib_id, sib_hook))?;
        *sib_entry_cell.lock().unwrap() = Some(sib_entry.clone().unbind());
        let sib_err = cache_a.borrow(py).add(py, &sib_entry).unwrap_err();
        *sib_entry_cell.lock().unwrap() = None;
        assert_eq!(
            sib_err.value(py).to_string(),
            "sounding cache is full of retained profiles"
        );
        assert!(sib_entry.hasattr("_cache_files")?);
        drop(sib_entry);
        assert!(sib_npz.is_file());
        assert!(sib_png.is_file());
        drop(pinned_a);
        drop(cache_a);
        drop(cache_b);
        assert!(!sib_npz.exists());
        assert!(!sib_png.exists());

        // Case 5: reentrant sibling commit followed by outer __setattr__ failure preserves armed owner.
        let outer_err_id = "sib_outer_err";
        let outer_err_npz = root.join(format!("{outer_err_id}.npz"));
        let outer_err_png = renders.join(format!("{outer_err_id}-mu-hd.png"));
        fs::write(&outer_err_npz, b"outer_err").unwrap();
        fs::write(&outer_err_png, b"outer_err_png").unwrap();
        let outer_cache = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 1)?)?;
        let inner_cache = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 2)?)?;
        let outer_cell: std::sync::Arc<std::sync::Mutex<Option<Py<PyAny>>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let inner_clone = inner_cache.clone_ref(py);
        let outer_cell_clone = std::sync::Arc::clone(&outer_cell);
        let raise_after_commit = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    let guard = outer_cell_clone.lock().unwrap();
                    let entry_ref = guard.as_ref().unwrap().bind(py);
                    inner_clone.borrow(py).add(py, entry_ref).unwrap();
                    std::mem::drop(guard);
                });
            })),
        )?;
        let err_mod = PyModule::from_code(
            py,
            c"
class CommitThenRaiseEntry:
    def __init__(self, sounding_id, hook):
        self.sounding_id = sounding_id
        self._hook = hook
    def __setattr__(self, name, value):
        super().__setattr__(name, value)
        if name == '_cache_files' and self._hook is not None:
            hook = self._hook
            self._hook = None
            hook()
            raise RuntimeError('outer setattr failed after sibling commit')
",
            c"commit_then_raise.py",
            c"commit_then_raise",
        )?;
        let commit_then_raise = err_mod.getattr("CommitThenRaiseEntry")?;
        let ce = commit_then_raise.call1((outer_err_id, raise_after_commit))?;
        *outer_cell.lock().unwrap() = Some(ce.clone().unbind());
        assert!(outer_cache.borrow(py).add(py, &ce).is_err());
        *outer_cell.lock().unwrap() = None;
        assert!(ce.hasattr("_cache_files")?);
        drop(ce);
        assert!(outer_err_npz.is_file());
        assert!(outer_err_png.is_file());
        drop(outer_cache);
        drop(inner_cache);
        assert!(!outer_err_npz.exists());
        assert!(!outer_err_png.exists());

        // Case 6: dual in-flight Lock-2 rejection exercises try_adopt() (in_flight: 1 -> 2 -> 1 -> 0).
        let dual_id = "dual_reject";
        let dual_npz = root.join(format!("{dual_id}.npz"));
        fs::write(&dual_npz, b"dual").unwrap();
        let cap_a = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 1)?)?;
        let cap_b = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 1)?)?;
        let pin_a = simple.call1(("pin_a_2",))?.unbind();
        let pin_b = simple.call1(("pin_b_2",))?.unbind();
        let dual_entry_cell = std::sync::Arc::new(std::sync::Mutex::new(None::<Py<PyAny>>));
        let attached_after_inner = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cap_a_c = cap_a.clone_ref(py);
        let cap_b_setattr = cap_b.clone_ref(py);
        let cap_b_getattr = cap_b.clone_ref(py);
        let pin_a_c = pin_a.clone_ref(py);
        let pin_b_c = pin_b.clone_ref(py);
        let dual_cell_c = std::sync::Arc::clone(&dual_entry_cell);
        let attached_c = std::sync::Arc::clone(&attached_after_inner);
        let dual_mod = PyModule::from_code(
            py,
            c"
class DualReentrantEntry:
    def __init__(self, sounding_id, setattr_hook, getattr_hook):
        self.sounding_id = sounding_id
        self._setattr_hook = setattr_hook
        self._getattr_hook = getattr_hook
    def __getattribute__(self, name):
        if name == '_cache_files':
            d = object.__getattribute__(self, '__dict__')
            if '_cache_files' in d:
                gh = d.get('_getattr_hook')
                if gh is not None:
                    d['_getattr_hook'] = None
                    gh()
                return d['_cache_files']
            raise AttributeError(name)
        return object.__getattribute__(self, name)
    def __setattr__(self, name, value):
        super().__setattr__(name, value)
        if name == '_cache_files' and self._setattr_hook is not None:
            hook = self._setattr_hook
            self._setattr_hook = None
            hook()
",
            c"dual_reentrant.py",
            c"dual_reentrant",
        )?;
        let dual_cls = dual_mod.getattr("DualReentrantEntry")?;
        let dual_getattr_hook = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    let cb = cap_b_getattr.borrow(py);
                    cb.add(py, pin_b_c.bind(py)).unwrap();
                    cb.retain(vec!["pin_b_2".to_string()]).unwrap();
                });
            })),
        )?;
        let dual_setattr_hook = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    let entry_ref = {
                        let guard = dual_cell_c.lock().unwrap();
                        guard.as_ref().unwrap().clone_ref(py)
                    };
                    let inner_err = cap_b_setattr
                        .borrow(py)
                        .add(py, entry_ref.bind(py))
                        .unwrap_err();
                    assert_eq!(
                        inner_err.value(py).to_string(),
                        "sounding cache is full of retained profiles"
                    );
                    attached_c.store(
                        entry_ref.bind(py).hasattr("_cache_files").unwrap(),
                        Ordering::Relaxed,
                    );
                    let ca = cap_a_c.borrow(py);
                    ca.add(py, pin_a_c.bind(py)).unwrap();
                    ca.retain(vec!["pin_a_2".to_string()]).unwrap();
                });
            })),
        )?;
        let dual_entry = dual_cls.call1((dual_id, dual_setattr_hook, dual_getattr_hook))?;
        *dual_entry_cell.lock().unwrap() = Some(dual_entry.clone().unbind());
        let outer_err = cap_a.borrow(py).add(py, &dual_entry).unwrap_err();
        *dual_entry_cell.lock().unwrap() = None;
        assert_eq!(
            outer_err.value(py).to_string(),
            "sounding cache is full of retained profiles"
        );
        assert!(attached_after_inner.load(Ordering::Relaxed));
        assert!(!dual_entry.hasattr("_cache_files")?);
        drop(dual_entry);
        assert!(dual_npz.is_file());
        drop(pin_a);
        drop(pin_b);
        drop(cap_a);
        drop(cap_b);

        // Case 7: StickyDelattrEntry leaves abandoned owner on _cache_files; retry on a different cache replaces and arms without touching root files.
        let root2 = root.join("other");
        let renders2 = root2.join("renders");
        fs::create_dir_all(&renders2).unwrap();
        let sticky_id = "sticky_abandoned";
        let sticky_first_npz = root.join(format!("{sticky_id}.npz"));
        let sticky_npz = root2.join(format!("{sticky_id}.npz"));
        fs::write(&sticky_first_npz, b"first").unwrap();
        fs::write(&sticky_npz, b"sticky").unwrap();
        let cache_first = SoundingEntries::new(root.clone(), renders.clone(), 1)?;
        let cache_second = SoundingEntries::new(root2.clone(), renders2.clone(), 1)?;
        let sticky_entry = sticky.call1((sticky_id,))?;
        assert!(cache_first.add(py, &sticky_entry).is_err());
        assert!(sticky_entry.hasattr("_cache_files")?);
        cache_second.add(py, &sticky_entry)?;
        drop(sticky_entry);
        let evictor2 = simple.call1(("sticky_evictor",))?;
        cache_second.add(py, &evictor2)?;
        assert!(!sticky_npz.exists());
        assert!(sticky_first_npz.is_file());
        drop(evictor2);
        drop(cache_first);
        drop(cache_second);
        assert!(sticky_first_npz.is_file());

        // Case 8: cross-cache !same_dirs and ID mismatch rollback_owner behavior for committed and in-flight owners.
        let mm_id = "mismatch_committed";
        let mm_npz = root.join(format!("{mm_id}.npz"));
        fs::write(&mm_npz, b"mm").unwrap();
        let mm_cache1 = SoundingEntries::new(root.clone(), renders.clone(), 2)?;
        let mm_cache2 = SoundingEntries::new(root2.clone(), renders2.clone(), 2)?;
        let mm_entry = simple.call1((mm_id,))?;
        mm_cache1.add(py, &mm_entry)?;
        let dir_err = mm_cache2.add(py, &mm_entry).unwrap_err();
        assert_eq!(
            dir_err.value(py).to_string(),
            "sounding already belongs to another cache"
        );
        assert!(mm_entry.hasattr("_cache_files")?);
        mm_entry.setattr("sounding_id", "mismatch_other_id")?;
        let id_err = mm_cache1.add(py, &mm_entry).unwrap_err();
        assert_eq!(
            id_err.value(py).to_string(),
            "sounding already belongs to another cache"
        );
        assert!(mm_entry.hasattr("_cache_files")?);
        drop(mm_entry);
        drop(mm_cache2);
        assert!(mm_npz.is_file());
        drop(mm_cache1);
        assert!(!mm_npz.exists());

        let mm_inf_id = "mismatch_inflight";
        let mm_inf_npz = root.join(format!("{mm_inf_id}.npz"));
        fs::write(&mm_inf_npz, b"mm_inf").unwrap();
        let mm_full1 = Py::new(py, SoundingEntries::new(root.clone(), renders.clone(), 1)?)?;
        let mm_other2 = Py::new(
            py,
            SoundingEntries::new(root2.clone(), renders2.clone(), 1)?,
        )?;
        let mm_pin = simple.call1(("mm_pin",))?.unbind();
        let mm_cell = std::sync::Arc::new(std::sync::Mutex::new(None::<Py<PyAny>>));
        let mm_attached = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mm_full1_c = mm_full1.clone_ref(py);
        let mm_other2_c = mm_other2.clone_ref(py);
        let mm_pin_c = mm_pin.clone_ref(py);
        let mm_cell_c = std::sync::Arc::clone(&mm_cell);
        let mm_attached_c = std::sync::Arc::clone(&mm_attached);
        let mm_hook = Py::new(
            py,
            FnHook(Box::new(move || {
                Python::attach(|py| {
                    let entry_ref = {
                        let guard = mm_cell_c.lock().unwrap();
                        guard.as_ref().unwrap().clone_ref(py)
                    };
                    let inner_err = mm_other2_c
                        .borrow(py)
                        .add(py, entry_ref.bind(py))
                        .unwrap_err();
                    assert_eq!(
                        inner_err.value(py).to_string(),
                        "sounding already belongs to another cache"
                    );
                    mm_attached_c.store(
                        entry_ref.bind(py).hasattr("_cache_files").unwrap(),
                        Ordering::Relaxed,
                    );
                    let m1 = mm_full1_c.borrow(py);
                    m1.add(py, mm_pin_c.bind(py)).unwrap();
                    m1.retain(vec!["mm_pin".to_string()]).unwrap();
                });
            })),
        )?;
        let mm_inflight = reentrant.call1((mm_inf_id, mm_hook))?;
        *mm_cell.lock().unwrap() = Some(mm_inflight.clone().unbind());
        let mm_outer_err = mm_full1.borrow(py).add(py, &mm_inflight).unwrap_err();
        *mm_cell.lock().unwrap() = None;
        assert_eq!(
            mm_outer_err.value(py).to_string(),
            "sounding cache is full of retained profiles"
        );
        assert!(mm_attached.load(Ordering::Relaxed));
        assert!(!mm_inflight.hasattr("_cache_files")?);
        drop(mm_inflight);
        assert!(mm_inf_npz.is_file());
        drop(mm_pin);
        drop(mm_full1);
        drop(mm_other2);
        Ok(())
    })
    .unwrap();
    let _ = fs::remove_dir_all(root);
}
