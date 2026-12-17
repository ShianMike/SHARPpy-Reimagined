use super::*;
use serde_json::json;

#[test]
fn legacy_catalogue_keeps_its_public_contract() {
    let catalog: RadarSiteCatalog = serde_json::from_str(include_str!(
        "../../contracts/bridge/map/radar-sites.result.json"
    ))
    .unwrap();
    catalog.validate().unwrap();
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../contracts/public/map/radar-sites.json")).unwrap();
    assert_eq!(
        serde_json::to_value(catalog.into_public()).unwrap(),
        expected
    );
}

#[test]
fn opera_identity_survives_the_public_catalogue() {
    let catalog: RadarSiteCatalog = serde_json::from_value(json!({"sites": [{
        "id": "0-578-0-nohur", "lat": 59.627083, "lon": 10.564472,
        "name": "Hurum", "country": "NO", "provider": "OPERA", "products": ["reflectivity"]
    }]}))
    .unwrap();
    catalog.validate().unwrap();
    let result = serde_json::to_value(catalog.into_public()).unwrap();
    assert_eq!(result["sites"][0]["provider"], "OPERA");
    assert_eq!(result["sites"][0]["id"], "0-578-0-nohur");
    let mrrl = sharpmod_weather::radar_sites::sites()
        .iter()
        .find(|site| site.id == "MF90")
        .unwrap();
    assert_eq!(
        serde_json::to_value(RadarSite::from(mrrl)).unwrap(),
        json!({
            "id": "MF90",
            "latitude": 16.31444,
            "longitude": -61.34889,
            "name": "Le Moule",
            "country": "GP",
            "provider": "MRRL",
            "products": ["reflectivity"]
        })
    );
}

#[test]
fn australian_metadata_survives_both_catalogue_paths() {
    let native = sharpmod_weather::radar_sites::sites()
        .iter()
        .find(|site| site.id == "ABRD")
        .unwrap();
    let expected = json!({
        "id": "ABRD", "latitude": -37.691, "longitude": 144.946,
        "name": "Broadmeadows", "country": "AU", "products": ["reflectivity", "velocity"]
    });
    assert_eq!(
        serde_json::to_value(RadarSite::from(native)).unwrap(),
        expected
    );
    let catalog: RadarSiteCatalog = serde_json::from_value(json!({"sites": [{
        "id": "ABRD", "lat": -37.691, "lon": 144.946,
        "name": "Broadmeadows", "country": "AU", "products": ["reflectivity", "velocity"]
    }]}))
    .unwrap();
    catalog.validate().unwrap();
    assert_eq!(
        serde_json::to_value(catalog.into_public()).unwrap(),
        json!({"sites": [expected]})
    );
    let us = sharpmod_weather::radar_sites::sites()
        .iter()
        .find(|site| site.id == "KTLX")
        .unwrap();
    let public_us = serde_json::to_value(RadarSite::from(us)).unwrap();
    assert_eq!(public_us["name"], "Oklahoma City");
    assert!(public_us.get("products").is_none());
    let legacy: RadarSiteCatalog = serde_json::from_value(json!({"sites": [{
        "id": "KTLX", "lat": us.lat, "lon": us.lon,
        "products": ["reflectivity"]
    }]}))
    .unwrap();
    legacy.validate().unwrap();
    assert_eq!(
        serde_json::to_value(legacy.into_public()).unwrap(),
        json!({"sites": [{"id": "KTLX", "latitude": us.lat, "longitude": us.lon}]})
    );
}

#[test]
fn german_capabilities_survive_both_catalogue_paths() {
    let native = sharpmod_weather::radar_sites::sites()
        .iter()
        .find(|site| site.id == "DESS")
        .unwrap();
    let expected = json!({
        "id": "DESS", "latitude": native.lat, "longitude": native.lon,
        "name": "Essen", "country": "DE", "products": ["reflectivity"]
    });
    assert_eq!(
        serde_json::to_value(RadarSite::from(native)).unwrap(),
        expected
    );
    let catalog: RadarSiteCatalog = serde_json::from_value(json!({"sites": [{
        "id": "DESS", "lat": native.lat, "lon": native.lon,
        "name": "Essen", "country": "DE", "products": ["reflectivity"]
    }]}))
    .unwrap();
    catalog.validate().unwrap();
    assert_eq!(
        serde_json::to_value(catalog.into_public()).unwrap(),
        json!({"sites": [expected]})
    );
}

#[test]
fn catalogue_rejects_invalid_metadata_at_the_bridge_boundary() {
    for metadata in [
        json!({"name": ""}),
        json!({"country": "Australia"}),
        json!({"country": "au"}),
        json!({"products": []}),
        json!({"products": ["sr_bref"]}),
        json!({"products": ["reflectivity", "reflectivity"]}),
    ] {
        let mut site = json!({"id": "ABRD", "lat": -37.691, "lon": 144.946});
        site.as_object_mut()
            .unwrap()
            .extend(metadata.as_object().unwrap().clone());
        let catalog: RadarSiteCatalog = serde_json::from_value(json!({"sites": [site]})).unwrap();
        assert!(catalog.validate().is_err(), "{metadata}");
    }
}

fn ref_tilts(r: &RadarTilts) -> Result<(), String> {
    if r.site_id.len() != 4
        || !r.site_id.bytes().all(|c| c.is_ascii_alphanumeric())
        || !matches!(
            r.product.as_str(),
            "reflectivity" | "velocity" | "correlation-coefficient"
        )
    {
        return Err("invalid radar site or product".into());
    }
    crate::dto::weather_alerts::alert_time(&r.checked_at)?;
    let mut seen = std::collections::HashSet::new();
    for c in &r.tilts {
        if !matches!(c.tilt.as_str(), "z" | "0" | "a" | "1" | "b" | "2" | "3")
            || !matches!(c.status.as_str(), "available" | "unavailable" | "unknown")
            || !seen.insert(&c.tilt)
        {
            return Err("invalid or duplicate radar cut status".into());
        }
    }
    if seen.len() != 7 {
        return Err("radar availability must check all seven visible cuts".into());
    }
    Ok(())
}

#[test]
fn tilts_catalog_and_owned_site_conversion_match_reference() {
    use crate::dto::checks::{check_lat_lon, check_text, unique};

    let cuts = |v: &[&str]| RadarTilts {
        site_id: "KTLX".into(),
        product: "velocity".into(),
        checked_at: "2026-05-01T12:00:00Z".into(),
        tilts: v
            .iter()
            .map(|&t| RadarTiltStatus {
                tilt: t.into(),
                status: "available".into(),
            })
            .collect(),
    };
    for c in [
        cuts(&["3", "2", "b", "1", "a", "0", "z"]),
        cuts(&[]),
        cuts(&["z", "0"]),
        cuts(&["z", "z", "0", "a", "1", "b", "2"]),
        cuts(&["x"]),
    ] {
        assert_eq!(c.validate(), ref_tilts(&c));
    }
    for prods in [
        vec!["reflectivity", "velocity", "correlation-coefficient"],
        vec!["reflectivity", "reflectivity", "sr_bref"],
        vec!["velocity", "reflectivity", "velocity", "reflectivity"],
        vec![],
    ] {
        let cat = RadarSiteCatalog {
            sites: vec![RadarSiteEntry {
                id: "ABRD".into(),
                lat: -0.0,
                lon: 180.0,
                name: Some("Nouméa 雷".into()),
                country: Some("AU".into()),
                products: Some(prods.into_iter().map(Into::into).collect()),
                provider: Some("OPERA".into()),
            }],
        };
        let s = &cat.sites[0];
        let ref_res = check_text("id", &s.id, 1, 16)
            .and_then(|()| check_lat_lon(Some(s.lat), Some(s.lon)))
            .and_then(|()| {
                let p = s.products.as_ref().unwrap();
                if p.is_empty()
                    || p.iter().any(|x| {
                        !matches!(
                            x.as_str(),
                            "reflectivity" | "velocity" | "correlation-coefficient"
                        )
                    })
                {
                    return Err("radar products must name supported single-site products".into());
                }
                unique(p, "radar products")
            });
        assert_eq!(cat.validate(), ref_res);
    }
    for native in sharpmod_weather::radar_sites::sites().iter().take(32) {
        assert_eq!(RadarSite::from(native.clone()), RadarSite::from(native));
    }
}
