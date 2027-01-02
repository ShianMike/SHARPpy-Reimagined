use super::super::Selection;
use super::*;
use crate::grib::ensemble_grid::Record;
use time::OffsetDateTime;

#[test]
#[ignore = "downloads public PEARP for SHARPMOD_ENSEMBLE_RUN (Unix seconds) and requires ecCodes"]
fn live_pearp_temperature() {
    use std::{env, path::PathBuf};
    let library = PathBuf::from(env::var_os("SHARPMOD_ECCODES_LIBRARY").unwrap());
    let run = OffsetDateTime::from_unix_timestamp(
        env::var("SHARPMOD_ENSEMBLE_RUN").unwrap().parse().unwrap(),
    )
    .unwrap();
    let hour = env::var("SHARPMOD_PE_ARPEGE_HOUR").map_or(6, |h| h.parse().unwrap());
    let selection = Selection::new("pearp", run, hour).unwrap();
    let d = Download {
        selection,
        library: &library,
        timeout: 30.,
        stop: &|| Ok(false),
    };
    pyo3::Python::initialize();
    let cache = FileCache::new(28 << 20, MEMBERS);
    let archive = crate::weather::runtime()
        .unwrap()
        .block_on(d.pearp_archive())
        .unwrap();
    let stats = crate::weather::runtime()
        .unwrap()
        .block_on(d.pearp_fields(&cache, Temperature, Field::Mean, &archive, None, 8))
        .unwrap();
    let (_, stats) = stats.into_iter().next().unwrap();
    let spread = stats.spread.unwrap();
    assert_eq!(stats.values.len(), 1440 * 721);
    let mut temps = Vec::new();
    for id in Pearp.member_range() {
        let field = Field::Member(id);
        let ticket = cache.reserve(Some((
            selection,
            field,
            Some((Temperature, archive.identity.clone())),
        )));
        assert!(!ticket.leader, "Missing packed member {id}");
        let bytes = ticket.wait(|| Ok(false)).unwrap();
        if id == 0 {
            assert!(d
                .grib(&bytes, Record::Data(Temperature, Field::Member(1)))
                .is_err());
            let mut wrong = selection;
            wrong.hour = if hour == 0 { 3 } else { 0 };
            assert!(Download {
                selection: wrong,
                ..d
            }
            .grib(&bytes, Record::Data(Temperature, field))
            .is_err());
        }
        let decoded = d.grib(&bytes, Record::Data(Temperature, field)).unwrap();
        assert_eq!(decoded.grid, stats.grid);
        assert_eq!(decoded.members[0].0, id);
        temps.push(
            decoded.members[0]
                .1
                .iter()
                .step_by(997)
                .copied()
                .collect::<Vec<_>>(),
        );
    }
    for (j, i) in (0..stats.values.len()).step_by(997).enumerate() {
        let mean = temps.iter().map(|t| f64::from(t[j])).sum::<f64>() / MEMBERS as f64;
        let variance = temps
            .iter()
            .map(|t| (f64::from(t[j]) - mean).powi(2))
            .sum::<f64>()
            / MEMBERS as f64;
        assert!((mean - f64::from(stats.values[i])).abs() < 0.00002);
        assert!((variance.sqrt() - f64::from(spread[i])).abs() < 0.00001);
    }
}

#[test]
#[ignore = "requires public GLOB025 member ranges in SHARPMOD_PE_ARPEGE_SAMPLES and ecCodes"]
fn pearp_map_records() {
    use crate::grib::ensemble_grid::{decode, pearp_headers};
    use std::{collections::HashSet, env, fs, path::PathBuf};
    let library = PathBuf::from(env::var_os("SHARPMOD_ECCODES_LIBRARY").unwrap());
    let root = PathBuf::from(env::var_os("SHARPMOD_PE_ARPEGE_SAMPLES").unwrap());
    let run = OffsetDateTime::from_unix_timestamp(
        env::var("SHARPMOD_ENSEMBLE_RUN").unwrap().parse().unwrap(),
    )
    .unwrap();
    // Each f{hour}.bin starts with the control and first perturbed member.
    let mut failures = vec![];
    for hour in [0, 3, 6, 12, 102] {
        let selection = Selection::new("pearp", run, hour).unwrap();
        let bytes = fs::read(root.join(format!("f{hour}.bin"))).unwrap();
        let mut required = HashSet::new();
        for p in Pearp
            .products()
            .into_iter()
            .filter(|p| p.available(Pearp, hour))
        {
            for var in p.components(Pearp) {
                required.extend(records(&var).iter().copied());
            }
        }
        let index = index::Index::default();
        index.observe(hour, 0, &bytes, bytes.len() as u64);
        let identified = required
            .iter()
            .map(|&v| PearpKey::new(v).unwrap())
            .collect::<HashSet<_>>();
        // The dominant three-hour code is also an input to the rate map.
        for id in [0, 1] {
            let published = pearp_headers(&bytes, hour)
                .filter(|(member, _, _)| *member == id)
                .map(|(_, key, _)| key)
                .collect::<HashSet<_>>();
            assert_eq!(
                published, identified,
                "Unmapped or unexpected GLOB025 records for F{hour:03} member {id}"
            );
        }
        for id in [0, 1] {
            for &var in &required {
                let Some(span) = index.span(PearpKey::new(var).unwrap(), id) else {
                    failures.push(format!("f{hour} {id} {var:?} missing"));
                    continue;
                };
                let frame = &bytes[span.start as usize..span.end as usize];
                let record = Record::Data(var, Field::Member(id));
                match decode(&library, frame, selection, record) {
                    Err(e) => failures.push(format!("f{hour} {id} {var:?} {e}")),
                    Ok(data) => {
                        let values = &data.members[0].1;
                        assert_eq!(values.len(), 1440 * 721);
                        if !values.iter().any(|&v| var.valid(v)) {
                            failures.push(format!("f{hour} {id} {var:?} no valid values"));
                        }
                    }
                }
            }
        }
        eprintln!(
            "F{hour:03}: {} inputs × 2 members, {} failures so far",
            required.len(),
            failures.len()
        );
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn bounds_the_public_archive_and_finds_edge_members() {
    let run = OffsetDateTime::from_unix_timestamp(1798675200).unwrap();
    let selection = Selection::new("pearp", run, 102).unwrap();
    let url = selection.url(Field::Mean).unwrap();
    assert!(url.ends_with("/202612310000/arpege_glob025_202612310000_102:00.grib"));
    assert_eq!(selection.url(Field::Member(34)).unwrap(), url);
    assert_eq!(selection.url(Field::Spread).unwrap(), url);
    let size = 4_071_307_372;
    assert_eq!(member_window(size, 0).unwrap().start, 0);
    assert_eq!(member_window(size, 34).unwrap().end, size);
    assert!(member_window(size, 17).unwrap().contains(&(size / 2)));
    assert!(member_window(size, 35).is_err());
    assert!(member_window(u64::MAX, 0).is_err());
    for id in Pearp.member_range() {
        let window = member_window(size, id).unwrap();
        for focus in [window.start, (window.start + window.end) / 2, window.end] {
            let mut ranges = search_ranges(window.clone(), focus);
            ranges.sort_by_key(|r| r.start);
            assert_eq!(ranges.first().unwrap().start, window.start);
            assert_eq!(ranges.last().unwrap().end, window.end);
            assert!(ranges
                .iter()
                .all(|r| r.end > r.start && r.end - r.start <= CHUNK as u64));
            assert!(ranges
                .windows(2)
                .all(|pair| pair[0].end >= pair[1].start + PEARP_HEADER as u64));
        }
    }
}

#[test]
fn interrupted_range_is_retried_once_with_the_same_version() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!("http://{}/pearp.grib", socket.local_addr().unwrap());
    let server = thread::spawn(move || {
        for body in ["AB", "WXYZ"] {
            let (mut client, _) = socket.accept().unwrap();
            let request = BufReader::new(&client)
                .lines()
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
                .to_lowercase();
            assert!(request.contains("range: bytes=4-7"));
            assert!(request.contains("if-match: \"first\""));
            write!(client,"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 4-7/16\r\nContent-Length: 4\r\nETag: \"first\"\r\nConnection: close\r\n\r\n{body}").unwrap();
        }
    });
    let identity = ObjectIdentity {
        etag: "\"first\"".into(),
        length: 16,
    };
    let archive = Archive {
        url,
        identity,
        index: Arc::default(),
        timeout: 3.,
        hour: 6,
        transferred: Cell::new(0),
        retried: Cell::new(false),
        stop: &|| Ok(false),
    };
    let bytes = crate::weather::runtime()
        .unwrap()
        .block_on(archive.fetch(4..8, 1))
        .unwrap();
    server.join().unwrap();
    assert_eq!(bytes, b"WXYZ");
    assert_eq!(archive.transferred.get(), 8);
}
