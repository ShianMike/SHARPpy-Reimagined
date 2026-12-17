//! Learn only from completed transfers; keep request caps and byte budgets intact.
use reqwest::Url;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

#[derive(Clone, Copy, Default)]
struct Sample {
    count: usize,
    seconds_per_byte: f64,
}

#[derive(Clone, Copy, Default)]
struct History {
    present: bool,
    calls: usize,
    workers: [Sample; 8],
}

#[derive(Default)]
struct Histories {
    entries: usize,
    by_host: HashMap<Box<str>, [History; 3]>,
}

#[derive(Default)]
pub struct Policy {
    histories: Mutex<Histories>,
    decode: Mutex<Option<Sample>>,
    latency: Mutex<HashMap<Box<str>, (usize, f64)>>,
}

fn bucket(bytes: u64) -> u8 {
    if bytes < 1024 * 1024 {
        0
    } else if bytes < 16 * 1024 * 1024 {
        1
    } else {
        2
    }
}

fn is_canonical_ipv4(host: &[u8]) -> bool {
    let mut parts = 0usize;
    for part in host.split(|&b| b == b'.') {
        parts += 1;
        if parts > 4 || part.is_empty() || part.len() > 3 || (part.len() > 1 && part[0] == b'0') {
            return false;
        }
        let mut val = 0u16;
        for &b in part {
            if !b.is_ascii_digit() {
                return false;
            }
            val = val * 10 + u16::from(b - b'0');
        }
        if val > 255 {
            return false;
        }
    }
    parts == 4
}

fn is_fast_ascii_domain(host: &[u8]) -> bool {
    if host.is_empty() || host.len() > 200 {
        return false;
    }
    let mut last_first = 0u8;
    for label in host.split(|&b| b == b'.') {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        if !label[0].is_ascii_alphanumeric() || !label[label.len() - 1].is_ascii_alphanumeric() {
            return false;
        }
        let mut prev_hyphen = false;
        for &b in label {
            if b == b'-' {
                if prev_hyphen {
                    return false;
                }
                prev_hyphen = true;
            } else if b.is_ascii_alphanumeric() {
                prev_hyphen = false;
            } else {
                return false;
            }
        }
        last_first = label[0];
    }
    last_first.is_ascii_alphabetic()
}

fn write_u16_decimal(mut port: u16, out: &mut [u8]) -> usize {
    if port == 0 {
        out[0] = b'0';
        return 1;
    }
    let mut tmp = [0u8; 5];
    let mut n = 0;
    while port > 0 {
        tmp[n] = b'0' + (port % 10) as u8;
        port /= 10;
        n += 1;
    }
    tmp[..n].reverse();
    out[..n].copy_from_slice(&tmp[..n]);
    n
}

fn slow_host_key(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    Some(format!(
        "{}://{}:{}",
        parsed.scheme(),
        parsed.host_str()?,
        parsed.port_or_known_default()?
    ))
}

fn with_host_key<R>(url: &str, f: impl FnOnce(&str) -> R) -> Option<R> {
    let bytes = url.as_bytes();
    let (scheme, default_port, rest) = if bytes
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"https://"))
    {
        (&b"https://"[..], 443u16, &bytes[8..])
    } else if bytes
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"http://"))
    {
        (&b"http://"[..], 80u16, &bytes[7..])
    } else {
        return slow_host_key(url).as_deref().map(f);
    };

    let auth_end = rest
        .iter()
        .position(|&b| matches!(b, b'/' | b'?' | b'#' | b'\\'))
        .unwrap_or(rest.len());
    let auth = &rest[..auth_end];
    let (host_bytes, port_opt) = match auth.iter().position(|&b| b == b':') {
        None => (auth, Some(default_port)),
        Some(colon) => {
            let raw_port = &auth[colon + 1..];
            let port = if !raw_port.is_empty()
                && raw_port.len() <= 5
                && raw_port.iter().all(u8::is_ascii_digit)
            {
                let mut val = 0u32;
                for &b in raw_port {
                    val = val * 10 + u32::from(b - b'0');
                }
                u16::try_from(val).ok()
            } else {
                None
            };
            (&auth[..colon], port)
        }
    };

    if let Some(port) = port_opt {
        if is_fast_ascii_domain(host_bytes) || is_canonical_ipv4(host_bytes) {
            let mut buf = [0u8; 256];
            let mut pos = scheme.len();
            buf[..pos].copy_from_slice(scheme);
            for &b in host_bytes {
                buf[pos] = b.to_ascii_lowercase();
                pos += 1;
            }
            buf[pos] = b':';
            pos += 1;
            pos += write_u16_decimal(port, &mut buf[pos..]);
            let key = std::str::from_utf8(&buf[..pos]).expect("ASCII host key");
            return Some(f(key));
        }
    }

    slow_host_key(url).as_deref().map(f)
}

impl Histories {
    fn with_history<R>(&mut self, host: &str, b: usize, mut f: impl FnMut(&mut History) -> R) -> R {
        if self.entries >= 192
            && !self
                .by_host
                .get(host)
                .is_some_and(|buckets| buckets[b].present)
        {
            self.by_host.clear();
            self.entries = 0;
        }
        if let Some(buckets) = self.by_host.get_mut(host) {
            let history = &mut buckets[b];
            if !history.present {
                history.present = true;
                self.entries += 1;
            }
            return f(history);
        }
        let mut buckets: [History; 3] = Default::default();
        buckets[b].present = true;
        self.entries += 1;
        f(&mut self.by_host.entry(host.into()).or_insert(buckets)[b])
    }
}

impl Policy {
    pub fn observe_latency(&self, url: &str, elapsed: Duration) {
        with_host_key(url, |host| {
            let mut latency = self.latency.lock().unwrap();
            if let Some(value) = latency.get_mut(host) {
                value.1 = if value.0 == 0 {
                    elapsed.as_secs_f64()
                } else {
                    0.75 * value.1 + 0.25 * elapsed.as_secs_f64()
                };
                value.0 = value.0.saturating_add(1);
            } else {
                if latency.len() >= 64 {
                    latency.clear();
                }
                latency.insert(host.into(), (1, elapsed.as_secs_f64()));
            }
        });
    }

    pub fn range_gap(&self, url: &str, ceiling: u64) -> u64 {
        let Some(gap) = with_host_key(url, |host| {
            let latency = self
                .latency
                .lock()
                .unwrap()
                .get(host)
                .filter(|value| value.0 >= 2)
                .map(|value| value.1);
            let histories = self.histories.lock().unwrap();
            let rate = histories
                .by_host
                .get(host)
                .into_iter()
                .flat_map(|buckets| buckets.iter())
                .filter(|history| history.present)
                .flat_map(|history| history.workers.iter())
                .filter(|sample| sample.count >= 2)
                .map(|sample| sample.seconds_per_byte)
                .min_by(f64::total_cmp);
            match (latency, rate) {
                (Some(latency), Some(rate)) if rate > 0. => {
                    ((latency / rate) as u64).clamp(ceiling.min(16384), ceiling)
                }
                _ => ceiling,
            }
        }) else {
            return ceiling;
        };
        gap
    }

    pub fn observe_decode(&self, bytes: u64, elapsed: Duration) {
        if bytes < 65536 || elapsed.is_zero() {
            return;
        }
        let mut decode = self.decode.lock().unwrap();
        let sample = decode.get_or_insert_with(Sample::default);
        let rate = elapsed.as_secs_f64() / bytes as f64;
        sample.seconds_per_byte = if sample.count == 0 {
            rate
        } else {
            0.75 * sample.seconds_per_byte + 0.25 * rate
        };
        sample.count = sample.count.saturating_add(1);
    }

    pub fn decode_seconds(&self, bytes: u64) -> Option<f64> {
        self.decode
            .lock()
            .unwrap()
            .as_ref()
            .filter(|sample| sample.count >= 2)
            .map(|sample| sample.seconds_per_byte * bytes as f64)
    }

    pub fn observe(&self, url: &str, bytes: u64, elapsed: Duration, workers: usize) {
        if bytes < 65536 || elapsed.is_zero() || !(1..=8).contains(&workers) {
            return;
        }
        with_host_key(url, |host| {
            let b = usize::from(bucket(bytes));
            let mut histories = self.histories.lock().unwrap();
            histories.with_history(host, b, |history| {
                let sample = &mut history.workers[workers - 1];
                let rate = elapsed.as_secs_f64() / bytes as f64;
                sample.seconds_per_byte = if sample.count == 0 {
                    rate
                } else {
                    0.75 * sample.seconds_per_byte + 0.25 * rate
                };
                sample.count = sample.count.saturating_add(1);
            });
        });
    }

    pub fn seconds(&self, url: &str, bytes: u64) -> Option<f64> {
        with_host_key(url, |host| {
            let b = usize::from(bucket(bytes));
            let histories = self.histories.lock().unwrap();
            let history = &histories.by_host.get(host)?[b];
            if !history.present {
                return None;
            }
            history
                .workers
                .iter()
                .filter(|sample| sample.count >= 2)
                .map(|sample| bytes as f64 * sample.seconds_per_byte)
                .min_by(f64::total_cmp)
        })?
    }

    pub fn workers(&self, url: &str, bytes: u64, ceiling: usize) -> usize {
        let ceiling = ceiling.clamp(1, 8);
        if bytes < 65536 {
            return ceiling;
        }
        let Some(selected) = with_host_key(url, |host| {
            let b = usize::from(bucket(bytes));
            let mut histories = self.histories.lock().unwrap();
            histories.with_history(host, b, |history| {
                history.calls = history.calls.wrapping_add(1);
                let candidates = [ceiling, (ceiling / 2).max(1), 1];
                // Start with the established cap. Calibrate fewer workers only after two
                // actual samples; never race duplicate downloads just to benchmark.
                if history.workers[ceiling - 1].count < 2 {
                    return ceiling;
                }
                let best = candidates
                    .iter()
                    .copied()
                    .filter(|&candidate| history.workers[candidate - 1].count >= 2)
                    .min_by(|&a, &b| {
                        history.workers[a - 1]
                            .seconds_per_byte
                            .total_cmp(&history.workers[b - 1].seconds_per_byte)
                    })
                    .unwrap_or(ceiling);
                if history.calls.is_multiple_of(16) {
                    candidates[(history.calls / 16) % candidates.len()]
                } else {
                    best
                }
            })
        }) else {
            return ceiling;
        };
        selected
    }
}

pub fn shared() -> &'static Policy {
    static POLICY: OnceLock<Policy> = OnceLock::new();
    POLICY.get_or_init(Policy::default)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn range_coalescing_uses_measured_latency_without_exceeding_the_caller_budget() {
        let policy = Policy::default();
        let url = "https://slow.example/a";
        assert_eq!(policy.range_gap(url, 2 * 1024 * 1024), 2 * 1024 * 1024);
        for _ in 0..2 {
            policy.observe(url, 1024 * 1024, Duration::from_secs(1), 1);
            policy.observe_latency(url, Duration::from_millis(50));
        }
        let gap = policy.range_gap(url, 2 * 1024 * 1024);
        assert!((50000..55000).contains(&gap));
        assert_eq!(policy.range_gap(url, 16384), 16384);
        assert_eq!(policy.range_gap(url, 0), 0);
    }
    #[test]
    fn learns_complete_transfers_and_respects_caps_sizes_and_hosts() {
        let policy = Policy::default();
        let url = "https://aws.example/model.grib2";
        assert_eq!(policy.workers(url, 8 * 1024 * 1024, 4), 4);
        for workers in [4, 2, 1] {
            for _ in 0..2 {
                policy.observe(
                    url,
                    8 * 1024 * 1024,
                    Duration::from_secs(workers as u64),
                    workers,
                );
            }
        }
        assert_eq!(policy.workers(url, 8 * 1024 * 1024, 4), 1);
        assert!(policy.seconds(url, 8 * 1024 * 1024).unwrap() < 1.1);
        assert!(policy
            .seconds("https://other.example/model.grib2", 8 * 1024 * 1024)
            .is_none());
        assert_eq!(policy.workers(url, 4096, 8), 8);
        assert_eq!(policy.workers(url, 8 * 1024 * 1024, 1), 1);
        assert_eq!(policy.workers(url, 64 * 1024 * 1024, 4), 4);
    }

    #[derive(Clone, Default)]
    struct RefSample {
        count: usize,
        seconds_per_byte: f64,
    }
    #[derive(Default)]
    struct RefHistory {
        calls: usize,
        workers: HashMap<usize, RefSample>,
    }
    #[derive(Default)]
    struct RefPolicy {
        histories: Mutex<HashMap<(String, u8), RefHistory>>,
        decode: Mutex<Option<RefSample>>,
        latency: Mutex<HashMap<String, (usize, f64)>>,
    }

    impl RefPolicy {
        fn observe_latency(&self, url: &str, elapsed: Duration) {
            let Some(host) = slow_host_key(url) else {
                return;
            };
            let mut latency = self.latency.lock().unwrap();
            if !latency.contains_key(&host) && latency.len() >= 64 {
                latency.clear();
            }
            let value = latency.entry(host).or_default();
            value.1 = if value.0 == 0 {
                elapsed.as_secs_f64()
            } else {
                0.75 * value.1 + 0.25 * elapsed.as_secs_f64()
            };
            value.0 = value.0.saturating_add(1);
        }

        fn range_gap(&self, url: &str, ceiling: u64) -> u64 {
            let Some(host) = slow_host_key(url) else {
                return ceiling;
            };
            let latency = self
                .latency
                .lock()
                .unwrap()
                .get(&host)
                .filter(|value| value.0 >= 2)
                .map(|value| value.1);
            let histories = self.histories.lock().unwrap();
            let rate = histories
                .iter()
                .filter(|((source, _), _)| source == &host)
                .flat_map(|(_, history)| history.workers.values())
                .filter(|sample| sample.count >= 2)
                .map(|sample| sample.seconds_per_byte)
                .min_by(f64::total_cmp);
            match (latency, rate) {
                (Some(latency), Some(rate)) if rate > 0. => {
                    ((latency / rate) as u64).clamp(ceiling.min(16384), ceiling)
                }
                _ => ceiling,
            }
        }

        fn observe_decode(&self, bytes: u64, elapsed: Duration) {
            if bytes < 65536 || elapsed.is_zero() {
                return;
            }
            let mut decode = self.decode.lock().unwrap();
            let sample = decode.get_or_insert_with(RefSample::default);
            let rate = elapsed.as_secs_f64() / bytes as f64;
            sample.seconds_per_byte = if sample.count == 0 {
                rate
            } else {
                0.75 * sample.seconds_per_byte + 0.25 * rate
            };
            sample.count = sample.count.saturating_add(1);
        }

        fn decode_seconds(&self, bytes: u64) -> Option<f64> {
            self.decode
                .lock()
                .unwrap()
                .as_ref()
                .filter(|sample| sample.count >= 2)
                .map(|sample| sample.seconds_per_byte * bytes as f64)
        }

        fn observe(&self, url: &str, bytes: u64, elapsed: Duration, workers: usize) {
            if bytes < 65536 || elapsed.is_zero() || !(1..=8).contains(&workers) {
                return;
            }
            let Some(host) = slow_host_key(url) else {
                return;
            };
            let mut histories = self.histories.lock().unwrap();
            let key = (host, bucket(bytes));
            if !histories.contains_key(&key) && histories.len() >= 192 {
                histories.clear();
            }
            let sample = histories
                .entry(key)
                .or_default()
                .workers
                .entry(workers)
                .or_default();
            let rate = elapsed.as_secs_f64() / bytes as f64;
            sample.seconds_per_byte = if sample.count == 0 {
                rate
            } else {
                0.75 * sample.seconds_per_byte + 0.25 * rate
            };
            sample.count = sample.count.saturating_add(1);
        }

        fn seconds(&self, url: &str, bytes: u64) -> Option<f64> {
            let key = (slow_host_key(url)?, bucket(bytes));
            let histories = self.histories.lock().unwrap();
            histories
                .get(&key)?
                .workers
                .values()
                .filter(|sample| sample.count >= 2)
                .map(|sample| bytes as f64 * sample.seconds_per_byte)
                .min_by(f64::total_cmp)
        }

        fn workers(&self, url: &str, bytes: u64, ceiling: usize) -> usize {
            let ceiling = ceiling.clamp(1, 8);
            if bytes < 65536 {
                return ceiling;
            }
            let Some(host) = slow_host_key(url) else {
                return ceiling;
            };
            let mut histories = self.histories.lock().unwrap();
            if !histories.contains_key(&(host.clone(), bucket(bytes))) && histories.len() >= 192 {
                histories.clear();
            }
            let history = histories.entry((host, bucket(bytes))).or_default();
            history.calls = history.calls.wrapping_add(1);
            let candidates: Vec<_> = [ceiling, (ceiling / 2).max(1), 1].into_iter().collect();
            if history
                .workers
                .get(&ceiling)
                .is_none_or(|sample| sample.count < 2)
            {
                return ceiling;
            }
            let best = candidates
                .iter()
                .filter(|candidate| {
                    history
                        .workers
                        .get(candidate)
                        .is_some_and(|sample| sample.count >= 2)
                })
                .min_by(|a, b| {
                    history.workers[a]
                        .seconds_per_byte
                        .total_cmp(&history.workers[b].seconds_per_byte)
                })
                .copied()
                .unwrap_or(ceiling);
            if history.calls.is_multiple_of(16) {
                candidates[(history.calls / 16) % candidates.len()]
            } else {
                best
            }
        }
    }

    #[test]
    fn policy_and_host_keys_match_e898e956_bit_for_bit_across_urls_caps_and_evictions() {
        let long_ok = format!(
            "https://{}.{}.{}.{}.com/x",
            "a".repeat(60),
            "b".repeat(60),
            "c".repeat(60),
            "d".repeat(13)
        );
        let long_over = format!(
            "https://{}.{}.{}.{}.com/x",
            "a".repeat(60),
            "b".repeat(60),
            "c".repeat(60),
            "d".repeat(14)
        );
        assert_eq!(Url::parse(&long_ok).unwrap().host_str().unwrap().len(), 200);
        assert_eq!(
            Url::parse(&long_over).unwrap().host_str().unwrap().len(),
            201
        );
        let urls = [
            "https://noaa-hrrr-bdp-pds.s3.amazonaws.com/hrrr.20261120/conus/hrrr.t12z.wrfprsf18.grib2",
            "HTTPS://AWS.EXAMPLE:00443/path?x=@other#frag",
            "http://127.0.0.1:8080/chunk",
            "http://127.0.0.1:0/zero-port",
            "http://127.1/shorthand-ipv4",
            "http://[::1]:8080/ipv6",
            "https://bücher.example/unicode",
            "https://xn--bcher-kva.example/punycode",
            "https://xn--999999999999.com/bad-punycode",
            "https://user:pass@aws.example/auth",
            "https://aws.example:/empty-port",
            "https://aws.example:99999/bad-port",
            "https://aws.example\\backslash",
            "https://aws.example\\@evil.com/foo",
            " https://aws.example/leading-space ",
            "https://aws.ex\tample/tab-in-host",
            "ftp://files.example/data",
            "mailto:someone@example.com",
            "not a url",
            "",
            long_ok.as_str(),
            long_over.as_str(),
        ];
        for u in urls {
            let fast = with_host_key(u, str::to_owned);
            let reference = slow_host_key(u);
            assert_eq!(fast, reference, "URL mismatch on {u:?}");
        }

        let opt = Policy::default();
        let reference = RefPolicy::default();

        for i in 0..70 {
            let u = format!("https://host-{i}.example/model.grib2");
            for step in 1..=3 {
                let d = Duration::from_nanos(12_345_678 * step + i * 97);
                opt.observe_latency(&u, d);
                reference.observe_latency(&u, d);
            }
        }
        for i in 0..70 {
            let u = format!("https://host-{i}.example/model.grib2");
            for &sz in &[65535u64, 65536, 1024 * 1024, 32 * 1024 * 1024] {
                for &w in &[0usize, 1, 2, 4, 8, 9] {
                    for rep in 0..2 {
                        let dur = if rep == 0 && w == 0 {
                            Duration::ZERO
                        } else {
                            Duration::from_micros(400 + (i * 13) + (w as u64 * 50) + rep)
                        };
                        opt.observe(&u, sz, dur, w);
                        reference.observe(&u, sz, dur, w);
                    }
                }
                for call in 0..35 {
                    let ceil = call % 10;
                    assert_eq!(opt.workers(&u, sz, ceil), reference.workers(&u, sz, ceil));
                }
                assert_eq!(
                    opt.seconds(&u, sz).map(f64::to_bits),
                    reference.seconds(&u, sz).map(f64::to_bits)
                );
                for &gap_ceil in &[0u64, 8192, 16384, 2 * 1024 * 1024, u64::MAX] {
                    assert_eq!(
                        opt.range_gap(&u, gap_ceil),
                        reference.range_gap(&u, gap_ceil)
                    );
                }
            }
        }

        for &(bytes, nanos) in &[
            (65535u64, 1000u64),
            (65536, 0),
            (131072, 250_000),
            (524288, 900_000),
        ] {
            opt.observe_decode(bytes, Duration::from_nanos(nanos));
            reference.observe_decode(bytes, Duration::from_nanos(nanos));
            assert_eq!(
                opt.decode_seconds(bytes).map(f64::to_bits),
                reference.decode_seconds(bytes).map(f64::to_bits)
            );
        }
    }
}
