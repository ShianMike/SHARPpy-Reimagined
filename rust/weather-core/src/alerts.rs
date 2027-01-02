//! Current NWS warning/watch polygons; history remains in the session cache.

mod detail;
mod parse;
pub use detail::{AlertDetail, INVALID_ALERT_ID};
pub use parse::geometry::MAX_ALERT_POINTS;
pub use parse::{Alert, Snapshot};

use crate::bridge_cache::{decompress_gzip_bounded, BridgeCacheError};
use reqwest::{header, Client, Url};
use serde_json::Value;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use time::OffsetDateTime;

const BASE: &str =
    "https://mapservices.weather.noaa.gov/eventdriven/rest/services/WWA/watch_warn_adv/MapServer";
const CAP: &str = "https://api.weather.gov/alerts/active";
const MAX_BYTES: usize = 12 * 1024 * 1024;
// A nationwide zone layer alone reached 13 MiB at 556k vertices. Allow
// six-decimal coordinate pairs plus properties up to the snapshot point cap.
pub const MAX_ALERT_BYTES: usize = 32 * 1024 * 1024;
pub const HISTORY_UNAVAILABLE: &str =
    "Warning and watch history is available only for snapshots cached during this session";

pub struct AlertsClient {
    client: Result<Client, String>,
    colours: [Mutex<Option<Arc<parse::Colours>>>; 2],
    #[cfg(test)]
    responses: Option<std::collections::HashMap<String, Vec<u8>>>,
}

impl Default for AlertsClient {
    fn default() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Self {
            client: Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(45))
                .user_agent("SHARPpy-Reimagined (https://github.com/ShianMike/SHARPpy-Reimagined)")
                .build()
                .map_err(|error| error.to_string()),
            colours: std::array::from_fn(|_| Mutex::new(None)),
            #[cfg(test)]
            responses: None,
        }
    }
}

impl AlertsClient {
    pub async fn fetch(
        &self,
        valid_time: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<Snapshot, String> {
        if valid_time <= now - time::Duration::minutes(1)
            || valid_time > now + time::Duration::seconds(5)
        {
            return Err(HISTORY_UNAVAILABLE.into());
        }
        let ((storm_colours, zone_colours), (storms, zones)) = tokio::try_join!(
            async { tokio::try_join!(self.colours(0), self.colours(1)) },
            async { tokio::try_join!(self.collection(0), self.collection(1)) }
        )?;
        let snapshot = parse::snapshot_bytes(
            valid_time,
            now,
            &storms,
            &zones,
            &storm_colours,
            &zone_colours,
        )?;
        if snapshot.1 {
            parse::confirm_empty_bytes(
                &self
                    .bytes(Url::parse(CAP).expect("static CAP URL"), MAX_BYTES)
                    .await?,
                now,
            )?;
        }
        Ok(snapshot.0)
    }

    async fn colours(&self, layer: usize) -> Result<Arc<parse::Colours>, String> {
        if let Some(colours) = self.colours[layer]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Ok(colours);
        }
        let mut url = Url::parse(&format!("{BASE}/{layer}")).expect("static NWS URL");
        url.query_pairs_mut().append_pair("f", "json");
        let colours = Arc::new(parse::colours(self.json(url).await?, layer)?);
        *self.colours[layer]
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(colours.clone());
        Ok(colours)
    }

    async fn collection(&self, layer: usize) -> Result<Vec<u8>, String> {
        let mut url = Url::parse(&format!("{BASE}/{layer}/query")).expect("static NWS URL");
        url.query_pairs_mut().extend_pairs([
            ("f", "geojson"),
            ("where", "sig IN ('W','A')"),
            ("outFields", "*"),
            ("outSR", "4326"),
            ("geometryPrecision", "6"),
            ("resultRecordCount", "4000"),
        ]);
        if layer == 1 {
            url.query_pairs_mut()
                .append_pair("maxAllowableOffset", "0.001");
        }
        self.bytes(url, MAX_ALERT_BYTES).await
    }

    async fn bytes(&self, url: Url, limit: usize) -> Result<Vec<u8>, String> {
        #[cfg(test)]
        if let Some(ref map) = self.responses {
            return map
                .get(url.as_str())
                .cloned()
                .ok_or_else(|| format!("NWS alerts could not be read: unmocked URL {url}"));
        }
        let response = self
            .client
            .as_ref()
            .map_err(Clone::clone)?
            .get(url)
            .header("Accept", "application/geo+json, application/json")
            .header(header::ACCEPT_ENCODING, "gzip")
            .send()
            .await
            .map_err(|error| format!("NWS alerts could not be read: {error}"))?
            .error_for_status()
            .map_err(|error| format!("NWS alerts could not be read: {error}"))?;
        let encoding = response.headers().get(header::CONTENT_ENCODING).cloned();
        let body = crate::http::body(response, limit).await?;
        decode_body(encoding.as_ref(), body, limit)
    }

    async fn json(&self, url: Url) -> Result<Value, String> {
        let body = self.bytes(url, MAX_BYTES).await?;
        let payload: Value = crate::bridge_cache::deserialize_literal_json_slice(&body)
            .map_err(|error| format!("NWS alerts could not be read: {error}"))?;
        if !payload.is_object() || payload.get("error").is_some() {
            return Err("NWS did not return a usable alert collection".into());
        }
        Ok(payload)
    }
}

// A compressed response must meet the same budget on the wire and in memory.
fn decode_body(
    encoding: Option<&header::HeaderValue>,
    body: Vec<u8>,
    limit: usize,
) -> Result<Vec<u8>, String> {
    match encoding.map(header::HeaderValue::as_bytes) {
        None => Ok(body),
        Some(value) if value.eq_ignore_ascii_case(b"identity") => Ok(body),
        Some(value) if value.eq_ignore_ascii_case(b"gzip") => {
            decompress_gzip_bounded(body.as_slice(), limit).map_err(|error| match error {
                BridgeCacheError::TooLarge => "NWS response exceeded its byte budget".into(),
                _ => "NWS returned an invalid gzip response".into(),
            })
        }
        _ => Err("NWS returned an unsupported content encoding".into()),
    }
}

#[cfg(test)]
mod tests;
