//! Enforce response budgets while streaming, including responses without a length.

use std::time::Duration;
use time::{format_description::well_known::Rfc2822, OffsetDateTime};

pub(crate) fn retry_after(value: Option<&reqwest::header::HeaderValue>) -> Option<Duration> {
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

pub(crate) fn parse_remote_timeout(raw: Option<&str>, default: Duration) -> Duration {
    raw.and_then(|v| v.parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .and_then(|v| Duration::try_from_secs_f64(v).ok())
        .filter(|d| !d.is_zero())
        .unwrap_or(default)
}

pub(crate) fn remote_timeout(default: Duration) -> Duration {
    let raw = std::env::var("SHARPMOD_REMOTE_TIMEOUT").ok();
    parse_remote_timeout(raw.as_deref(), default)
}

pub(crate) enum BodyError {
    TooLarge,
    Read(reqwest::Error),
}

impl std::fmt::Display for BodyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("response exceeded its byte budget"),
            Self::Read(error) => error.fmt(f),
        }
    }
}

pub(crate) async fn body(response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    read_body(response, limit)
        .await
        .map_err(|error| error.to_string())
}

pub(crate) async fn read_body(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, BodyError> {
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(BodyError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(BodyError::Read)? {
        if chunk.len() > limit - body.len() {
            return Err(BodyError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_remote_timeout_handles_overflow_and_invalid_values() {
        let default = Duration::from_secs(30);
        for bad in [
            None,
            Some(""),
            Some("0"),
            Some("-5"),
            Some("NaN"),
            Some("inf"),
            Some("1e20"),
            Some("1e-12"),
        ] {
            assert_eq!(parse_remote_timeout(bad, default), default, "raw={bad:?}");
        }
        assert_eq!(
            parse_remote_timeout(Some("12.5"), default),
            Duration::from_secs_f64(12.5)
        );
    }
}
