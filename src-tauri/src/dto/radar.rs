//! Single-site radar DTOs: one antenna's frame and the site catalogue.
//! Read from the bridge in snake_case, written to the webview in camelCase.
//! Re-exported from `map.rs` beside the other map DTOs.

use serde::{Deserialize, Serialize};

use crate::dto::checks::check_lat_lon;
use crate::dto::models::Bounds;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadarTiltStatus {
    pub tilt: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct RadarTilts {
    pub site_id: String,
    pub product: String,
    pub checked_at: String,
    pub tilts: Vec<RadarTiltStatus>,
}

impl RadarTilts {
    pub fn validate(&self) -> Result<(), String> {
        if self.site_id.len() != 4
            || !self.site_id.bytes().all(|c| c.is_ascii_alphanumeric())
            || !matches!(
                self.product.as_str(),
                "reflectivity" | "velocity" | "correlation-coefficient"
            )
        {
            return Err("invalid radar site or product".into());
        }
        crate::dto::weather_alerts::alert_time(&self.checked_at)?;
        let mut seen = 0u8;
        for cut in &self.tilts {
            let bit = match cut.tilt.as_str() {
                "z" => 1 << 0,
                "0" => 1 << 1,
                "a" => 1 << 2,
                "1" => 1 << 3,
                "b" => 1 << 4,
                "2" => 1 << 5,
                "3" => 1 << 6,
                _ => return Err("invalid or duplicate radar cut status".into()),
            };
            if !matches!(cut.status.as_str(), "available" | "unavailable" | "unknown")
                || seen & bit != 0
            {
                return Err("invalid or duplicate radar cut status".into());
            }
            seen |= bit;
        }
        if seen != 0x7f {
            return Err("radar availability must check all seven visible cuts".into());
        }
        Ok(())
    }
}

impl From<sharpmod_weather::radar::RadarTilts> for RadarTilts {
    fn from(result: sharpmod_weather::radar::RadarTilts) -> Self {
        Self {
            site_id: result.site_id,
            product: result.product,
            checked_at: result.checked_at,
            tilts: result
                .tilts
                .into_iter()
                .map(|cut| RadarTiltStatus {
                    tilt: cut.tilt,
                    status: cut.status,
                })
                .collect(),
        }
    }
}

/// `radar.site` as the bridge sends it: the mosaic's shape, plus the serving site.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadarSiteResult {
    pub elevation_angle: Option<f64>,
    pub palette: Option<crate::dto::map::Palette>,
    pub legend_png_base64: Option<String>,
    pub product: String,
    pub site_id: String,
    pub label: String,
    pub units: String,
    pub bounds: Bounds,
    pub retrieved_at: Option<String>,
    pub valid_time: Option<String>,
    pub update_interval_s: f64,
    pub attribution: String,
    pub source_url: String,
    pub byte_length: u64,
    pub png_base64: String,
}

/// The JSON header of a single-site frame; the body is the service's PNG.
/// `siteId` names the antenna that served the frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarSiteFrameHeader {
    pub elevation_angle: Option<f64>,
    pub palette: Option<crate::dto::map::Palette>,
    pub legend_png_base64: Option<String>,
    pub kind: &'static str,
    pub product: String,
    pub site_id: String,
    pub label: String,
    pub units: String,
    pub bounds: Bounds,
    pub retrieved_at: Option<String>,
    pub valid_time: Option<String>,
    pub update_interval_s: f64,
    pub attribution: String,
    pub source_url: String,
}

/// `radar.sites` as the bridge sends it: the bundled radar catalogue.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadarSiteCatalog {
    pub sites: Vec<RadarSiteEntry>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadarSiteEntry {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub products: Option<Vec<String>>,
    #[serde(default)]
    pub provider: Option<String>,
}

/// One site for the webview; legacy sites omit the optional metadata.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarSite {
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub products: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

impl From<sharpmod_weather::radar_sites::RadarSite> for RadarSite {
    fn from(site: sharpmod_weather::radar_sites::RadarSite) -> Self {
        Self {
            products: site.country.as_ref().map(|_| site.products),
            id: site.id,
            latitude: site.lat,
            longitude: site.lon,
            name: site.name,
            country: site.country,
            provider: site.provider,
        }
    }
}

impl From<&sharpmod_weather::radar_sites::RadarSite> for RadarSite {
    fn from(site: &sharpmod_weather::radar_sites::RadarSite) -> Self {
        Self {
            id: site.id.clone(),
            latitude: site.lat,
            longitude: site.lon,
            name: site.name.clone(),
            country: site.country.clone(),
            // The US catalogue carries WMS layer names, not public product IDs.
            products: site.country.as_ref().map(|_| site.products.clone()),
            provider: site.provider.clone(),
        }
    }
}

fn text_ok(field: &str, value: &str, low: usize, high: usize) -> Result<(), String> {
    let bytes = value.len();
    let ok = if bytes < low {
        false
    } else if bytes <= high && value.is_ascii() {
        true
    } else if bytes > high.saturating_mul(4) {
        false
    } else {
        (low..=high).contains(&value.chars().count())
    };
    if ok {
        Ok(())
    } else {
        Err(format!("{field} must be {low} to {high} characters"))
    }
}

/// The public site DTO: the catalogue sites that pass the record rule.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarSiteCatalogPublic {
    pub sites: Vec<RadarSite>,
}

impl RadarSiteResult {
    pub fn validate(&self) -> Result<(), String> {
        if self
            .elevation_angle
            .is_some_and(|angle| !angle.is_finite() || !(-1.0..=90.0).contains(&angle))
        {
            return Err("radar elevation is out of range".into());
        }
        if let Some(palette) = &self.palette {
            palette.validate()?;
        }
        crate::dto::checks::check_radar_legend(self.legend_png_base64.as_ref())?;
        text_ok("product", &self.product, 1, 40)?;
        text_ok("siteId", &self.site_id, 1, 16)?;
        text_ok("label", &self.label, 1, 120)?;
        if !bounds_ok(&self.bounds) || !self.update_interval_s.is_finite() {
            return Err("bounds or the update interval are out of range".into());
        }
        Ok(())
    }

    pub fn header(&self) -> RadarSiteFrameHeader {
        RadarSiteFrameHeader {
            elevation_angle: self.elevation_angle,
            palette: self.palette.clone(),
            legend_png_base64: self.legend_png_base64.clone(),
            kind: "radar-site",
            product: self.product.clone(),
            site_id: self.site_id.clone(),
            label: self.label.clone(),
            units: self.units.clone(),
            bounds: self.bounds,
            retrieved_at: self.retrieved_at.clone(),
            valid_time: self.valid_time.clone(),
            update_interval_s: self.update_interval_s,
            attribution: self.attribution.clone(),
            source_url: self.source_url.clone(),
        }
    }
}

impl RadarSiteCatalog {
    /// A malformed entry is a bridge bug, reported as BRIDGE_PROTOCOL.
    pub fn validate(&self) -> Result<(), String> {
        if self.sites.len() > 1024 {
            return Err("too many radar sites".into());
        }
        for site in &self.sites {
            text_ok("id", &site.id, 1, 16)?;
            if !(-90.0..=90.0).contains(&site.lat) {
                return Err("latitude must be within [-90, 90]".into());
            }
            if !(-180.0..=180.0).contains(&site.lon) {
                return Err("longitude must be within [-180, 180]".into());
            }
            if let Some(name) = &site.name {
                text_ok("name", name, 1, 120)?;
            }
            if let Some(country) = &site.country {
                if country.len() != 2 || !country.bytes().all(|c| c.is_ascii_uppercase()) {
                    return Err("radar country must be a two-letter uppercase code".into());
                }
            }
            if let Some(products) = &site.products {
                if products.is_empty() {
                    return Err("radar products must name supported single-site products".into());
                }
                let mut seen = 0u8;
                let mut first_dup = None;
                for product in products {
                    let bit = match product.as_str() {
                        "reflectivity" => 1,
                        "velocity" => 2,
                        "correlation-coefficient" => 4,
                        _ => {
                            return Err(
                                "radar products must name supported single-site products".into()
                            )
                        }
                    };
                    if seen & bit != 0 && first_dup.is_none() {
                        first_dup = Some(product);
                    }
                    seen |= bit;
                }
                if let Some(dup) = first_dup {
                    return Err(format!(
                        "radar products must be unique; {dup:?} appears twice"
                    ));
                }
            }
            if let Some(provider) = &site.provider {
                text_ok("provider", provider, 1, 40)?;
            }
        }
        Ok(())
    }

    pub fn into_public(self) -> RadarSiteCatalogPublic {
        RadarSiteCatalogPublic {
            sites: self
                .sites
                .into_iter()
                .map(|site| RadarSite {
                    products: site.products.filter(|_| site.country.is_some()),
                    id: site.id,
                    latitude: site.lat,
                    longitude: site.lon,
                    name: site.name,
                    country: site.country,
                    provider: site.provider,
                })
                .collect(),
        }
    }
}

fn bounds_ok(b: &Bounds) -> bool {
    check_lat_lon(Some(b.south), Some(b.west)).is_ok()
        && check_lat_lon(Some(b.north), Some(b.east)).is_ok()
        && b.west < b.east
        && b.south < b.north
}

#[cfg(test)]
#[path = "radar_tests.rs"]
mod tests;
