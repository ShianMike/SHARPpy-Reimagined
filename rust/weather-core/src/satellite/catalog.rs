//! Public map keys combine a coverage area and an ABI band. Bare bands keep
//! the original GOES-East CONUS keys and stored user preferences valid.
use super::Bounds;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
struct Catalog {
    regions: BTreeMap<String, Region>,
    bands: BTreeMap<String, Band>,
}

#[derive(Deserialize)]
pub(crate) struct Region {
    pub name: String,
    pub satellite: String,
    pub sector: String,
    bounds: [f64; 4],
}

impl Region {
    pub fn bounds(&self) -> Bounds {
        let [west, east, south, north] = self.bounds;
        Bounds {
            west,
            east,
            south,
            north,
        }
    }

    fn supports(&self, band: &Band) -> bool {
        // The 0.5 and 1 km full-disk arrays exceed the bounded decoder budget.
        self.sector == "CMIPC" || band.km == 2.0
    }
}

#[derive(Deserialize)]
pub(crate) struct Band {
    pub number: u8,
    pub name: String,
    pub microns: String,
    pub km: f64,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../resources/goes.json")).expect("GOES catalog")
});

pub(crate) fn resolve(key: &str) -> Option<(&'static Region, &'static Band)> {
    let (region, band) = match key.split_once(':') {
        Some(("conus", _)) => return None,
        Some(parts) => parts,
        None => ("conus", key),
    };
    let region = CATALOG.regions.get(region)?;
    let band = CATALOG.bands.get(band)?;
    region.supports(band).then_some((region, band))
}

pub fn map_channels() -> Vec<String> {
    let mut keys = Vec::new();
    for (area, region) in &CATALOG.regions {
        for (id, band) in &CATALOG.bands {
            if region.supports(band) {
                keys.push(if area == "conus" {
                    id.clone()
                } else {
                    format!("{area}:{id}")
                });
            }
        }
    }
    keys
}

pub fn map_bounds(key: &str) -> Option<Bounds> {
    resolve(key).map(|(region, _)| region.bounds())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::satellite::{bucket_url, parse_listing, validate_render_inputs};
    use std::collections::BTreeSet;

    #[test]
    fn map_keys_use_real_bands_and_fit_the_public_contract() {
        let bands: BTreeSet<_> = CATALOG.bands.values().map(|band| band.number).collect();
        assert_eq!(bands, (1..=16).collect());
        let keys = map_channels();
        assert_eq!(keys.len(), 3 * 16 + 10 * 12);
        for key in keys {
            assert!(key.len() <= 16);
            let (region, band) = resolve(&key).unwrap();
            assert!(bucket_url(&region.satellite).is_some());
            assert!(matches!(region.sector.as_str(), "CMIPC" | "CMIPF"));
            let km = validate_render_inputs(1, map_bounds(&key).unwrap(), &key).unwrap();
            assert_eq!(
                km,
                match band.number {
                    2 => 0.5,
                    1 | 3 | 5 => 1.0,
                    _ => 2.0,
                }
            );
        }
        for bad in [
            "conus:visible",
            "alaska:blue",
            "south:visible",
            "west:",
            "west:13",
            "g17:infrared",
            "west:west:upper",
        ] {
            assert!(map_bounds(bad).is_none(), "{bad}");
        }
        assert_eq!(resolve("west:upper").unwrap().0.satellite, "G18");
        assert_eq!(resolve("infrared").unwrap().0.satellite, "G19");
        assert_eq!(
            map_bounds("infrared").unwrap().west,
            super::super::FRAME_BOUNDS.west
        );
    }

    #[test]
    fn full_disk_ignores_other_products_satellites_and_bands() {
        let key = "ABI-L2-CMIPF/2027/001/05/OR_ABI-L2-CMIPF-M6C08_G18_s20270010550220_e20270010559539_c20270010600008.nc";
        let keys = [
            key.to_owned(),
            key.replace("CMIPF", "CMIPC"),
            key.replace("G18", "G19"),
            key.replace("C08", "C09"),
        ];
        let contents: String = keys
            .iter()
            .map(|k| format!("<Contents><Key>{k}</Key></Contents>"))
            .collect();
        let xml = format!("<ListBucketResult>{contents}</ListBucketResult>");
        let scans = parse_listing(xml.as_bytes(), "G18", "alaska:upper").unwrap();
        assert_eq!(scans.len(), 1);
        assert_eq!(scans[0].key, key);
        assert_eq!(scans[0].scan_start, "2027-01-01T05:50:22Z");
        assert!(parse_listing(xml.as_bytes(), "G19", "alaska:upper").is_err());
    }
}
