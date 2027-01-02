use super::*;

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Barrier, Mutex,
    },
    thread::{self, JoinHandle},
};

#[tokio::test]
async fn failed_response_bodies_do_not_train_range_coalescing_latency() {
    let server = Server::new(|_| {
        let mut reply = Reply::new(206, b"GRI");
        reply
            .headers
            .push(("Content-Range", "bytes 10-13/100".into()));
        reply
    });
    let client = ModelClient::default();
    for _ in 0..2 {
        assert!(client
            .fetch(&server.url, 2., 4, Some((10, 13)), || Ok(false))
            .await
            .is_err());
        crate::transfer_policy::shared().observe(
            &server.url,
            1024 * 1024,
            Duration::from_secs(1),
            1,
        );
    }
    assert_eq!(
        crate::transfer_policy::shared().range_gap(&server.url, 2 * 1024 * 1024),
        2 * 1024 * 1024
    );
}

#[derive(Clone)]
struct Request {
    path: String,
    headers: HashMap<String, String>,
    port: u16,
}

struct Reply {
    status: u16,
    body: Vec<u8>,
    headers: Vec<(&'static str, String)>,
    chunks: usize,
    pause: Duration,
    close: bool,
}

impl Reply {
    fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            headers: Vec::new(),
            chunks: 1,
            pause: Duration::ZERO,
            close: false,
        }
    }
}

struct Server {
    url: String,
    requests: Arc<Mutex<Vec<Request>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    fn new(reply: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (recorded, stopping, reply) = (requests.clone(), stop.clone(), Arc::new(reply));
        let thread = thread::spawn(move || {
            let mut workers = Vec::new();
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                let (recorded, stopping, reply) =
                    (recorded.clone(), stopping.clone(), reply.clone());
                workers.push(thread::spawn(move || {
                    stream
                        .set_read_timeout(Some(Duration::from_millis(100)))
                        .unwrap();
                    let port = stream.peer_addr().unwrap().port();
                    let mut input = BufReader::new(stream);
                    loop {
                        if stopping.load(Ordering::SeqCst) {
                            break;
                        }
                        let mut line = String::new();
                        match input.read_line(&mut line) {
                            Ok(0) => break,
                            Err(error)
                                if matches!(
                                    error.kind(),
                                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                ) =>
                            {
                                continue
                            }
                            Err(_) => break,
                            Ok(_) => {}
                        }
                        let path = line.split_whitespace().nth(1).unwrap_or("").into();
                        let mut headers = HashMap::new();
                        loop {
                            let mut line = String::new();
                            match input.read_line(&mut line) {
                                Ok(0) | Err(_) => return,
                                Ok(_) if line == "\r\n" => break,
                                Ok(_) => {
                                    if let Some((name, value)) = line.split_once(':') {
                                        headers
                                            .insert(name.to_ascii_lowercase(), value.trim().into());
                                    }
                                }
                            }
                        }
                        let request = Request {
                            path,
                            headers,
                            port,
                        };
                        recorded.lock().unwrap().push(request.clone());
                        let response = reply(&request);
                        if response.status == 0 {
                            return;
                        }
                        let mut headers = format!("HTTP/1.1 {} Test\r\n", response.status);
                        if !response
                            .headers
                            .iter()
                            .any(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                            && !response.close
                        {
                            headers
                                .push_str(&format!("Content-Length: {}\r\n", response.body.len()));
                        }
                        if response.close {
                            headers.push_str("Connection: close\r\n");
                        }
                        for (name, value) in response.headers {
                            headers.push_str(&format!("{name}: {value}\r\n"));
                        }
                        headers.push_str("\r\n");
                        if input.get_mut().write_all(headers.as_bytes()).is_err() {
                            return;
                        }
                        let size = response.body.len().div_ceil(response.chunks).max(1);
                        for (index, chunk) in response.body.chunks(size).enumerate() {
                            if index > 0 {
                                thread::sleep(response.pause);
                            }
                            if input.get_mut().write_all(chunk).is_err() {
                                return;
                            }
                        }
                        if response.close {
                            return;
                        }
                    }
                }));
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        Self {
            url,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.url.trim_start_matches("http://"));
        self.thread.take().unwrap().join().unwrap();
    }
}

fn client() -> ModelClient {
    let _ = rustls::crypto::ring::default_provider().install_default();
    ModelClient {
        client: Ok(Client::builder()
            .no_proxy()
            .pool_max_idle_per_host(32)
            .retry(reqwest::retry::never())
            .build()
            .unwrap()),
    }
}

#[tokio::test]
async fn strong_object_identity_is_required_and_a_revision_change_rejects_the_body() {
    let server = Server::new(|request| {
        let probe = request
            .headers
            .get("range")
            .is_some_and(|range| range == "bytes=0-0");
        let mut reply = Reply::new(206, if probe { vec![1] } else { vec![1, 2, 3] });
        reply.headers.push((
            "content-range",
            if probe {
                "bytes 0-0/100"
            } else {
                "bytes 0-2/100"
            }
            .into(),
        ));
        reply
            .headers
            .push(("etag", if probe { "\"a\"" } else { "\"b\"" }.into()));
        reply
    });
    let client = client();
    let identity = client
        .identity(&server.url, 1., || Ok(false))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(identity.length, 100);
    assert!(matches!(
        client
            .fetch_version(&server.url, 1., 3, Some((0, 2)), Some(&identity), || Ok(
                false
            ))
            .await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        server.requests.lock().unwrap()[1].headers["if-match"],
        "\"a\""
    );
}

#[tokio::test]
async fn weak_etags_do_not_allow_cross_request_source_reuse() {
    let server = Server::new(|_| {
        let mut reply = Reply::new(206, vec![1]);
        reply
            .headers
            .push(("content-range", "bytes 0-0/100".into()));
        reply.headers.push(("etag", "W/\"a\"".into()));
        reply
    });
    assert_eq!(
        client()
            .identity(&server.url, 1., || Ok(false))
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn a_single_attempt_does_not_retry_provider_statuses_or_transport_failures() {
    for status in [429, 500, 503, 422] {
        let server = Server::new(move |_| Reply::new(status, b""));
        assert_eq!(
            client().fetch_once(&server.url, 1., 100).await,
            Err(Error::Http(status))
        );
        assert_eq!(server.count(), 1);
    }
    let server = Server::new(|_| Reply::new(0, b""));
    assert!(matches!(
        client().fetch_once(&server.url, 1., 100).await,
        Err(Error::Offline(_))
    ));
    assert_eq!(server.count(), 1);
}

#[tokio::test]
async fn ranges_keep_exact_headers_bytes_and_connection_reuse() {
    let server = Server::new(|request| {
        assert_eq!(request.headers.get("range").unwrap(), "bytes=10-13");
        assert_eq!(request.headers.get("accept-encoding").unwrap(), "identity");
        let mut reply = Reply::new(206, b"GRIB");
        reply
            .headers
            .push(("Content-Range", "bytes 10-13/100".into()));
        reply
    });
    let client = client();
    for _ in 0..2 {
        assert_eq!(
            client
                .fetch(
                    &format!("{}/field", server.url),
                    2.,
                    4,
                    Some((10, 13)),
                    || Ok(false)
                )
                .await
                .unwrap(),
            b"GRIB"
        );
    }
    let calls = server.requests.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].path, "/field");
    assert_eq!(calls[0].port, calls[1].port);
}

#[tokio::test]
async fn rejects_ignored_misaligned_and_truncated_ranges() {
    for (status, range, body) in [
        (200, "", "0123456789ABCDEF"),
        (206, "bytes 0-3/16", "0123"),
        (206, "bytes 8-9/16", "89"),
        (206, "bytes 8-11/16", "89"),
        (206, "", "89AB"),
    ] {
        let server = Server::new(move |_| {
            let mut reply = Reply::new(status, body.as_bytes());
            if !range.is_empty() {
                reply.headers.push(("Content-Range", range.into()));
            }
            reply
        });
        assert!(matches!(
            client()
                .fetch(&server.url, 2., 4096, Some((8, 11)), || Ok(false))
                .await,
            Err(Error::Invalid(_))
        ));
    }
    let server = Server::new(|_| {
        let mut reply = Reply::new(206, b"89AB");
        reply
            .headers
            .push(("Content-Range", "bytes 8-11/12".into()));
        reply
    });
    assert_eq!(
        client()
            .fetch(&server.url, 2., 4096, Some((8, 100)), || Ok(false))
            .await
            .unwrap(),
        b"89AB"
    );
}

#[tokio::test]
async fn whole_file_requests_reject_unsolicited_partial_content() {
    let server = Server::new(|request| {
        assert!(!request.headers.contains_key("range"));
        let mut reply = Reply::new(206, b"GRIB");
        reply.headers.push(("Content-Range", "bytes 0-3/16".into()));
        reply
    });
    assert!(matches!(
        client().fetch_once(&server.url, 1., 128).await,
        Err(Error::Invalid(_))
    ));
}

#[tokio::test]
async fn budgets_are_enforced_with_and_without_content_length() {
    for close in [false, true] {
        let server = Server::new(move |_| Reply {
            close,
            ..Reply::new(200, b"12345")
        });
        assert_eq!(
            client()
                .fetch(&server.url, 2., 4, None, || Ok(false))
                .await
                .unwrap_err(),
            Error::Budget
        );
    }
}

#[tokio::test]
async fn unpublished_http_errors_and_connection_failures_stay_distinct() {
    for status in [403, 404, 400, 500] {
        let server = Server::new(move |_| Reply::new(status, b"bad"));
        let error = client()
            .fetch(&server.url, 2., 100, None, || Ok(false))
            .await
            .unwrap_err();
        if status == 500 {
            assert!(matches!(error, Error::Offline(_)));
        } else {
            assert_eq!(
                error,
                if status == 403 || status == 404 {
                    Error::Unavailable(status)
                } else {
                    Error::Http(status)
                }
            );
        }
        assert_eq!(server.count(), if status == 500 { 3 } else { 1 });
    }
    let server = Server::new(|_| Reply::new(0, b""));
    assert!(matches!(
        client()
            .fetch(&server.url, 1., 100, None, || Ok(false))
            .await,
        Err(Error::Offline(_))
    ));
    assert_eq!(server.count(), 3);
}

#[tokio::test]
async fn transient_statuses_retry_twice_and_honour_retry_after() {
    for status in [429, 500, 502, 503, 504, 413] {
        let hits = Arc::new(AtomicUsize::new(0));
        let count = hits.clone();
        let server = Server::new(move |_| {
            let status = if count.fetch_add(1, Ordering::SeqCst) < 2 {
                status
            } else {
                200
            };
            Reply {
                headers: vec![("Retry-After", "0".into())],
                ..Reply::new(status, b"GRIB")
            }
        });
        assert_eq!(
            client()
                .fetch(&server.url, 2., 100, None, || Ok(false))
                .await
                .unwrap(),
            b"GRIB"
        );
        assert_eq!(server.count(), 3);
    }
    assert_eq!(
        retry_after(Some(&header::HeaderValue::from_static("2"))),
        Some(Duration::from_secs(2))
    );
    assert_eq!(
        retry_after(Some(&header::HeaderValue::from_static(
            "Wed, 21 Oct 2015 07:28:00 GMT"
        ))),
        Some(Duration::ZERO)
    );
    assert_eq!(
        retry_after(Some(&header::HeaderValue::from_static("invalid"))),
        None
    );
}

#[tokio::test]
async fn per_read_timeout_allows_a_long_transfer_with_active_chunks() {
    let server = Server::new(|_| Reply {
        chunks: 4,
        pause: Duration::from_millis(200),
        ..Reply::new(200, b"12345678")
    });
    let started = std::time::Instant::now();
    assert_eq!(
        client()
            .fetch(&server.url, 0.5, 8, None, || Ok(false))
            .await
            .unwrap(),
        b"12345678"
    );
    assert!(started.elapsed() > Duration::from_millis(500));
}

#[tokio::test]
async fn cancellation_stops_before_network_and_during_retry_and_reads() {
    let server = Server::new(|_| Reply::new(200, b"GRIB"));
    assert_eq!(
        client()
            .fetch(&server.url, 2., 100, None, || Ok(true))
            .await
            .unwrap_err(),
        Error::Cancelled
    );
    assert_eq!(server.count(), 0);
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let server = Server::new(move |_| {
        stopping.store(true, Ordering::SeqCst);
        Reply {
            headers: vec![("Retry-After", "10".into())],
            ..Reply::new(503, b"busy")
        }
    });
    assert_eq!(
        client()
            .fetch(&server.url, 2., 100, None, || Ok(
                stop.load(Ordering::SeqCst)
            ))
            .await
            .unwrap_err(),
        Error::Cancelled
    );
    assert_eq!(server.count(), 1);
    let server = Server::new(|_| Reply {
        chunks: 2,
        pause: Duration::from_secs(2),
        ..Reply::new(200, vec![42; 131072])
    });
    let started = std::time::Instant::now();
    assert_eq!(
        client()
            .fetch(&server.url, 2., 200000, None, || Ok(
                started.elapsed() > Duration::from_millis(80)
            ))
            .await
            .unwrap_err(),
        Error::Cancelled
    );
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn retains_all_connections_between_concurrent_bursts() {
    for workers in [16, 32] {
        let barrier = Arc::new(Barrier::new(workers));
        let server = Server::new(move |_| {
            barrier.wait();
            Reply::new(200, b"GRIB")
        });
        let client = Arc::new(client());
        for _ in 0..2 {
            let mut tasks = tokio::task::JoinSet::new();
            for _ in 0..workers {
                let (client, url) = (client.clone(), server.url.clone());
                tasks.spawn(async move { client.fetch(&url, 5., 4, None, || Ok(false)).await });
            }
            while let Some(result) = tasks.join_next().await {
                assert_eq!(result.unwrap().unwrap(), b"GRIB");
            }
        }
        let ports: std::collections::HashSet<_> = server
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|call| call.port)
            .collect();
        assert_eq!(ports.len(), workers);
    }
}

#[tokio::test]
async fn rejects_invalid_url_timeout_and_ranges_before_network() {
    let server = Server::new(|_| Reply::new(200, b""));
    for (url, timeout, range) in [
        ("file:///etc/passwd", 2., None),
        (server.url.as_str(), 0., None),
        (server.url.as_str(), f64::INFINITY, None),
        (server.url.as_str(), 2., Some((10, 9))),
    ] {
        assert!(matches!(
            client().fetch(url, timeout, 100, range, || Ok(false)).await,
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(server.count(), 0);
}

#[tokio::test]
async fn mirror_probes_measure_new_connections_and_consume_the_whole_range() {
    let server = Server::new(|request| {
        assert_eq!(request.headers.get("range").unwrap(), "bytes=0-65535");
        assert_eq!(request.headers.get("accept-encoding").unwrap(), "identity");
        let mut reply = Reply::new(206, vec![1; 65536]);
        reply
            .headers
            .push(("Content-Range", "bytes 0-65535/12610787".into()));
        reply.chunks = 4;
        reply.pause = Duration::from_millis(10);
        reply
    });
    for _ in 0..2 {
        let (size, elapsed) =
            ModelClient::probe_sources(vec![server.url.clone()]).await[0].unwrap();
        assert_eq!(size, 12610787);
        assert!(elapsed >= 0.025);
    }
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_ne!(requests[0].port, requests[1].port);
}

#[tokio::test]
async fn mirror_failures_require_206_and_a_numeric_total_without_retrying() {
    for (status, range) in [
        (200, "bytes 0-3/100"),
        (503, "bytes 0-3/100"),
        (206, "bytes 0-3/*"),
        (206, "bad"),
    ] {
        let server = Server::new(move |_| {
            let mut reply = Reply::new(status, b"GRIB");
            reply.headers.push(("Content-Range", range.into()));
            reply
        });
        assert_eq!(
            ModelClient::probe_sources(vec![server.url.clone()]).await[0],
            None
        );
        assert_eq!(server.count(), 1);
    }
    let server = Server::new(|_| Reply::new(206, b"GRIB"));
    assert_eq!(
        ModelClient::probe_sources(vec![server.url.clone()]).await[0],
        None
    );
    assert_eq!(
        ModelClient::probe_sources(vec!["file:///wrong".into()]).await[0],
        None
    );
}

#[tokio::test]
async fn mirror_probes_reject_wrong_spans_and_incomplete_bodies() {
    let client = client().client.unwrap();
    for range in [
        "bogus/100",
        "bytes 4-7/100",
        "bytes 0-3/3",
        "bytes 0-3/0",
        "bytes 0-4/100",
        "bytes 0-2/100",
        "bytes 0-65536/100000",
    ] {
        let server = Server::new(move |_| {
            let mut reply = Reply::new(206, b"GRIB");
            reply.headers.push(("Content-Range", range.into()));
            reply
        });
        assert_eq!(probe_range(&client, &server.url).await, None, "{range}");
    }
}

#[tokio::test]
async fn mirror_probes_check_the_last_chunk_too() {
    let client = client().client.unwrap();
    for (last, available) in [(3, true), (4, false), (2, false)] {
        let server = Server::new(move |_| {
            let mut reply = Reply::new(206, b"2\r\nGR\r\n2\r\nIB\r\n0\r\n\r\n");
            reply.close = true;
            reply.headers.push(("Transfer-Encoding", "chunked".into()));
            reply
                .headers
                .push(("Content-Range", format!("bytes 0-{last}/100")));
            reply
        });
        assert_eq!(probe_range(&client, &server.url).await.is_some(), available);
    }
}

#[tokio::test]
async fn mirror_read_deadlines_reset_on_progress_and_reject_a_stalled_body() {
    let server = Server::new(|_| {
        let mut reply = Reply::new(206, vec![1; 500]);
        reply
            .headers
            .push(("Content-Range", "bytes 0-499/1000".into()));
        reply.chunks = 5;
        reply.pause = Duration::from_millis(40);
        reply
    });
    let client = Client::builder()
        .no_proxy()
        .read_timeout(Duration::from_millis(120))
        .retry(reqwest::retry::never())
        .build()
        .unwrap();
    let (size, elapsed) = probe_range(&client, &server.url).await.unwrap();
    assert_eq!(size, 1000);
    assert!(elapsed >= 0.14);
    let client = Client::builder()
        .no_proxy()
        .read_timeout(Duration::from_millis(10))
        .retry(reqwest::retry::never())
        .build()
        .unwrap();
    assert_eq!(probe_range(&client, &server.url).await, None);
}

#[tokio::test]
async fn mirror_batches_keep_input_order_with_four_concurrent_requests() {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (running, high) = (active.clone(), peak.clone());
    let server = Server::new(move |request| {
        let count = running.fetch_add(1, Ordering::SeqCst) + 1;
        high.fetch_max(count, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(20));
        running.fetch_sub(1, Ordering::SeqCst);
        let index: u64 = request.path.trim_start_matches('/').parse().unwrap();
        let mut reply = Reply::new(206, b"GRIB");
        reply
            .headers
            .push(("Content-Range", format!("bytes 0-3/{}", 1000 + index)));
        reply
    });
    for _ in 0..2 {
        let urls = (0..12)
            .map(|index| format!("{}/{index}", server.url))
            .collect();
        let results = ModelClient::probe_sources(urls).await;
        assert_eq!(
            results
                .iter()
                .map(|probe| probe.unwrap().0)
                .collect::<Vec<_>>(),
            (1000..1012).collect::<Vec<_>>()
        );
    }
    let requests = server.requests.lock().unwrap();
    let first: std::collections::HashSet<_> =
        requests[..12].iter().map(|request| request.port).collect();
    assert!(requests[12..]
        .iter()
        .all(|request| !first.contains(&request.port)));
    assert_eq!(peak.load(Ordering::SeqCst), 4);
    assert_eq!(active.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn range_headers_timeouts_and_identity_checks_match_e898e956_reference() {
    for (start, end) in [
        (0, 0),
        (0, 65535),
        (10, 13),
        (0, u64::MAX),
        (u64::MAX - 1, u64::MAX),
        (u64::MAX, u64::MAX),
    ] {
        assert_eq!(
            range_header(start, end).to_str().unwrap(),
            format!("bytes={start}-{end}")
        );
    }

    let server = Server::new(|_| Reply::new(200, b"ok"));
    for bad_timeout in [
        -0.0_f64,
        0.0,
        -1.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert_eq!(
            client()
                .fetch(&server.url, bad_timeout, 16, None, || Ok(false))
                .await,
            Err(Error::Invalid("invalid model timeout".into()))
        );
    }
    assert_eq!(
        wait(async { 42usize }, Duration::MAX, &|| Ok(false)).await,
        Err(Error::Invalid("model timeout is out of range".into()))
    );
    assert_eq!(
        wait(async { 7usize }, Duration::from_millis(50), &|| Err(
            "boom".into()
        ))
        .await,
        Err(Error::Invalid("boom".into()))
    );
    assert_eq!(
        wait(
            std::future::pending::<usize>(),
            Duration::from_nanos(1),
            &|| Ok(false)
        )
        .await,
        Err(Error::Offline("request timed out".into()))
    );

    assert_eq!(
        wait(
            async {
                loop {
                    tokio::task::yield_now().await;
                }
            },
            Duration::from_millis(65),
            &|| Ok(false),
        )
        .await,
        Err(Error::Offline("request timed out".into()))
    );

    let id_server = Server::new(|request| {
        let probe = request
            .headers
            .get("range")
            .is_some_and(|range| range == "bytes=0-0");
        let mut reply = Reply::new(206, if probe { vec![b'G'] } else { b"GRIB".to_vec() });
        reply.headers.push((
            "content-range",
            if probe {
                "bytes 0-0/100"
            } else {
                "bytes 0-3/100"
            }
            .into(),
        ));
        reply.headers.push(("etag", "\"v1\"".into()));
        reply
    });
    let id = client()
        .identity(&id_server.url, 1.0, || Ok(false))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        id,
        ObjectIdentity {
            etag: "\"v1\"".into(),
            length: 100
        }
    );
    assert_eq!(
        client()
            .fetch_version(&id_server.url, 1.0, 16, Some((0, 3)), Some(&id), || Ok(
                false
            ))
            .await
            .unwrap(),
        b"GRIB"
    );
    let raw_response = client()
        .fetch_attempts(
            &id_server.url,
            1.0,
            16,
            Some((0, 3)),
            Some(&id),
            2,
            false,
            || Ok(false),
        )
        .await
        .unwrap();
    assert_eq!(raw_response.bytes, b"GRIB");
    assert_eq!(raw_response.identity, None);

    let single_payload: Vec<u8> = (0..1024).map(|idx| (idx % 251) as u8).collect();
    let multi_payload: Vec<u8> = (0..(32 * 1024)).map(|idx| (idx % 241) as u8).collect();
    let single_body = single_payload.clone();
    let sized_body = multi_payload.clone();
    let body_server = Server::new(move |request| match request.path.as_str() {
        "/single" => Reply::new(200, single_body.clone()),
        "/sized-multi" => {
            let mut reply = Reply::new(200, sized_body.clone());
            reply.chunks = 4;
            reply.pause = Duration::from_millis(2);
            reply
        }
        "/unsized-multi" => {
            let mut reply = Reply::new(200, sized_body.clone());
            reply.chunks = 4;
            reply.pause = Duration::from_millis(2);
            reply.close = true;
            reply
        }
        _ => Reply::new(404, b""),
    });
    assert_eq!(
        client()
            .fetch(
                &format!("{}/single", body_server.url),
                2.0,
                2048,
                None,
                || { Ok(false) }
            )
            .await
            .unwrap(),
        single_payload
    );
    assert_eq!(
        client()
            .fetch(
                &format!("{}/sized-multi", body_server.url),
                2.0,
                64 * 1024,
                None,
                || Ok(false)
            )
            .await
            .unwrap(),
        multi_payload
    );
    assert_eq!(
        client()
            .fetch(
                &format!("{}/unsized-multi", body_server.url),
                2.0,
                64 * 1024,
                None,
                || Ok(false)
            )
            .await
            .unwrap(),
        multi_payload
    );
}

#[tokio::test(start_paused = true)]
async fn wait_multi_tick_deadline_transition_times_out_at_exact_deadline() {
    let start = tokio::time::Instant::now();
    let calls = AtomicUsize::new(0);
    let result = wait(
        std::future::pending::<usize>(),
        Duration::from_millis(120),
        &|| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(false)
        },
    )
    .await;
    assert_eq!(result, Err(Error::Offline("request timed out".into())));
    assert_eq!(start.elapsed(), Duration::from_millis(120));
    // 1 initial entry check + 50 ms + 100 ms + 120 ms deadline tick = 4
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn nomads_locationless_302_rate_limit_retries_instead_of_budget_or_html() {
    let html = vec![b'X'; 717];
    // 1. Retries twice on locationless 302 during 1-byte identity probe, then succeeds on 3rd try.
    let hits = Arc::new(AtomicUsize::new(0));
    let count = hits.clone();
    let html_probe = html.clone();
    let server = Server::new(move |_| {
        if count.fetch_add(1, Ordering::SeqCst) < 2 {
            Reply {
                headers: vec![("Retry-After", "0".into())],
                ..Reply::new(302, html_probe.clone())
            }
        } else {
            let mut reply = Reply::new(206, vec![7]);
            reply
                .headers
                .push(("content-range", "bytes 0-0/100".into()));
            reply.headers.push(("etag", "\"ok\"".into()));
            reply
        }
    });
    let identity = client()
        .identity(&server.url, 2.0, || Ok(false))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(identity.length, 100);
    assert_eq!(server.count(), 3);

    // 2. Exhausted locationless 302 reports rate-limit Offline error (never Budget or Ok(html)).
    let html_exhausted = html.clone();
    let exhausted = Server::new(move |_| Reply {
        headers: vec![("Retry-After", "0".into())],
        ..Reply::new(302, html_exhausted.clone())
    });
    let err = client()
        .identity(&exhausted.url, 2.0, || Ok(false))
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::Offline(ref msg) if msg.contains("rate limited") && msg.contains("302")),
        "unexpected error: {err:?}"
    );
    assert_eq!(exhausted.count(), 3);

    // 3. Single-shot fetch_once maps locationless 302 to Http(429) without returning HTML.
    let once_server = Server::new(move |_| Reply::new(302, html.clone()));
    assert_eq!(
        client().fetch_once(&once_server.url, 2.0, 4096).await,
        Err(Error::Http(429))
    );
    assert_eq!(once_server.count(), 1);

    // 4. Other unexpected non-2xx statuses (e.g. 304) fail with Http(status).
    let non_2xx = Server::new(|_| Reply::new(304, b""));
    assert_eq!(
        client()
            .fetch(&non_2xx.url, 2.0, 4096, None, || Ok(false))
            .await,
        Err(Error::Http(304))
    );
}
