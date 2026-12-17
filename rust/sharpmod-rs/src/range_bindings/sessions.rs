//! Compatibility for caller-supplied Python sessions; transfer policy is native.

use crate::range_transfer::{Body, Error, Response, Transport};
use pyo3::{
    prelude::*,
    types::{PyByteArray, PyBytes, PyDict, PyIterator, PyTuple},
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
};

struct Shared {
    coordinator: Py<PyAny>,
    factory: Option<Py<PyAny>>,
    sessions: Mutex<HashMap<usize, Py<PyAny>>>,
    active: Mutex<HashMap<u64, Py<PyAny>>>,
    next: AtomicU64,
    stopped: AtomicBool,
}

pub(super) struct Sessions {
    shared: Arc<Shared>,
    timeout: (f64, f64),
    owned: bool,
}

impl Sessions {
    pub fn new(
        session: Py<PyAny>,
        factory: Option<Py<PyAny>>,
        timeout: (f64, f64),
        owned: bool,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                coordinator: session,
                factory,
                sessions: Mutex::new(HashMap::new()),
                active: Mutex::new(HashMap::new()),
                next: AtomicU64::new(0),
                stopped: AtomicBool::new(false),
            }),
            timeout,
            owned,
        }
    }
}

fn failure(error: PyErr) -> Error {
    Error::Transient(error.to_string(), 0.)
}

struct PythonBody {
    iterator: Option<Py<PyIterator>>,
    context: Option<Py<PyAny>>,
    shared: Arc<Shared>,
    id: u64,
}

impl Body for PythonBody {
    fn next(&mut self) -> Result<Option<Vec<u8>>, Error> {
        let Some(iterator) = &self.iterator else {
            return Ok(None);
        };
        Python::attach(|py| match iterator.bind(py).clone().next() {
            None => Ok(None),
            Some(Ok(bytes)) => {
                if let Ok(raw) = bytes.cast::<PyBytes>() {
                    return Ok(Some(raw.as_bytes().to_vec()));
                }
                if let Ok(raw) = bytes.cast::<PyByteArray>() {
                    return Ok(Some(raw.to_vec()));
                }
                bytes.extract().map(Some).map_err(failure)
            }
            Some(Err(error)) => Err(failure(error)),
        })
    }
    fn close(&mut self) {
        self.shared.active.lock().unwrap().remove(&self.id);
        if let Some(context) = self.context.take() {
            Python::attach(|py| {
                let _ = context.bind(py).call_method1(
                    pyo3::intern!(py, "__exit__"),
                    (py.None(), py.None(), py.None()),
                );
            });
        }
    }
}

impl Drop for PythonBody {
    fn drop(&mut self) {
        self.close();
    }
}

impl Transport for Sessions {
    fn get(
        &self,
        worker: usize,
        url: &str,
        headers: &[(String, String)],
        chunk_size: usize,
    ) -> Result<Response, Error> {
        Python::attach(|py| {
            let session = match (worker, self.shared.factory.as_ref()) {
                (0, _) | (_, None) => self.shared.coordinator.clone_ref(py),
                (_, Some(factory)) => {
                    let existing = self
                        .shared
                        .sessions
                        .lock()
                        .unwrap()
                        .get(&worker)
                        .map(|session| session.clone_ref(py));
                    if let Some(session) = existing {
                        session
                    } else {
                        let session = factory.bind(py).call0()?.unbind();
                        self.shared
                            .sessions
                            .lock()
                            .unwrap()
                            .insert(worker, session.clone_ref(py));
                        session
                    }
                }
            };
            let kwargs = PyDict::new(py);
            let request_headers = PyDict::new(py);
            for (key, value) in headers {
                request_headers.set_item(key, value)?;
            }
            kwargs.set_item(pyo3::intern!(py, "headers"), request_headers)?;
            kwargs.set_item(pyo3::intern!(py, "stream"), true)?;
            kwargs.set_item(pyo3::intern!(py, "timeout"), self.timeout)?;
            let context =
                session
                    .bind(py)
                    .call_method(pyo3::intern!(py, "get"), (url,), Some(&kwargs))?;
            let response = context.call_method0(pyo3::intern!(py, "__enter__"))?;
            let id = self.shared.next.fetch_add(1, Ordering::Relaxed);
            self.shared
                .active
                .lock()
                .unwrap()
                .insert(id, response.clone().unbind());
            let mut body = PythonBody {
                iterator: None,
                context: Some(context.unbind()),
                shared: self.shared.clone(),
                id,
            };
            if self.shared.stopped.load(Ordering::Relaxed) {
                if let Ok(close) = response.getattr(pyo3::intern!(py, "close")) {
                    let _ = close.call0();
                }
                return Ok(Response {
                    status: 0,
                    headers: HashMap::new(),
                    body: Box::new(body),
                });
            }
            let status = response
                .getattr(pyo3::intern!(py, "status_code"))?
                .extract()?;
            let values = response.getattr(pyo3::intern!(py, "headers"))?;
            let items = values.call_method0(pyo3::intern!(py, "items"))?;
            let mut headers = HashMap::new();
            if let Ok(len) = items.len() {
                headers.reserve(len);
            }
            for item in items.try_iter()? {
                let item = item?;
                let (mut key, value): (String, String) = if let Ok(pair) = item.cast::<PyTuple>() {
                    if pair.len() == 2 {
                        (pair.get_item(0)?.extract()?, pair.get_item(1)?.extract()?)
                    } else {
                        item.extract()?
                    }
                } else {
                    item.extract()?
                };
                if key.bytes().any(|b| b.is_ascii_uppercase()) {
                    key.make_ascii_lowercase();
                }
                headers.insert(key, value);
            }
            let kwargs = PyDict::new(py);
            kwargs.set_item(pyo3::intern!(py, "chunk_size"), chunk_size)?;
            body.iterator = Some(
                response
                    .call_method(pyo3::intern!(py, "iter_content"), (), Some(&kwargs))?
                    .try_iter()?
                    .unbind(),
            );
            Ok::<_, PyErr>(Response {
                status,
                headers,
                body: Box::new(body),
            })
        })
        .map_err(failure)
    }

    fn close_active(&self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
        Python::attach(|py| {
            let responses: Vec<_> = self
                .shared
                .active
                .lock()
                .unwrap()
                .values()
                .map(|response| response.clone_ref(py))
                .collect();
            let sessions: Vec<_> = self
                .shared
                .sessions
                .lock()
                .unwrap()
                .values()
                .map(|session| session.clone_ref(py))
                .collect();
            let close_name = pyo3::intern!(py, "close");
            for value in responses
                .into_iter()
                .chain(sessions)
                .chain(std::iter::once(self.shared.coordinator.clone_ref(py)))
            {
                if let Ok(close) = value.bind(py).getattr(close_name) {
                    let _ = close.call0();
                }
            }
        });
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        Python::attach(|py| {
            let sessions: Vec<_> = self
                .shared
                .sessions
                .lock()
                .unwrap()
                .values()
                .map(|session| session.clone_ref(py))
                .collect();
            let close_name = pyo3::intern!(py, "close");
            for session in sessions {
                if let Ok(close) = session.bind(py).getattr(close_name) {
                    let _ = close.call0();
                }
            }
            if self.owned {
                if let Ok(close) = self.shared.coordinator.bind(py).getattr(close_name) {
                    let _ = close.call0();
                }
            }
        });
    }
}
