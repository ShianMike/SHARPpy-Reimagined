//! Read one CAP bulletin on demand, independently of the polygon refresh.

use super::{AlertsClient, Url};
use serde::{Deserialize, Serialize};

pub const INVALID_ALERT_ID: &str = "Invalid NWS alert identifier";

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertDetail {
    pub id: String,
    pub sender_name: Option<String>,
    pub area_desc: Option<String>,
    pub description: String,
    pub instruction: Option<String>,
}

#[derive(Deserialize)]
struct Bulletin {
    properties: AlertDetail,
}

impl AlertsClient {
    pub async fn detail(&self, id: &str) -> Result<AlertDetail, String> {
        // The ArcGIS cap_id identifies one issuance. Never accept a caller-supplied URL.
        let oid = id.strip_prefix("urn:oid:").ok_or(INVALID_ALERT_ID)?;
        if id.len() > 500
            || oid.is_empty()
            || !oid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        {
            return Err(INVALID_ALERT_ID.into());
        }
        let url = Url::parse(&format!("https://api.weather.gov/alerts/{id}"))
            .map_err(|_| INVALID_ALERT_ID)?;
        let bytes = self.bytes(url, 512 * 1024).await?;
        let Bulletin { mut properties } = serde_json::from_slice(&bytes)
            .map_err(|_| "NWS did not return a readable alert bulletin")?;
        if properties.id != id || properties.description.trim().is_empty() {
            return Err("NWS did not return the requested alert text".into());
        }
        for field in [
            &mut properties.sender_name,
            &mut properties.area_desc,
            &mut properties.instruction,
        ] {
            if field.as_ref().is_some_and(|text| text.trim().is_empty()) {
                *field = None;
            }
        }
        Ok(properties)
    }
}
