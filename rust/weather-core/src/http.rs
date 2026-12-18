//! Enforce response budgets while streaming, including responses without a length.

use std::time::Duration;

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

pub(crate) async fn body(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err("response exceeded its byte budget".into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if chunk.len() > limit - body.len() {
            return Err("response exceeded its byte budget".into());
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
