//! Pooled GRIB/index transfers with per-read timeouts, retries and cancellation.

use reqwest::{header, Client, Url};
use std::{future::Future, sync::OnceLock, time::Duration};
use time::{format_description::well_known::Rfc2822, OffsetDateTime};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObjectIdentity {
    pub etag: String,
    pub length: u64,
}

pub struct ModelResponse {
    pub bytes: Vec<u8>,
    pub identity: Option<ObjectIdentity>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Cancelled,
    Offline(String),
    Unavailable(u16),
    Http(u16),
    Budget,
    Invalid(String),
}

pub struct ModelClient {
    client: Result<Client, String>,
}

impl Default for ModelClient {
    fn default() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Self {
            client: Client::builder()
                .user_agent("sharpmod")
                .pool_max_idle_per_host(32)
                .redirect(reqwest::redirect::Policy::limited(30))
                .retry(reqwest::retry::never())
                .build()
                .map_err(|error| error.to_string()),
        }
    }
}

fn cancelled(cancel: &impl Fn() -> Result<bool, String>) -> Result<(), Error> {
    if cancel().map_err(Error::Invalid)? {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn next_wait_instant(deadline: tokio::time::Instant) -> (tokio::time::Instant, bool) {
    let next = tokio::time::Instant::now()
        .checked_add(Duration::from_millis(50))
        .map_or(deadline, |step| step.min(deadline));
    (next, next >= deadline)
}

fn poll_wait_timer(
    sleep: &mut std::pin::Pin<Box<tokio::time::Sleep>>,
    cx: &mut std::task::Context<'_>,
    deadline: tokio::time::Instant,
    deadline_armed: &mut bool,
    cancel: &impl Fn() -> Result<bool, String>,
) -> Result<(), Error> {
    while sleep.as_mut().poll(cx).is_ready() {
        cancelled(cancel)?;
        if *deadline_armed || tokio::time::Instant::now() >= deadline {
            return Err(Error::Offline("request timed out".into()));
        }
        let (next, armed) = next_wait_instant(deadline);
        *deadline_armed = armed;
        sleep.as_mut().reset(next);
    }
    Ok(())
}

async fn wait<T>(
    future: impl Future<Output = T>,
    timeout: Duration,
    cancel: &impl Fn() -> Result<bool, String>,
) -> Result<T, Error> {
    let deadline = tokio::time::Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| Error::Invalid("model timeout is out of range".into()))?;
    cancelled(cancel)?;
    tokio::pin!(future);
    let mut timer: Option<std::pin::Pin<Box<tokio::time::Sleep>>> = None;
    let mut deadline_armed = false;
    std::future::poll_fn(|cx| {
        if let Some(sleep) = timer.as_mut() {
            if let Err(error) = poll_wait_timer(sleep, cx, deadline, &mut deadline_armed, cancel) {
                return std::task::Poll::Ready(Err(error));
            }
        }
        if let std::task::Poll::Ready(output) = future.as_mut().poll(cx) {
            return std::task::Poll::Ready(Ok(output));
        }
        if timer.is_none() {
            let (next, armed) = next_wait_instant(deadline);
            deadline_armed = armed;
            let mut sleep = Box::pin(tokio::time::sleep_until(next));
            if let Err(error) =
                poll_wait_timer(&mut sleep, cx, deadline, &mut deadline_armed, cancel)
            {
                return std::task::Poll::Ready(Err(error));
            }
            timer = Some(sleep);
        }
        std::task::Poll::Pending
    })
    .await
}

fn write_u64_ascii(mut value: u64, out: &mut [u8]) -> usize {
    let mut digits = [0u8; 20];
    let mut pos = digits.len();
    loop {
        pos -= 1;
        digits[pos] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    let len = digits.len() - pos;
    out[..len].copy_from_slice(&digits[pos..]);
    len
}

fn range_header(start: u64, end: u64) -> header::HeaderValue {
    let mut buf = [0u8; 48];
    buf[..6].copy_from_slice(b"bytes=");
    let mut len = 6;
    len += write_u64_ascii(start, &mut buf[len..]);
    buf[len] = b'-';
    len += 1;
    len += write_u64_ascii(end, &mut buf[len..]);
    header::HeaderValue::from_bytes(&buf[..len]).expect("ASCII range header is valid")
}

fn retry_after(value: Option<&header::HeaderValue>) -> Option<Duration> {
    let value = value?.to_str().ok()?.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let moment = OffsetDateTime::parse(value, &Rfc2822).ok()?;
    Some(
        (moment - OffsetDateTime::now_utc())
            .try_into()
            .unwrap_or(Duration::ZERO),
    )
}

async fn backoff(
    mut delay: Duration,
    cancel: &impl Fn() -> Result<bool, String>,
) -> Result<(), Error> {
    while !delay.is_zero() {
        cancelled(cancel)?;
        let step = delay.min(Duration::from_millis(50));
        tokio::time::sleep(step).await;
        delay -= step;
    }
    cancelled(cancel)
}

impl ModelClient {
    pub async fn probe_sources(urls: Vec<String>) -> Vec<Option<(u64, f64)>> {
        let mut pending = urls.into_iter().enumerate();
        let mut tasks = tokio::task::JoinSet::new();
        let mut results = Vec::with_capacity(pending.len());
        results.resize(pending.len(), None);
        let Some(client) = mirror_client() else {
            return results;
        };
        // Preserve the four-request ceiling without per-call Python executors.
        loop {
            while tasks.len() < 4 {
                let Some((index, url)) = pending.next() else {
                    break;
                };
                let client = client.clone();
                tasks.spawn(async move {
                    let probe = probe_range(&client, &url).await;
                    (index, probe)
                });
            }
            let Some(joined) = tasks.join_next().await else {
                break;
            };
            if let Ok((index, probe)) = joined {
                results[index] = probe;
            }
        }
        results
    }

    pub fn shared() -> &'static Self {
        static CLIENT: OnceLock<ModelClient> = OnceLock::new();
        CLIENT.get_or_init(Self::default)
    }

    pub async fn fetch(
        &self,
        url: &str,
        timeout: f64,
        limit: usize,
        byte_range: Option<(u64, u64)>,
        cancel: impl Fn() -> Result<bool, String>,
    ) -> Result<Vec<u8>, Error> {
        self.fetch_attempts(url, timeout, limit, byte_range, None, 2, false, cancel)
            .await
            .map(|response| response.bytes)
    }

    pub async fn fetch_once(
        &self,
        url: &str,
        timeout: f64,
        limit: usize,
    ) -> Result<Vec<u8>, Error> {
        self.fetch_attempts(url, timeout, limit, None, None, 0, false, || Ok(false))
            .await
            .map(|response| response.bytes)
    }

    pub async fn identity(
        &self,
        url: &str,
        timeout: f64,
        cancel: impl Fn() -> Result<bool, String>,
    ) -> Result<Option<ObjectIdentity>, Error> {
        self.fetch_attempts(url, timeout, 1, Some((0, 0)), None, 2, true, cancel)
            .await
            .map(|response| response.identity)
    }

    pub async fn fetch_version(
        &self,
        url: &str,
        timeout: f64,
        limit: usize,
        range: Option<(u64, u64)>,
        identity: Option<&ObjectIdentity>,
        cancel: impl Fn() -> Result<bool, String>,
    ) -> Result<Vec<u8>, Error> {
        self.fetch_attempts(url, timeout, limit, range, identity, 2, false, cancel)
            .await
            .map(|response| response.bytes)
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_attempts(
        &self,
        raw_url: &str,
        timeout: f64,
        limit: usize,
        byte_range: Option<(u64, u64)>,
        identity: Option<&ObjectIdentity>,
        retries: u8,
        capture_identity: bool,
        cancel: impl Fn() -> Result<bool, String>,
    ) -> Result<ModelResponse, Error> {
        const MAX_PREALLOC_BYTES: u64 = 16 * 1024 * 1024;

        cancelled(&cancel)?;
        let parsed_url = Url::parse(raw_url).map_err(|error| Error::Invalid(error.to_string()))?;
        if !matches!(parsed_url.scheme(), "http" | "https") || parsed_url.host_str().is_none() {
            return Err(Error::Invalid("model URL must use HTTP or HTTPS".into()));
        }
        let timeout = Duration::try_from_secs_f64(timeout)
            .ok()
            .filter(|value| !value.is_zero())
            .ok_or_else(|| Error::Invalid("invalid model timeout".into()))?;
        if byte_range.is_some_and(|(start, end)| end < start) {
            return Err(Error::Invalid("invalid model byte range".into()));
        }
        let client = self
            .client
            .as_ref()
            .map_err(|error| Error::Offline(error.clone()))?;
        let range_value = byte_range.map(|(start, end)| range_header(start, end));
        let mut parsed_url = Some(parsed_url);
        let mut response = None;
        for attempt in 0..=retries {
            let attempt_started = std::time::Instant::now();
            let target_url = if attempt == retries {
                parsed_url.take().expect("URL present for final attempt")
            } else {
                parsed_url
                    .as_ref()
                    .expect("URL present for retryable attempt")
                    .clone()
            };
            let mut request = client.get(target_url).header(
                header::ACCEPT_ENCODING,
                header::HeaderValue::from_static("identity"),
            );
            if let Some(value) = &range_value {
                request = request.header(header::RANGE, value.clone());
            }
            if let Some(identity) = identity {
                request = request.header(header::IF_MATCH, &identity.etag);
            }
            let sent = wait(request.send(), timeout, &cancel).await;
            let reply = match sent {
                Ok(Ok(reply)) => reply,
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(Error::Invalid(message)) => return Err(Error::Invalid(message)),
                result => {
                    let message = match result {
                        Ok(Err(error)) => error.to_string(),
                        Err(Error::Offline(message)) => message,
                        _ => unreachable!("send returned only transport errors"),
                    };
                    if attempt == retries {
                        return Err(Error::Offline(message));
                    }
                    backoff(
                        if attempt == 0 {
                            Duration::ZERO
                        } else {
                            Duration::from_millis(600)
                        },
                        &cancel,
                    )
                    .await?;
                    continue;
                }
            };
            let status = reply.status().as_u16();
            if matches!(status, 403 | 404) {
                return Err(Error::Unavailable(status));
            }
            // NOMADS Akamai rate-limits bursts with an HTTP 302 HTML page lacking a Location header.
            let nomads_rate_limit =
                status == 302 && !reply.headers().contains_key(header::LOCATION);
            let retry = nomads_rate_limit
                || matches!(status, 429 | 500 | 502 | 503 | 504)
                || (status == 413 && reply.headers().contains_key(header::RETRY_AFTER));
            if retry {
                if retries == 0 {
                    return Err(Error::Http(if nomads_rate_limit { 429 } else { status }));
                }
                if attempt == retries {
                    let message = if nomads_rate_limit {
                        "provider rate limited the request (HTTP 302) after two retries".into()
                    } else {
                        format!("HTTP {status} after two retries")
                    };
                    return Err(Error::Offline(message));
                }
                let delay = retry_after(reply.headers().get(header::RETRY_AFTER)).unwrap_or(
                    if nomads_rate_limit {
                        Duration::from_millis(if attempt == 0 { 1500 } else { 3000 })
                    } else if attempt == 0 {
                        Duration::ZERO
                    } else {
                        Duration::from_millis(600)
                    },
                );
                drop(reply);
                backoff(delay, &cancel).await?;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(Error::Http(status));
            }
            response = Some((reply, attempt_started.elapsed()));
            break;
        }
        let (mut response, latency) = response.expect("an attempt returned a response or error");
        let content_length = response.content_length();
        let mut object_length = content_length;
        let expected_length = if let Some((start, end)) = byte_range {
            let range = response
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("bytes "))
                .and_then(|value| value.split_once('/'))
                .and_then(|(span, total)| {
                    let (first, last) = span.split_once('-')?;
                    Some((
                        first.parse::<u64>().ok()?,
                        last.parse::<u64>().ok()?,
                        total.parse::<u64>().ok()?,
                    ))
                });
            let Some((first, last, total)) = range.filter(|&(first, last, total)| {
                response.status() == 206
                    && total > start
                    && first == start
                    && last == end.min(total - 1)
                    && first <= last
            }) else {
                return Err(Error::Invalid(
                    "model response does not match the requested byte range".into(),
                ));
            };
            object_length = Some(total);
            Some(last - first + 1)
        } else {
            None
        };
        if content_length.is_some_and(|length| length > limit as u64)
            || expected_length.is_some_and(|length| length > limit as u64)
        {
            return Err(Error::Budget);
        }
        let raw_identity = response
            .headers()
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok())
            .filter(|value| value.starts_with('"') && value.ends_with('"'))
            .zip(object_length);
        if let Some(expected) = identity {
            if raw_identity != Some((expected.etag.as_str(), expected.length)) {
                return Err(Error::Invalid(
                    "model source changed during field acquisition".into(),
                ));
            }
        }
        let actual_identity = if capture_identity {
            raw_identity.map(|(etag, length)| ObjectIdentity {
                etag: etag.to_string(),
                length,
            })
        } else {
            None
        };
        let capacity_hint = content_length.or(expected_length).map_or(0, |len| {
            len.min(limit as u64).min(MAX_PREALLOC_BYTES) as usize
        });
        let mut output = Vec::new();
        loop {
            let chunk = wait(response.chunk(), timeout, &cancel)
                .await?
                .map_err(|error| Error::Offline(format!("while reading: {error}")))?;
            let Some(chunk) = chunk else { break };
            if chunk.is_empty() {
                continue;
            }
            if chunk.len() > limit - output.len() {
                return Err(Error::Budget);
            }
            if output.is_empty() {
                if capacity_hint <= chunk.len() {
                    output = Vec::from(chunk);
                    continue;
                }
                output.reserve_exact(capacity_hint);
            }
            output.extend_from_slice(&chunk);
        }
        cancelled(&cancel)?;
        if expected_length.is_some_and(|length| output.len() as u64 != length) {
            return Err(Error::Invalid(
                "model response contains an incomplete byte range".into(),
            ));
        }
        crate::transfer_policy::shared().observe_latency(raw_url, latency);
        Ok(ModelResponse {
            bytes: output,
            identity: actual_identity,
        })
    }
}

fn mirror_client() -> Option<Client> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    // The selected source still downloads through fresh transfer sessions.
    // Keeping probe connections between races under-measures those sources'
    // actual setup cost and can select a slower complete download.
    Client::builder()
        .user_agent("sharpmod")
        .redirect(reqwest::redirect::Policy::limited(30))
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_millis(2500))
        .read_timeout(Duration::from_secs(6))
        .build()
        .ok()
}

async fn probe_range(client: &Client, url: &str) -> Option<(u64, f64)> {
    let started = std::time::Instant::now();
    let mut response = client
        .get(url)
        .header(header::RANGE, "bytes=0-65535")
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .ok()?;
    if response.status() != 206 {
        return None;
    }
    let total = response
        .headers()
        .get(header::CONTENT_RANGE)?
        .to_str()
        .ok()?
        .rsplit('/')
        .next()?
        .trim()
        .parse()
        .ok()?;
    let chunked = response
        .headers()
        .get(header::TRANSFER_ENCODING)
        .is_some_and(|value| {
            value
                .to_str()
                .is_ok_and(|value| value.eq_ignore_ascii_case("chunked"))
        });
    let mut read = 0;
    while read < 65536 {
        let Some(chunk) = response.chunk().await.ok()? else {
            break;
        };
        read += chunk.len();
        if chunked {
            break;
        }
    }
    Some((total, started.elapsed().as_secs_f64()))
}

#[cfg(test)]
mod tests;
