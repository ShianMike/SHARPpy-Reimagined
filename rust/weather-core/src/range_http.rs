//! Streaming range transport; callers own retries, identity checks and persistence.

use reqwest::{header, Client};
use std::{collections::HashMap, future::Future, time::Duration};

pub struct RangeClient {
    client: Client,
}

pub struct RangeResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    response: reqwest::Response,
}

impl RangeClient {
    pub fn new(connect_seconds: f64, read_seconds: f64) -> Result<Self, String> {
        let connect = Duration::try_from_secs_f64(connect_seconds)
            .ok()
            .filter(|timeout| !timeout.is_zero())
            .ok_or_else(|| "invalid connection timeout".to_string())?;
        let read = Duration::try_from_secs_f64(read_seconds)
            .ok()
            .filter(|timeout| !timeout.is_zero())
            .ok_or_else(|| "invalid read timeout".to_string())?;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder()
            .user_agent("sharpmod")
            .pool_max_idle_per_host(32)
            .connect_timeout(connect)
            .read_timeout(read)
            .redirect(reqwest::redirect::Policy::limited(30))
            .retry(reqwest::retry::never())
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self { client })
    }

    pub async fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        cancel: impl Fn() -> bool,
    ) -> Result<RangeResponse, String> {
        const EXTRACTED_HEADERS: [(header::HeaderName, &str); 5] = [
            (header::CONTENT_RANGE, "content-range"),
            (header::CONTENT_LENGTH, "content-length"),
            (header::ETAG, "etag"),
            (header::LAST_MODIFIED, "last-modified"),
            (header::RETRY_AFTER, "retry-after"),
        ];

        if cancel() {
            return Err("__cancelled__".into());
        }
        let mut request = self.client.get(url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let mut request = request.build().map_err(|error| error.to_string())?;
        request.headers_mut().insert(
            header::ACCEPT_ENCODING,
            header::HeaderValue::from_static("identity"),
        );
        let response = cancellable(self.client.execute(request), &cancel).await?;
        let raw_headers = response.headers();
        let mut matched = [("", ""); 5];
        let mut count = 0;
        for (key, name) in EXTRACTED_HEADERS {
            if let Some(value) = raw_headers.get(key).and_then(|value| value.to_str().ok()) {
                matched[count] = (name, value);
                count += 1;
            }
        }
        let mut headers = HashMap::with_capacity(count);
        for &(name, value) in &matched[..count] {
            headers.insert(name.to_owned(), value.to_owned());
        }
        Ok(RangeResponse {
            status: response.status().as_u16(),
            headers,
            response,
        })
    }
}

impl RangeResponse {
    pub async fn chunk(&mut self, cancel: impl Fn() -> bool) -> Result<Option<Vec<u8>>, String> {
        let chunk = cancellable(self.response.chunk(), &cancel).await?;
        Ok(chunk.map(Vec::from))
    }
}

fn poll_cancel_timer(
    sleep: &mut std::pin::Pin<Box<tokio::time::Sleep>>,
    cx: &mut std::task::Context<'_>,
    cancel: &impl Fn() -> bool,
) -> Result<bool, String> {
    while sleep.as_mut().poll(cx).is_ready() {
        if cancel() {
            return Err("__cancelled__".into());
        }
        let Some(next) = tokio::time::Instant::now().checked_add(Duration::from_millis(50)) else {
            return Ok(false);
        };
        sleep.as_mut().reset(next);
    }
    Ok(true)
}

async fn cancellable<T>(
    future: impl Future<Output = Result<T, reqwest::Error>>,
    cancel: &impl Fn() -> bool,
) -> Result<T, String> {
    if cancel() {
        return Err("__cancelled__".into());
    }
    tokio::pin!(future);
    let mut timer: Option<std::pin::Pin<Box<tokio::time::Sleep>>> = None;
    std::future::poll_fn(|cx| {
        if let Some(mut sleep) = timer.take() {
            match poll_cancel_timer(&mut sleep, cx, cancel) {
                Ok(true) => timer = Some(sleep),
                Ok(false) => {}
                Err(error) => return std::task::Poll::Ready(Err(error)),
            }
        }
        if let std::task::Poll::Ready(result) = future.as_mut().poll(cx) {
            return std::task::Poll::Ready(if cancel() {
                Err("__cancelled__".into())
            } else {
                result.map_err(|error| error.to_string())
            });
        }
        if timer.is_none() {
            if let Some(first) = tokio::time::Instant::now().checked_add(Duration::from_millis(50))
            {
                let mut sleep = Box::pin(tokio::time::sleep_until(first));
                match poll_cancel_timer(&mut sleep, cx, cancel) {
                    Ok(true) => timer = Some(sleep),
                    Ok(false) => cx.waker().wake_by_ref(),
                    Err(error) => return std::task::Poll::Ready(Err(error)),
                }
            } else if cancel() {
                return std::task::Poll::Ready(Err("__cancelled__".into()));
            } else {
                cx.waker().wake_by_ref();
            }
        }
        std::task::Poll::Pending
    })
    .await
}

#[cfg(test)]
mod tests;
