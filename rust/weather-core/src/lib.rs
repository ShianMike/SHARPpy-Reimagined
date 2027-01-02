//! Weather fetching and processing shared by the desktop and Python extension.

pub mod alerts;
pub mod animation;
pub mod australian_radar;
pub mod bridge_cache;
pub mod dwd_radar;
pub(crate) mod geojson_stream;
pub mod github_star;
pub mod hgt500_climatology;
mod http;
pub mod map_fields;
pub mod model_http;
pub mod mogreps;
pub mod nexrad_level2;
pub mod opera_radar;
pub mod outlook_discussion;
pub mod place_names;
pub mod polar_radar;
pub mod radar;
pub mod radar_level3;
pub mod radar_mosaic;
pub mod radar_provider;
pub mod radar_site_wms;
pub mod radar_sites;
pub mod radar_time;
pub mod range_http;
pub mod raster_png;
pub mod reports;
pub mod satellite;
pub mod sounding_recovery;
pub mod spc_outlook;
pub mod spotter_network;
pub mod surface;
pub mod threshold_catalog;
pub mod transfer_policy;
pub mod uwyo;
pub mod wpc_outlook;
pub mod wpc_winter_outlook;

use time::{OffsetDateTime, UtcOffset};

pub fn base64_encode(bytes: &[u8]) -> String {
    base64_simd::STANDARD.encode_to_string(bytes)
}

#[test]
fn standard_base64_matches_radar_payload_and_padding_boundaries() {
    use base64::{engine::general_purpose::STANDARD, Engine};

    let data: Vec<u8> = (0..=255).cycle().take(65_538).collect();
    for len in (0..=100).chain(65_534..=65_538) {
        let encoded = base64_encode(&data[..len]);
        assert_eq!(encoded, STANDARD.encode(&data[..len]));
        assert_eq!(STANDARD.decode(encoded).unwrap(), &data[..len]);
    }
}

pub fn format_rfc3339_utc(instant: OffsetDateTime) -> String {
    let t = instant.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}
