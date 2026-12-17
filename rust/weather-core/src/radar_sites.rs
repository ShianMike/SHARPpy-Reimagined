//! Bundled radar sites and their provider-specific product capabilities.

use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RadarSite {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    /// The US WMS image extent; polar-volume sources do not use this field.
    pub half_span_deg: f64,
    pub products: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wmo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

#[derive(serde::Deserialize)]
struct NexradNames {
    nexrad: HashMap<String, String>,
}

#[derive(serde::Deserialize)]
struct OperaNames {
    opera: HashMap<String, String>,
}

type OperaEntry = (Box<str>, Box<str>);

fn opera_names() -> &'static [OperaEntry] {
    static OPERA_NAMES: OnceLock<Box<[OperaEntry]>> = OnceLock::new();
    OPERA_NAMES
        .get_or_init(|| {
            let parsed: OperaNames =
                serde_json::from_str(include_str!("../resources/radar_site_names.json"))
                    .expect("bundled radar site names");
            let mut entries: Vec<OperaEntry> = parsed
                .opera
                .into_iter()
                .map(|(code, name)| {
                    (
                        code.to_ascii_lowercase().into_boxed_str(),
                        name.into_boxed_str(),
                    )
                })
                .collect();
            entries.sort_unstable_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            entries.dedup_by(|a, b| a.0 == b.0);
            entries.into_boxed_slice()
        })
        .as_ref()
}

fn find_opera_name(lower: &[u8]) -> Option<&'static str> {
    let entries = opera_names();
    entries
        .binary_search_by(|(key, _)| key.as_bytes().cmp(lower))
        .ok()
        .map(|idx| entries[idx].1.as_ref())
}

pub(crate) fn opera_site_name(code: &str) -> Option<&'static str> {
    if code.len() <= 32 {
        let mut buf = [0_u8; 32];
        let slice = &mut buf[..code.len()];
        slice.copy_from_slice(code.as_bytes());
        slice.make_ascii_lowercase();
        find_opera_name(slice)
    } else {
        let lower = code.to_ascii_lowercase();
        find_opera_name(lower.as_bytes())
    }
}

pub fn sites() -> &'static [RadarSite] {
    #[derive(serde::Deserialize)]
    struct Catalog {
        sites: Vec<RadarSite>,
    }
    static SITES: OnceLock<Vec<RadarSite>> = OnceLock::new();
    SITES.get_or_init(|| {
        let mut nexrad =
            serde_json::from_str::<NexradNames>(include_str!("../resources/radar_site_names.json"))
                .expect("bundled radar site names")
                .nexrad;
        let mut catalog: Catalog =
            serde_json::from_str(include_str!("../resources/radar_sites.json"))
                .expect("bundled radar site catalogue");
        for site in &mut catalog.sites {
            site.name = nexrad.remove(&site.id);
        }
        drop(nexrad);
        let australia: Catalog =
            serde_json::from_str(include_str!("../resources/australian_radar_sites.json"))
                .expect("bundled Australian radar site catalogue");
        let germany: Catalog =
            serde_json::from_str(include_str!("../resources/german_radar_sites.json"))
                .expect("bundled German radar site catalogue");
        let mrrl: Catalog =
            serde_json::from_str(include_str!("../resources/mrrl_radar_sites.json"))
                .expect("bundled MRRL radar site catalogue");
        catalog
            .sites
            .reserve(australia.sites.len() + germany.sites.len() + mrrl.sites.len());
        catalog.sites.extend(australia.sites);
        catalog.sites.extend(germany.sites);
        catalog.sites.extend(mrrl.sites);
        catalog.sites
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_catalogue_has_unique_valid_sites() {
        let mut ids = std::collections::HashSet::new();
        assert!(sites().len() > 100);
        for site in sites() {
            assert!(
                site.id.len() == 4
                    && site
                        .id
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            );
            assert!(ids.insert(&site.id));
            assert!((-90.0..=90.0).contains(&site.lat));
            assert!((-180.0..=180.0).contains(&site.lon));
        }
        assert!(ids.contains(&"KTLX".to_string()));
    }

    #[test]
    fn us_catalogue_is_preserved() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("../resources/radar_sites.json")).unwrap();
        let us: Vec<_> = sites()
            .iter()
            .filter(|site| site.country.is_none())
            .map(|site| {
                let mut record = serde_json::to_value(site).unwrap();
                assert!(record.as_object_mut().unwrap().remove("name").is_some());
                record
            })
            .collect();
        assert_eq!(serde_json::Value::Array(us), original["sites"]);
    }

    #[test]
    fn australian_sites_have_confirmed_products_and_no_missing_feed_aliases() {
        let australia: Vec<_> = sites()
            .iter()
            .filter(|site| site.country.as_deref() == Some("AU"))
            .collect();
        assert_eq!(australia.len(), 67);
        for site in &australia {
            assert!(site.name.as_ref().is_some_and(|name| !name.is_empty()));
            assert_eq!(site.products, ["reflectivity", "velocity"]);
            assert_eq!(site.half_span_deg, 0.0);
        }
        let broadmeadows = australia.iter().find(|site| site.id == "ABRD").unwrap();
        assert_eq!(broadmeadows.name.as_deref(), Some("Broadmeadows"));
        assert_eq!((broadmeadows.lat, broadmeadows.lon), (-37.691, 144.946));
        assert!(australia.iter().any(|site| site.id == "AWEP"));
        for alias in ["ADAM", "AFFW", "APER", "AWEI"] {
            assert!(!sites().iter().any(|site| site.id == alias));
        }
    }

    #[test]
    fn german_sites_describe_only_the_dx_product() {
        let germany: Vec<_> = sites()
            .iter()
            .filter(|site| site.country.as_deref() == Some("DE"))
            .collect();
        assert_eq!(germany.len(), 17);
        for site in germany {
            assert_eq!(site.products, ["reflectivity"]);
            assert!(site
                .wmo
                .as_ref()
                .is_some_and(|id| id.len() == 5 && id.bytes().all(|c| c.is_ascii_digit())));
        }
    }

    #[test]
    fn mrrl_international_sites_have_verified_provider_countries_and_no_opera_duplicates() {
        let mrrl: Vec<_> = sites()
            .iter()
            .filter(|site| site.provider.as_deref() == Some("MRRL"))
            .collect();
        assert_eq!(mrrl.len(), 11);
        for site in &mrrl {
            assert!(site.name.as_ref().is_some_and(|name| !name.is_empty()));
            assert!(matches!(
                site.country.as_deref(),
                Some("FR" | "GP" | "MQ" | "RE" | "NC")
            ));
            assert_eq!(site.products, ["reflectivity"]);
            assert_eq!(site.half_span_deg, 0.0);
        }
        let noumea = mrrl.iter().find(|site| site.id == "MF94").unwrap();
        assert_eq!(noumea.name.as_deref(), Some("Nouméa"));
        assert_eq!(noumea.country.as_deref(), Some("NC"));
        for duplicate in ["MF40", "MF41", "MF50", "MF51", "SAPP", "CSKR"] {
            assert!(!sites().iter().any(|site| site.id == duplicate));
        }
    }

    #[test]
    fn opera_site_name_matches_reference_lookup_across_cases_and_lengths() {
        let raw: OperaNames =
            serde_json::from_str(include_str!("../resources/radar_site_names.json")).unwrap();
        for (key, expected) in &raw.opera {
            assert_eq!(opera_site_name(key), Some(expected.as_str()));
            assert_eq!(
                opera_site_name(&key.to_ascii_uppercase()),
                Some(expected.as_str())
            );
        }
        assert_eq!(opera_site_name("ChAlB"), Some("Albis"));
        assert_eq!(opera_site_name(""), None);
        assert_eq!(opera_site_name("unknown"), None);
        assert_eq!(opera_site_name("CHALB_EXTRA_CHARS"), None);
        assert_eq!(opera_site_name(&"A".repeat(32)), None);
        assert_eq!(opera_site_name(&"A".repeat(33)), None);
        assert_eq!(
            opera_site_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa_over_32_bytes"),
            None
        );
        assert_eq!(opera_site_name("fr_é_site"), None);
    }
}
