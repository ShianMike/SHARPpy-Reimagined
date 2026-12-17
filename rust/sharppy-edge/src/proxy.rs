use std::{borrow::Cow, io::Write};

use crate::policy::{self, MAX_RPC_BYTES, ReadRequest};
use futures_util::TryStreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use worker::{
    Cache, Context, Env, Fetch, Headers, Method, Request, RequestInit, RequestRedirect, Response,
    Result, Url, js_sys::Uint8Array,
};

const CACHE_HEADER: &str = "X-Sharppy-Edge-Cache";
const ROUTE_HEADER: &str = "X-Sharppy-Edge-Route";
const CACHE_KEY_INFIX: &str = concat!("/__edge/cache/", env!("CARGO_PKG_VERSION"), "/");
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'static str,
    message: &'a str,
    retryable: bool,
}

pub fn error(http: u16, message: &str, not_forwarded: bool) -> Result<Response> {
    let mut response = Response::from_json(&ErrorBody {
        code: "BRIDGE_UNAVAILABLE",
        message,
        retryable: http >= 500 && not_forwarded,
    })?
    .with_status(http);
    let headers = response.headers_mut();
    headers.set("Cache-Control", "no-store")?;
    if not_forwarded {
        headers.set(ROUTE_HEADER, "not-forwarded")?;
    }
    if http == 429 {
        headers.set("Retry-After", "60")?;
    }
    Ok(response)
}

pub fn public_headers(mut response: Response) -> Result<Response> {
    response
        .headers_mut()
        .set("Access-Control-Allow-Origin", "*")?;
    response
        .headers_mut()
        .set("X-Content-Type-Options", "nosniff")?;
    Ok(response)
}

pub async fn limit(req: &Request, env: &Env, binding: &str) -> Result<Option<Response>> {
    // Cloudflare supplies this header. Unknown callers share a single bucket.
    let visitor = req
        .headers()
        .get("CF-Connecting-IP")?
        .unwrap_or_else(|| "unknown".into());
    let limiter = match env.rate_limiter(binding) {
        Ok(limiter) => limiter,
        Err(_) => {
            return Ok(Some(error(
                503,
                "Edge rate limiting is unavailable.",
                true,
            )?));
        }
    };
    Ok(match limiter.limit(visitor).await {
        Ok(outcome) if outcome.success => None,
        Ok(_) => Some(error(
            429,
            "Too many edge requests. Try again in a minute.",
            true,
        )?),
        Err(_) => Some(error(503, "Edge rate limiting is unavailable.", true)?),
    })
}

fn origin(env: &Env) -> Option<Url> {
    policy::origin_url(&env.var("OVH_ORIGIN").ok()?.to_string())
}

fn anonymous(req: &Request) -> bool {
    ![
        "Cookie",
        "Authorization",
        "Range",
        "If-None-Match",
        "If-Modified-Since",
    ]
    .iter()
    .any(|name| req.headers().has(name).unwrap_or(true))
}

async fn rpc_body(req: &mut Request) -> Result<Option<Vec<u8>>> {
    let declared = req
        .headers()
        .get("Content-Length")?
        .and_then(|size| size.parse::<usize>().ok());
    if declared.is_some_and(|size| size > MAX_RPC_BYTES) {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(declared.unwrap_or(0));
    let mut stream = req.stream()?;
    while let Some(chunk) = stream.try_next().await? {
        if chunk.len() > MAX_RPC_BYTES - bytes.len() {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

pub async fn backend(mut req: Request, env: &Env, ctx: &Context, url: Url) -> Result<Response> {
    if url.query().is_some() {
        return error(400, "Edge RPC requests do not take query parameters.", true);
    }
    if req
        .headers()
        .get("Origin")?
        .is_some_and(|value| value != ascii_origin(&url).as_ref())
    {
        return error(403, "Edge RPC requests must use the app origin.", true);
    }
    if !req.headers().get("Content-Type")?.is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
    }) {
        return error(415, "Send a JSON request envelope.", true);
    }
    if let Some(response) = limit(&req, env, "API_LIMIT").await? {
        return Ok(response);
    }
    let Some(mut origin) = origin(env) else {
        return error(503, "The edge origin is unavailable.", true);
    };
    let local = origin.scheme() == "http"
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !local && !same_http_origin(&origin, &url) {
        return error(
            404,
            "Edge RPC routing is unavailable on this hostname.",
            true,
        );
    }
    let Some(body) = rpc_body(&mut req).await? else {
        return error(413, "The edge request envelope is too large.", true);
    };
    let Ok(read) = serde_json::from_slice::<ReadRequest<'_>>(&body) else {
        return error(400, "Invalid edge request envelope.", true);
    };
    let Some(ttl) = policy::read_ttl(&read.method) else {
        return error(404, "This RPC is outside the edge read routes.", true);
    };
    origin.set_path("/__backend");
    let candidate = anonymous(&req).then(|| CacheCandidate {
        key: rpc_cache_key(&url, &origin, &read),
        ttl,
        kind: CacheKind::Rpc,
    });
    forward(&req, ctx, origin, Some(&body), candidate).await
}

pub async fn public_file(req: Request, env: &Env, ctx: &Context, url: Url) -> Result<Response> {
    let name = url
        .path()
        .strip_prefix("/__edge/public/")
        .unwrap_or_else(|| url.path().trim_start_matches('/'));
    let Some(name) = policy::public_file(name) else {
        return error(404, "Unknown public edge resource.", true);
    };
    if let Some(response) = limit(&req, env, "READ_LIMIT").await? {
        return public_headers(response);
    }
    let Some(mut origin) = origin(env) else {
        return public_headers(error(503, "The edge origin is unavailable.", true)?);
    };
    origin.set_path(&format!("/{name}"));
    origin.set_query(url.query());
    // Query versions are passed through. A random query is never a cache fill.
    let versioned = url.query().is_none_or(|query| {
        query.strip_prefix("v=").is_some_and(|value| {
            !value.is_empty()
                && value.len() <= 12
                && value.bytes().all(|byte| byte.is_ascii_digit())
        })
    });
    let candidate =
        (req.method() == Method::Get && anonymous(&req) && versioned).then(|| CacheCandidate {
            key: cache_key(&url, &origin, b""),
            ttl: 86_400,
            kind: CacheKind::PublicFile,
        });
    public_headers(forward(&req, ctx, origin, None, candidate).await?)
}

enum CacheKind {
    PublicFile,
    Rpc,
}

struct CacheCandidate {
    key: String,
    ttl: u32,
    kind: CacheKind,
}

impl CacheCandidate {
    fn response_ttl(&self, response: &Response) -> Result<Option<u32>> {
        let headers = response.headers();
        let content_type = headers.get("Content-Type")?.unwrap_or_default();
        let media = content_type.split(';').next().unwrap_or_default().trim();
        let matches = match self.kind {
            CacheKind::PublicFile => media.starts_with("image/"),
            CacheKind::Rpc => matches!(media, "application/json" | "application/octet-stream"),
        };
        if !matches {
            return Ok(None);
        }
        let length = headers
            .get("Content-Length")?
            .and_then(|raw| raw.parse().ok());
        let control = headers.get("Cache-Control")?.unwrap_or_default();
        let vary = headers.get("Vary")?.unwrap_or_default();
        let age = headers
            .get("Age")?
            .and_then(|raw| raw.parse::<u32>().ok())
            .unwrap_or(0);
        Ok(policy::cacheable_response(
            response.status_code(),
            headers.has("Set-Cookie")?,
            &vary,
            &control,
            length,
            self.ttl,
        )
        .map(|ttl| ttl.saturating_sub(age))
        .filter(|ttl| *ttl > 0))
    }
}

struct HashWriter(Sha256);

impl Write for HashWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn ascii_origin(url: &Url) -> Cow<'_, str> {
    if matches!(url.scheme(), "http" | "https" | "ws" | "wss" | "ftp")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
    {
        let raw = url.as_str();
        let authority_start = url.scheme().len() + 3;
        let end = raw[authority_start..]
            .find(['/', '?', '#'])
            .map_or(raw.len(), |offset| authority_start + offset);
        Cow::Borrowed(&raw[..end])
    } else {
        Cow::Owned(url.origin().ascii_serialization())
    }
}

fn same_http_origin(origin: &Url, url: &Url) -> bool {
    if matches!(origin.scheme(), "http" | "https") && matches!(url.scheme(), "http" | "https") {
        origin.scheme() == url.scheme()
            && origin.host() == url.host()
            && origin.port_or_known_default() == url.port_or_known_default()
    } else if matches!(origin.scheme(), "http" | "https" | "blob")
        && matches!(url.scheme(), "http" | "https" | "blob")
    {
        origin.origin() == url.origin()
    } else {
        false
    }
}

fn format_cache_key(worker: &Url, digest: &[u8; 32]) -> String {
    let worker_origin = ascii_origin(worker);
    let mut hex = [0u8; 64];
    for (index, &byte) in digest.iter().enumerate() {
        hex[index * 2] = HEX_LOWER[(byte >> 4) as usize];
        hex[index * 2 + 1] = HEX_LOWER[(byte & 0x0f) as usize];
    }
    let hex_str = std::str::from_utf8(&hex).expect("hex digits are ASCII");
    let mut key = String::with_capacity(worker_origin.len() + CACHE_KEY_INFIX.len() + 64);
    key.push_str(&worker_origin);
    key.push_str(CACHE_KEY_INFIX);
    key.push_str(hex_str);
    key
}

fn cache_key(worker: &Url, origin: &Url, body: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(origin.as_str());
    hash.update(b"\0");
    hash.update(body);
    let digest: [u8; 32] = hash.finalize().into();
    format_cache_key(worker, &digest)
}

fn rpc_cache_key(worker: &Url, origin: &Url, read: &ReadRequest<'_>) -> String {
    let mut writer = HashWriter(Sha256::new());
    writer.0.update(origin.as_str());
    writer.0.update(b"\0");
    serde_json::to_writer(&mut writer, read).expect("the request serializes");
    let digest: [u8; 32] = writer.0.finalize().into();
    format_cache_key(worker, &digest)
}

fn forwarded_headers(req: &Request, origin: &Url, send_credentials: bool) -> Result<Headers> {
    let headers = Headers::new();
    for name in [
        "Accept",
        "Content-Type",
        "Range",
        "If-None-Match",
        "If-Modified-Since",
    ] {
        if let Some(value) = req.headers().get(name)? {
            headers.set(name, &value)?;
        }
    }
    if send_credentials {
        for name in ["Authorization", "Cookie"] {
            if let Some(value) = req.headers().get(name)? {
                headers.set(name, &value)?;
            }
        }
        if req.headers().has("Origin")? {
            headers.set("Origin", &ascii_origin(origin))?;
        }
    }
    Ok(headers)
}

fn tagged(response: Response, cache_status: &str) -> Result<Response> {
    let headers = Headers::new();
    for (name, value) in response.headers().entries() {
        if !name.eq_ignore_ascii_case("Set-Cookie") {
            headers.append(&name, &value)?;
        }
    }
    for value in response.headers().get_all("Set-Cookie")? {
        headers.append("Set-Cookie", &value)?;
    }
    headers.set(CACHE_HEADER, cache_status)?;
    headers.set(ROUTE_HEADER, "routed")?;
    Ok(response.with_headers(headers))
}

fn apply_stored_cache_headers<E>(
    ttl: u32,
    mut delete: impl FnMut(&str) -> std::result::Result<(), E>,
    mut set: impl FnMut(&str, &str) -> std::result::Result<(), E>,
) -> std::result::Result<(), E> {
    delete("Age")?;
    set("Cache-Control", &format!("public, max-age={ttl}"))
}

async fn forward(
    req: &Request,
    ctx: &Context,
    origin: Url,
    body: Option<&[u8]>,
    candidate: Option<CacheCandidate>,
) -> Result<Response> {
    if let Some(candidate) = &candidate
        && let Ok(Some(response)) = Cache::default().get(candidate.key.clone(), false).await
    {
        return tagged(response, "HIT");
    }
    let mut init = RequestInit::new();
    init.with_method(req.method())
        .with_headers(forwarded_headers(req, &origin, body.is_some())?)
        .with_redirect(RequestRedirect::Manual);
    if let Some(body) = body {
        init.with_body(Some(Uint8Array::from(body).into()));
    }
    let request = Request::new_with_init(origin.as_str(), &init)?;
    let Ok(mut response) = Fetch::Request(request).send().await else {
        // The origin may already have accepted a job, so do not signal a safe retry.
        return error(502, "The OVH origin could not return a response.", false);
    };
    if let Some(candidate) = candidate
        && let Some(ttl) = candidate.response_ttl(&response).ok().flatten()
        && let Ok(clone) = response.cloned()
        && let Ok(mut stored) = tagged(clone, "HIT")
        && {
            let headers = stored.headers_mut();
            apply_stored_cache_headers(ttl, |k| headers.delete(k), |k, v| headers.set(k, v)).is_ok()
        }
    {
        ctx.wait_until(async move {
            if Cache::default().put(candidate.key, stored).await.is_err() {
                worker::console_warn!("SHARPpy edge cache could not store a public response.");
            }
        });
        return tagged(response, "MISS");
    }
    tagged(response, "BYPASS")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ref_cache_key(worker: &Url, origin: &Url, body: &[u8]) -> String {
        let mut hash = Sha256::new();
        hash.update(origin.as_str());
        hash.update(b"\0");
        hash.update(body);
        format!(
            "{}/__edge/cache/{}/{:x}",
            worker.origin().ascii_serialization(),
            env!("CARGO_PKG_VERSION"),
            hash.finalize()
        )
    }

    #[test]
    fn origin_helpers_cache_keys_and_error_json_match_e898e956_reference() {
        let urls = [
            "https://app.sharppyre.online/__edge/backend",
            "https://app.sharppyre.online:/__edge/backend",
            "https://app.sharppyre.online:443/__edge/backend?x=1#frag",
            "https://app.sharppyre.online:8443/__edge/public/favicon.svg?v=12",
            "https://app.sharppyre.online./__edge/backend",
            "https://münchen.sharppyre.online/__edge/backend",
            "http://127.0.0.1:4198/__edge/backend",
            "http://127.0.0.1:80/__edge/backend",
            "http://127.0.0.1:0/__edge/backend",
            "http://[::1]:8080/__edge/backend",
            "http://[::1]:80/__edge/backend",
            "https://user:secret@app.sharppyre.online/__edge/backend",
            "https://:secret@app.sharppyre.online/__edge/backend",
            "https://user@app.sharppyre.online:9443/path",
            "ws://app.sharppyre.online:8080/ws",
            "wss://app.sharppyre.online/ws",
            "ftp://ftp.sharppyre.online/pub",
            "file:///etc/hosts",
            "blob:https://app.sharppyre.online/550e8400-e29b-41d4-a716-446655440000",
            "data:text/plain;base64,SGVsbG8=",
            "custom:opaque/path",
        ];
        let parsed: Vec<Url> = urls
            .into_iter()
            .map(|raw| Url::parse(raw).unwrap())
            .collect();
        for url in &parsed {
            assert_eq!(
                ascii_origin(url).as_ref(),
                url.origin().ascii_serialization(),
                "ascii_origin mismatch for {url}"
            );
        }

        let valid_origins = [
            policy::origin_url("https://app.sharppyre.online").unwrap(),
            policy::origin_url("https://app.sharppyre.online:8443").unwrap(),
            policy::origin_url("http://127.0.0.1:4198").unwrap(),
            policy::origin_url("http://[::1]:4198").unwrap(),
        ];
        for base in valid_origins.iter().chain(
            parsed
                .iter()
                .filter(|url| matches!(url.scheme(), "http" | "https" | "blob")),
        ) {
            for url in &parsed {
                assert_eq!(
                    same_http_origin(base, url),
                    base.origin() == url.origin(),
                    "same_http_origin mismatch for base={base} url={url}"
                );
            }
        }

        let mut backend_origin = valid_origins[0].clone();
        backend_origin.set_path("/__backend");
        let rpc_bodies: [&[u8]; 5] = [
            br#"{"id":1,"method":"get_weather_field","params":{"z":1,"a":-0.0,"b":0.0}}"#,
            r#"{"params":{"dup":1,"dup":2,"unicode":"🌩️"},"method":"get_radar\u005fframe","id":0}"#
                .as_bytes(),
            br#"{"id":18446744073709551615,"method":"get_model_catalog","params":{}}"#,
            br#"{"id":7,"method":"get_field_contours","params":{"levels":[500,850,925],"quote":"a\"b\\c"}}"#,
            br#"{"id":2,"method":"get_radar_tilts","params":{"site":"KTLX","tilt":0.5}}"#,
        ];
        for worker in &parsed {
            assert_eq!(
                cache_key(worker, &backend_origin, b""),
                ref_cache_key(worker, &backend_origin, b"")
            );
            for raw in rpc_bodies {
                let read: ReadRequest<'_> = serde_json::from_slice(raw).unwrap();
                let canonical = serde_json::to_vec(&read).unwrap();
                assert_eq!(
                    rpc_cache_key(worker, &backend_origin, &read),
                    ref_cache_key(worker, &backend_origin, &canonical)
                );
            }
        }

        let neg_zero: ReadRequest<'_> =
            serde_json::from_slice(br#"{"id":1,"method":"get_weather_field","params":{"v":-0.0}}"#)
                .unwrap();
        let pos_zero: ReadRequest<'_> =
            serde_json::from_slice(br#"{"id":1,"method":"get_weather_field","params":{"v":0.0}}"#)
                .unwrap();
        assert_ne!(
            rpc_cache_key(&parsed[0], &backend_origin, &neg_zero),
            rpc_cache_key(&parsed[0], &backend_origin, &pos_zero)
        );

        for (http, msg, not_fwd) in [
            (400, "Invalid edge request envelope.", true),
            (502, "The OVH origin could not return a response.", false),
            (503, "Quote \" and unicode 🌩️", true),
        ] {
            let opt_json = serde_json::to_string(&ErrorBody {
                code: "BRIDGE_UNAVAILABLE",
                message: msg,
                retryable: http >= 500 && not_fwd,
            })
            .unwrap();
            let ref_json = serde_json::to_string(&json!({
                "code": "BRIDGE_UNAVAILABLE",
                "message": msg,
                "retryable": http >= 500 && not_fwd,
            }))
            .unwrap();
            assert_eq!(opt_json, ref_json);
        }

        let headers = std::cell::RefCell::new(std::collections::BTreeMap::from([
            ("Age".to_string(), "35".to_string()),
            (
                "Cache-Control".to_string(),
                "public, max-age=60".to_string(),
            ),
        ]));
        apply_stored_cache_headers(
            25,
            |k| -> std::result::Result<(), ()> {
                headers.borrow_mut().remove(k);
                Ok(())
            },
            |k, v| -> std::result::Result<(), ()> {
                headers.borrow_mut().insert(k.to_string(), v.to_string());
                Ok(())
            },
        )
        .unwrap();
        let headers = headers.into_inner();
        assert!(!headers.contains_key("Age"));
        assert_eq!(
            headers.get("Cache-Control").map(String::as_str),
            Some("public, max-age=25")
        );
    }
}
