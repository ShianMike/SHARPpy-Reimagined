use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

struct Reply {
    status: u16,
    body: Vec<u8>,
    content_length: bool,
}

impl Reply {
    fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            content_length: true,
        }
    }
}

struct Server {
    base: String,
    calls: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    fn new(reply: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (recorded, stopping, reply) = (calls.clone(), stop.clone(), Arc::new(reply));
        let thread = thread::spawn(move || {
            let mut connections = Vec::new();
            for connection in listener.incoming() {
                let mut stream = connection.unwrap();
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                let (recorded, reply) = (recorded.clone(), reply.clone());
                connections.push(thread::spawn(move || {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let mut reader = BufReader::new(&stream);
                    let mut request = String::new();
                    reader.read_line(&mut request).unwrap();
                    let path = request.split_whitespace().nth(1).unwrap().to_owned();
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                            break;
                        }
                    }
                    recorded.lock().unwrap().push(path.clone());
                    let reply = reply(&path);
                    if reply.status == 0 {
                        return;
                    }
                    let mut headers =
                        format!("HTTP/1.1 {} Test\r\nConnection: close\r\n", reply.status);
                    if reply.content_length {
                        headers.push_str(&format!("Content-Length: {}\r\n", reply.body.len()));
                    }
                    headers.push_str("\r\n");
                    let _ = stream.write_all(headers.as_bytes());
                    let _ = stream.write_all(&reply.body);
                }));
            }
            for connection in connections {
                connection.join().unwrap();
            }
        });
        Self {
            base,
            calls,
            stop,
            thread: Some(thread),
        }
    }

    fn inventory(&self) -> VelocityInventory {
        let mut inventory = VelocityInventory::new();
        inventory.client = Ok(Client::builder()
            .no_proxy()
            .user_agent("sharpmod")
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap());
        inventory.base = self.base.clone();
        inventory
    }

    fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        self.thread.take().unwrap().join().unwrap();
    }
}

fn site(id: &str) -> &'static crate::radar_sites::RadarSite {
    crate::radar_sites::sites()
        .iter()
        .find(|site| site.id == id)
        .unwrap()
}

fn now() -> OffsetDateTime {
    OffsetDateTime::parse(
        "2026-01-01T00:30:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap()
}

fn listing(date: OffsetDateTime) -> Vec<u8> {
    let format = time::format_description::parse_borrowed::<2>(
        "[day]-[month repr:short]-[year] [hour]:[minute]",
    )
    .unwrap();
    format!(
        "<title>Index of /radar</title><tr><td><a href=\"sn.0000\">sn.0000</a></td><td align=\"right\">{}  </td></tr>",
        date.format(&format).unwrap()
    )
    .into_bytes()
}

fn statuses(result: &RadarTilts) -> Vec<&str> {
    result.tilts.iter().map(|cut| cut.status.as_str()).collect()
}

#[test]
fn parses_full_utc_dates_and_skips_bad_rows_and_sn_last() {
    let payload = br#"<title>Index of /radar</title>
<tr><td><a href="sn.0000">sn.0000</a></td><td align="right">31-Dec-2025 23:59  </td></tr>
<a href="sn.0001">scan</a>01-jAn-2026 00:30
<a href="sn.last">last</a>01-Jan-2026 00:31
<a href="sn.0002">bad</a>31-Feb-2026 00:30
<a href="sn.0003">bad</a>01-Jan-2026 24:30
<a href="sn.0004">bad</a>01-Jan-2026 00:30<a href="sn.12345">bad name</a>01-Jan-2026 00:31
<a href="sn.0005">bad</a>
01-Jan-2026 00:31"#;
    assert_eq!(
        scans(payload).unwrap(),
        vec![now() - time::Duration::minutes(31), now(), now()]
    );
    assert!(scans(b"<title>Index of /empty</title>").unwrap().is_empty());
    assert!(scans(b"<html>Upstream error</html>").is_err());
    assert!(scans(br#"<a href="sn.0000">bad</a>31-Feb-2026 00:30"#).is_err());
}

#[tokio::test]
async fn checks_seven_ordered_cuts_and_preserves_unknown_failures() {
    let server = Server::new(|path| {
        if path.contains("p99vz/") {
            Reply::new(404, "missing")
        } else if path.contains("p99v0/") {
            Reply::new(200, listing(now() - time::Duration::minutes(3)))
        } else if path.contains("p99va/") {
            Reply::new(200, listing(now() - time::Duration::minutes(80)))
        } else if path.contains("p99v1/") {
            Reply::new(500, "offline")
        } else if path.contains("p99vb/") {
            Reply::new(200, "<html>not a directory</html>")
        } else if path.contains("p99v2/") {
            Reply::new(200, "<title>Index of /empty</title>")
        } else {
            Reply::new(200, listing(now() + time::Duration::minutes(1)))
        }
    });
    let inventory = server.inventory();
    let clock = now().replace_nanosecond(123_456_789).unwrap();
    let result = inventory
        .availability(site("KTLX"), None, clock)
        .await
        .unwrap();
    assert_eq!(result.tilts.len(), 7);
    assert_eq!(result.site_id, "KTLX");
    assert_eq!(result.product, "velocity");
    assert_eq!(result.checked_at, "2026-01-01T00:30:00Z");
    assert_eq!(
        result
            .tilts
            .iter()
            .map(|cut| cut.tilt.as_str())
            .collect::<Vec<_>>(),
        TILTS
    );
    assert_eq!(
        statuses(&result),
        [
            "unavailable",
            "available",
            "unavailable",
            "unknown",
            "unknown",
            "unavailable",
            "unavailable"
        ]
    );
    assert_eq!(server.count(), 7);
    assert!(server
        .calls
        .lock()
        .unwrap()
        .iter()
        .all(|path| path.ends_with("/SI.ktlx/")));
    assert_eq!(inventory.directories.lock().unwrap().len(), 5);
}

#[tokio::test]
async fn history_reuses_listings_and_keeps_inclusive_time_boundaries() {
    let server = Server::new(|path| {
        let minutes = if path.contains("p99v0/") { 3 } else { 65 };
        Reply::new(200, listing(now() - time::Duration::minutes(minutes)))
    });
    let inventory = server.inventory();
    assert!(statuses(
        &inventory
            .availability(site("KTLX"), None, now())
            .await
            .unwrap()
    )
    .iter()
    .all(|status| *status == "available"));
    let old = inventory
        .availability(
            site("KTLX"),
            Some(now() - time::Duration::minutes(55)),
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        statuses(&old),
        [
            "available",
            "unavailable",
            "available",
            "available",
            "available",
            "available",
            "available"
        ]
    );
    let edge = inventory
        .availability(
            site("KTLX"),
            Some(now() - time::Duration::minutes(70)),
            now(),
        )
        .await
        .unwrap();
    assert_eq!(edge.tilts[0].status, "available");
    assert!(inventory
        .availability(
            site("KTLX"),
            Some(now() + time::Duration::minutes(1)),
            now()
        )
        .await
        .is_ok());
    assert_eq!(server.count(), 7);
    for target in [
        now() - time::Duration::minutes(70) - time::Duration::nanoseconds(1),
        now() + time::Duration::minutes(1) + time::Duration::nanoseconds(1),
    ] {
        assert!(inventory
            .availability(site("KTLX"), Some(target), now())
            .await
            .is_err());
    }
    assert_eq!(server.count(), 7);
}

#[tokio::test]
async fn forbidden_requires_nonempty_parent_listing_that_excludes_site() {
    let server = Server::new(|path| {
        if path.contains("/SI.") {
            return Reply::new(403, "forbidden");
        }
        match path {
            "/DS.p99vz/" => Reply::new(200, r#"<a href="SI.pgua/">other</a>"#),
            "/DS.p99v0/" => Reply::new(
                200,
                r#"<a href="SI.pgua/">other</a><a href="SI.ktlx/">requested</a>"#,
            ),
            "/DS.p99va/" => Reply::new(200, "<title>Index of /empty</title>"),
            "/DS.p99v1/" => Reply::new(
                200,
                r#"<a href="SI.ktlx.evil/">bad</a><a href="SI.KTLX/">bad</a>"#,
            ),
            "/DS.p99vb/" => Reply::new(503, r#"<a href="SI.pgua/">other</a>"#),
            _ => Reply::new(200, "<html>Upstream error</html>"),
        }
    });
    let inventory = server.inventory();
    let result = inventory
        .availability(site("KTLX"), None, now())
        .await
        .unwrap();
    assert_eq!(
        statuses(&result),
        [
            "unavailable",
            "unknown",
            "unknown",
            "unknown",
            "unknown",
            "unknown",
            "unknown"
        ]
    );
    assert_eq!(inventory.directories.lock().unwrap().len(), 1);
    assert_eq!(server.count(), 14);
    inventory
        .availability(site("KTLX"), None, now())
        .await
        .unwrap();
    assert_eq!(server.count(), 26);
}

#[tokio::test]
async fn cache_hits_expire_at_45_seconds_and_clear_and_evict_oldest() {
    let server = Server::new(|_| Reply::new(200, listing(now())));
    let inventory = server.inventory();
    let path = "DS.p99v0/SI.ktlx/";
    inventory.directory_scans(path).await.unwrap();
    inventory.directory_scans(path).await.unwrap();
    assert_eq!(server.count(), 1);
    inventory.directories.lock().unwrap()[0].cached_at = Instant::now() - CACHE_TTL;
    inventory.directory_scans(path).await.unwrap();
    assert_eq!(server.count(), 2);
    assert_eq!(inventory.directories.lock().unwrap().len(), 1);
    inventory.clear();
    assert!(inventory.directories.lock().unwrap().is_empty());
    inventory.directory_scans(path).await.unwrap();
    assert_eq!(server.count(), 3);
    {
        let mut cache = inventory.directories.lock().unwrap();
        cache.clear();
        for index in 0..CACHE_LIMIT {
            cache.push_back(Directory {
                path: format!("entry-{index}"),
                cached_at: Instant::now(),
                scans: Vec::new(),
            });
        }
    }
    inventory.directory_scans(path).await.unwrap();
    let cache = inventory.directories.lock().unwrap();
    assert_eq!(cache.len(), CACHE_LIMIT);
    assert_eq!(cache.front().unwrap().path, "entry-1");
    assert_eq!(cache.back().unwrap().path, path);
}

#[tokio::test]
async fn transport_errors_are_unknown_and_are_never_cached() {
    let server = Server::new(|_| Reply::new(0, ""));
    let inventory = server.inventory();
    for _ in 0..2 {
        let result = inventory
            .availability(site("KTLX"), None, now())
            .await
            .unwrap();
        assert!(statuses(&result).iter().all(|status| *status == "unknown"));
    }
    assert!(inventory.directories.lock().unwrap().is_empty());
    assert!(server.count() >= 14);
}

#[tokio::test]
async fn enforces_byte_limit_with_and_without_content_length() {
    let server = Server::new(|path| {
        let mut body = b"Index of /radar\n".to_vec();
        body.resize(
            if path.contains("exact/") {
                BYTE_LIMIT
            } else {
                BYTE_LIMIT + 1
            },
            b' ',
        );
        Reply {
            status: 200,
            body,
            content_length: !path.contains("stream/"),
        }
    });
    let inventory = server.inventory();
    assert!(inventory
        .directory_scans("exact/SI.ktlx/")
        .await
        .unwrap()
        .is_empty());
    for path in ["large/SI.ktlx/", "stream/SI.ktlx/"] {
        let error = inventory.directory_scans(path).await.unwrap_err();
        assert!(error.contains("byte budget"), "{error}");
    }
    assert_eq!(inventory.directories.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn request_limit_is_shared_across_inventory_instances() {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (pending, maximum) = (active.clone(), peak.clone());
    let server = Server::new(move |_| {
        let count = pending.fetch_add(1, Ordering::SeqCst) + 1;
        maximum.fetch_max(count, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(15));
        pending.fetch_sub(1, Ordering::SeqCst);
        Reply::new(200, listing(now()))
    });
    let (first, second) = (server.inventory(), server.inventory());
    let (first, second) = tokio::join!(
        first.availability(site("KTLX"), None, now()),
        second.availability(site("PGUA"), None, now())
    );
    assert_eq!(first.unwrap().tilts.len(), 7);
    assert_eq!(second.unwrap().tilts.len(), 7);
    assert_eq!(server.count(), 14);
    assert!((1..=3).contains(&peak.load(Ordering::SeqCst)));
    assert_eq!(active.load(Ordering::SeqCst), 0);
}

fn ref_scan_entries_e898e956(payload: &[u8]) -> Result<Vec<(OffsetDateTime, String)>, String> {
    if payload.len() > BYTE_LIMIT {
        return Err("velocity directory exceeded its byte budget".into());
    }
    let text = String::from_utf8_lossy(payload);
    let format = time::format_description::parse_borrowed::<2>(
        "[day]-[month repr:short case_sensitive:false]-[year] [hour]:[minute]",
    )
    .expect("static NOAA modification-time format");
    let mut entries = Vec::new();
    for entry in text.split("href=\"").skip(1) {
        let Some((name, row)) = entry.split_once('"') else {
            continue;
        };
        if name.len() != 7
            || !name.starts_with("sn.")
            || !name.as_bytes()[3..].iter().all(u8::is_ascii_digit)
        {
            continue;
        }
        let Some(stamp) = row
            .lines()
            .next()
            .unwrap_or("")
            .as_bytes()
            .windows(17)
            .find(|stamp| {
                stamp[2] == b'-' && stamp[6] == b'-' && stamp[11] == b' ' && stamp[14] == b':'
            })
        else {
            continue;
        };
        if let Some(date) = std::str::from_utf8(stamp)
            .ok()
            .and_then(|stamp| PrimitiveDateTime::parse(stamp, &format).ok())
        {
            entries.push((date.assume_utc(), name.to_owned()));
        }
    }
    Ok(entries)
}

fn ref_scans_e898e956(payload: &[u8]) -> Result<Vec<OffsetDateTime>, String> {
    let entries = ref_scan_entries_e898e956(payload)?;
    let text = String::from_utf8_lossy(payload);
    if entries.is_empty() && !text.contains("Index of /") {
        return Err("radar scan directory was not a directory listing".into());
    }
    Ok(entries.into_iter().map(|(date, _)| date).collect())
}

#[test]
fn scan_entries_and_scans_match_e898e956_across_calendar_utf8_and_budget_edges() {
    let mut malformed_utf8 = br#"<title>Index of /radar</title>
<a href="sn.0000">ok</a>29-Feb-2024 00:00
<a href="sn.0001">nonleap</a>29-Feb-2026 00:00
<a href="sn.0002">century</a>29-Feb-1900 12:00
<a href="sn.0003">leap400</a>29-Feb-2000 23:59
<a href="sn.0004">year0</a>01-jAn-0000 00:00
<a href="sn.0005">year9999</a>31-DEC-9999 23:59
<a href="sn.0006">neg</a>01-Jan--123 00:00
<a href="sn.0007">pos</a>01-Jan-+123 00:00
<a href="sn.0008">spacepad</a> 1-Jan-2026 00:30
"#
    .to_vec();
    malformed_utf8.extend_from_slice(b"<a href=\"sn.0009\">crlf</a>\r\n01-Jan-2026 00:30\n");
    malformed_utf8.extend_from_slice(b"<a href=\"sn.0010\">barecr</a>foo\r15-mAr-2026 19:45\r\n");
    malformed_utf8.extend_from_slice(
        b"<a href=\"sn.0011\">dup</a>15-Mar-2026 19:45\n<a href=\"sn.0011\">dup</a>15-Mar-2026 19:45\n",
    );
    malformed_utf8
        .extend_from_slice("<a href=\"sn.0012\">utf8split</a>é01-Jan-2026 00:30\n".as_bytes());
    malformed_utf8.extend_from_slice(
        b"<a href=\"sn.0013\">bad\xffbyte</a>01-\xffbc-2026 00:00 02-Apr-2026 04:05\r\n",
    );
    malformed_utf8
        .extend_from_slice("<a href=\"sn.0014\">midutf8</a>é0-Jan-2026 00:30\n".as_bytes());
    malformed_utf8.extend_from_slice(b"<a href=\"sn.0015\">fffdwin</a>\xff-Jan-2026 00:00\r\n");

    let mut over_budget = vec![b' '; BYTE_LIMIT + 1];
    over_budget[..10].copy_from_slice(b"Index of /");
    let mut exact_budget = vec![b' '; BYTE_LIMIT];
    exact_budget[..10].copy_from_slice(b"Index of /");

    let cases: &[&[u8]] = &[
        b"",
        b"<title>Index of /empty</title>",
        b"<html>502 Bad Gateway</html>",
        b"<a href=\"sn.0000\">singleton</a>01-Jan-2026 00:00",
        b"<a href=\"sn.0000\">unclosed",
        &malformed_utf8,
        &exact_budget,
        &over_budget,
    ];

    for case in cases {
        assert_eq!(scan_entries(case), ref_scan_entries_e898e956(case));
        assert_eq!(scans(case), ref_scans_e898e956(case));
    }
}
