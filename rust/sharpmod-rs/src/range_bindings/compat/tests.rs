use super::*;
use pyo3::types::PyBytes;
use std::fs;

#[test]
fn nomads_models_download_reuse_and_route_failures_with_real_python_adapter() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let providers = PyModule::import(py, "sharpmod.models.model_sources")?;
        let endpoints = providers.getattr("NOMADS_ENDPOINTS")?.cast_into::<PyDict>()?;
        let unavailable = providers.getattr("SourceRoutingUnavailable")?;
        let mock = PyModule::import(py, "unittest.mock")?.getattr("MagicMock")?;
        let namespace = PyModule::import(py, "types")?.getattr("SimpleNamespace")?;
        let temporary = PyModule::import(py, "tempfile")?
            .getattr("TemporaryDirectory")?
            .call0()?;
        let directory: PathBuf = temporary.getattr("name")?.extract()?;
        let payload = b"GRIBfixture7777";

        for (key, endpoint) in &endpoints {
            let key = key.extract::<String>()?;
            let endpoint = endpoint.extract::<String>()?;
            let output = directory.join(format!("{key}.grib2"));
            let source = format!(
                "https://nomads.ncep.noaa.gov/pub/data/nccf/com/model/prod/{}.20261119/00/model.grib2",
                key.replace('-', "_"),
            );
            let config_options = PyDict::new(py);
            config_options.set_item("key", &key)?;
            let config = namespace.call((), Some(&config_options))?;
            let sources = PyDict::new(py);
            sources.set_item("nomads", source)?;
            let herbie = mock.call0()?;
            herbie.setattr("SOURCES", sources)?;
            let local_file = herbie.getattr("get_localFilePath")?;
            local_file.setattr("return_value", &output)?;

            let session = mock.call0()?;
            let get = session.getattr("get")?;
            let response = get
                .getattr("return_value")?
                .getattr("__enter__")?
                .getattr("return_value")?;
            response.setattr("status_code", 200)?;
            response.setattr("headers", PyDict::new(py))?;
            response
                .getattr("iter_content")?
                .setattr("return_value", (PyBytes::new(py, payload),))?;
            let options = PyDict::new(py);
            options.set_item("session", session)?;
            options.set_item("throttle", false)?;
            let fields = PyTuple::new(py, ["TMP", "HGT"])?;
            let download = || {
                download_nomads_native(
                    py, &herbie, &config, "fixture", fields.as_any(), 38.1545, -121.122, &options,
                )
            };

            let (path, bytes, url) = download()
                .unwrap_or_else(|failure| panic!("{key}: {failure}"))
                .extract::<(PathBuf, u64, String)>()?;
            assert_eq!(path, output);
            assert_eq!(bytes, payload.len() as u64);
            assert!(url.contains(&format!("/cgi-bin/{endpoint}?")));
            assert_eq!(fs::read(&path).unwrap(), payload);

            get.call_method0("reset_mock")?;
            let cached = download()?.extract::<(PathBuf, u64, String)>()?;
            assert_eq!(cached, (path.clone(), bytes, url));
            get.call_method0("assert_not_called")?;

            fs::write(&path, b"truncated").unwrap();
            response.setattr("status_code", 503)?;
            let failure = download().unwrap_err();
            assert!(failure.is_instance(py, &unavailable), "{key}: {failure}");
            assert_eq!(fs::read(path).unwrap(), b"truncated");
        }
        temporary.call_method0("cleanup")?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn sessions_body_fast_paths_and_header_normalization() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let locals = PyDict::new(py);
        py.run(
            cr#"
class CustomChunk(list):
    pass

class FakeCtx:
    def __init__(self, chunks, headers, raise_on_third=False):
        self.chunks = chunks
        self.headers = headers
        self.status_code = 206
        self.raise_on_third = raise_on_third
        self.exited = False
    def __enter__(self):
        return self
    def __exit__(self, *args):
        self.exited = True
    def iter_content(self, chunk_size=0):
        for i, c in enumerate(self.chunks):
            if self.raise_on_third and i == 2:
                raise RuntimeError("boom")
            yield c

class FakeSession:
    def __init__(self, ctx):
        self.ctx = ctx
    def get(self, url, headers=None, stream=False, timeout=None):
        return self.ctx
"#,
            None,
            Some(&locals),
        )?;
        let chunks = PyTuple::new(
            py,
            [
                PyBytes::new(py, b"GRIB").into_any(),
                pyo3::types::PyByteArray::new(py, b"").into_any(),
                pyo3::types::PyByteArray::new(py, b"7777").into_any(),
                locals
                    .get_item("CustomChunk")?
                    .unwrap()
                    .call1((b"tail".to_vec(),))?,
            ],
        )?;
        let headers = PyDict::new(py);
        headers.set_item("Content-Range", "bytes 0-11/12")?;
        headers.set_item("etag", "\"abc\"")?;
        let ctx = locals
            .get_item("FakeCtx")?
            .unwrap()
            .call1((&chunks, &headers))?;
        let session = locals.get_item("FakeSession")?.unwrap().call1((&ctx,))?;
        let transport = sessions::Sessions::new(session.unbind(), None, (5.0, 5.0), true);
        let mut response = py.detach(|| {
            transport
                .get(
                    0,
                    "https://example/test",
                    &[("Range".into(), "bytes=0-11".into())],
                    4,
                )
                .unwrap()
        });
        assert_eq!(response.status, 206);
        assert_eq!(
            response.headers.get("content-range").map(String::as_str),
            Some("bytes 0-11/12")
        );
        assert_eq!(
            response.headers.get("etag").map(String::as_str),
            Some("\"abc\"")
        );
        assert_eq!(
            py.detach(|| response.body.next().unwrap()),
            Some(b"GRIB".to_vec())
        );
        assert_eq!(
            py.detach(|| response.body.next().unwrap()),
            Some(Vec::new())
        );
        assert_eq!(
            py.detach(|| response.body.next().unwrap()),
            Some(b"7777".to_vec())
        );
        assert_eq!(
            py.detach(|| response.body.next().unwrap()),
            Some(b"tail".to_vec())
        );
        assert_eq!(py.detach(|| response.body.next().unwrap()), None);
        drop(response);
        assert!(ctx.getattr("exited")?.is_truthy()?);

        let ctx_err = locals
            .get_item("FakeCtx")?
            .unwrap()
            .call1((chunks, headers, true))?;
        let session_err = locals
            .get_item("FakeSession")?
            .unwrap()
            .call1((&ctx_err,))?;
        let transport_err = sessions::Sessions::new(session_err.unbind(), None, (5.0, 5.0), true);
        let mut response_err = py.detach(|| {
            transport_err
                .get(0, "https://example/test", &[], 4)
                .unwrap()
        });
        assert_eq!(
            py.detach(|| response_err.body.next().unwrap()),
            Some(b"GRIB".to_vec())
        );
        assert_eq!(
            py.detach(|| response_err.body.next().unwrap()),
            Some(Vec::new())
        );
        let err = py.detach(|| response_err.body.next().unwrap_err());
        assert!(
            matches!(err, Error::Transient(ref msg, 0.0) if msg.contains("boom")),
            "{err:?}"
        );
        drop(response_err);
        assert!(ctx_err.getattr("exited")?.is_truthy()?);
        Ok(())
    })
    .unwrap();
}

#[test]
fn native_transport_streams_single_and_multi_chunk_bodies_with_headers() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let payload: Vec<u8> = (0..1024usize).map(|i| (i % 251) as u8).collect();
    let server_payload = payload.clone();
    let handle = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf);
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 0-{}/{}\r\nETag: \"t1\"\r\nConnection: close\r\n\r\n",
                server_payload.len(),
                server_payload.len() - 1,
                server_payload.len()
            );
            stream.write_all(header.as_bytes()).unwrap();
            for chunk in server_payload.chunks(100) {
                stream.write_all(chunk).unwrap();
                stream.flush().unwrap();
            }
        }
    });

    let transport = NativeTransport {
        client: Arc::new(RangeClient::new(5.0, 5.0).unwrap()),
        runtime: crate::weather::runtime().unwrap(),
        callbacks: Arc::new(Callbacks {
            cancelled: None,
            progress: None,
            bytes: None,
            error: Mutex::new(None),
        }),
        stop: Arc::new(AtomicBool::new(false)),
    };
    let url = format!("http://{addr}/test.grib2");
    for chunk_size in [300usize, 2048usize] {
        let mut resp = transport
            .get(
                0,
                &url,
                &[("Range".into(), "bytes=0-1023".into())],
                chunk_size,
            )
            .unwrap();
        assert_eq!(resp.status, 206);
        assert_eq!(resp.headers.get("etag").map(String::as_str), Some("\"t1\""));
        let mut collected = Vec::new();
        while let Some(part) = resp.body.next().unwrap() {
            assert!(!part.is_empty());
            collected.extend_from_slice(&part);
        }
        assert_eq!(collected, payload, "chunk_size={chunk_size}");
        assert_eq!(resp.body.next().unwrap(), None);
    }
    handle.join().unwrap();
}

#[test]
fn compat_transfer_and_nomads_native_propagate_python_callback_exceptions() {
    Python::initialize();
    Python::attach(|py| {
        let options = PyDict::new(py);
        let boom = pyo3::types::PyCFunction::new_closure(py, None, None, |_, _| {
            Err::<bool, _>(pyo3::exceptions::PyRuntimeError::new_err("callback boom"))
        })
        .unwrap();
        options.set_item("cancelled", &boom).unwrap();
        options.set_item("throttle", false).unwrap();
        let err = super::transfer(
            py,
            "https://example.invalid/test.grib2",
            vec![ByteRange { start: 0, end: 15 }],
            std::env::temp_dir().join("compat_cb_err_test.grib2"),
            None,
            &options,
            (1.0, 1.0),
            false,
        )
        .unwrap_err();
        assert!(err.is_instance_of::<pyo3::exceptions::PyRuntimeError>(py));
        assert!(err.to_string().contains("callback boom"));

        let locals = PyDict::new(py);
        py.run(
            c"
import pathlib, tempfile
class StubConfig:
    key = 'hrrr'
class StubHerbie:
    SOURCES = {'nomads': 'https://nomads.ncep.noaa.gov/pub/data/nccf/com/hrrr/prod/hrrr.20261004/conus/hrrr.t12z.wrfprsf00.grib2'}
    def __init__(self):
        self.save_dir = pathlib.Path(tempfile.gettempdir())
    def get_localFilePath(self, search):
        return self.save_dir / 'nomads_cb_err_missing.grib2'
",
            Some(&locals),
            Some(&locals),
        )
        .unwrap();
        let herbie = locals
            .get_item("StubHerbie")
            .unwrap()
            .unwrap()
            .call0()
            .unwrap();
        let config = locals
            .get_item("StubConfig")
            .unwrap()
            .unwrap()
            .call0()
            .unwrap();
        let fields = pyo3::types::PyList::new(py, ["TMP"]).unwrap();
        let err = super::download_nomads_native(
            py,
            &herbie,
            &config,
            ":TMP:2 m:",
            &fields,
            35.2,
            -97.4,
            &options,
        )
        .unwrap_err();
        assert!(err.is_instance_of::<pyo3::exceptions::PyRuntimeError>(py));
        assert!(err.to_string().contains("callback boom"));
    });
}
