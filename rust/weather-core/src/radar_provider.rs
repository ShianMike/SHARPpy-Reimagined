//! Dispatch native single-site scans without treating unsupported products as US data.

use crate::polar_radar::{Bounds, Palette};
use crate::radar_sites::RadarSite;
use geographiclib_rs::{Geodesic, InverseGeodesic};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use time::OffsetDateTime;

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub product: Option<String>,
    pub site_id: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub valid_time: Option<String>,
    pub tilt: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    Invalid(String),
    ScanMissing,
    Fetch(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) | Self::Fetch(message) => f.write_str(message),
            Self::ScanMissing => f.write_str("No radar scan is available near the requested time."),
        }
    }
}

#[derive(Serialize)]
pub struct Frame {
    #[serde(skip)]
    pub(crate) actual_time: Option<OffsetDateTime>,
    pub product: String,
    pub site_id: String,
    pub elevation_angle: Option<f64>,
    pub palette: Option<Palette>,
    pub legend_png_base64: Option<String>,
    pub label: String,
    pub units: String,
    pub bounds: Bounds,
    pub retrieved_at: String,
    pub valid_time: Option<String>,
    pub update_interval_s: f64,
    pub attribution: String,
    pub source_url: String,
    pub byte_length: usize,
    pub png_base64: String,
}

struct SiteIndex {
    sx: Box<[f64]>,
    sy: Box<[f64]>,
    sz: Box<[f64]>,
    by_id: Box<[([u8; 4], usize)]>,
}

fn site_index() -> &'static SiteIndex {
    static INDEX: std::sync::OnceLock<SiteIndex> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        let sites = crate::radar_sites::sites();
        let mut sx = Vec::with_capacity(sites.len());
        let mut sy = Vec::with_capacity(sites.len());
        let mut sz = Vec::with_capacity(sites.len());
        let mut by_id = Vec::with_capacity(sites.len());
        for (idx, site) in sites.iter().enumerate() {
            let (sin_lat, cos_lat) = site.lat.to_radians().sin_cos();
            let (sin_lon, cos_lon) = site.lon.to_radians().sin_cos();
            sx.push(cos_lat * cos_lon);
            sy.push(cos_lat * sin_lon);
            sz.push(sin_lat);
            if let Ok(raw) = <[u8; 4]>::try_from(site.id.as_bytes()) {
                by_id.push((raw.map(|b| b.to_ascii_uppercase()), idx));
            }
        }
        by_id.sort_by_key(|&(id, _)| id);
        SiteIndex {
            sx: sx.into_boxed_slice(),
            sy: sy.into_boxed_slice(),
            sz: sz.into_boxed_slice(),
            by_id: by_id.into_boxed_slice(),
        }
    })
}

pub fn resolve(request: &Request) -> Result<Option<&'static RadarSite>, Error> {
    if let Some(id) = request.site_id.as_deref() {
        let Ok(raw) = <[u8; 4]>::try_from(id.as_bytes()) else {
            return Ok(None);
        };
        if !raw.iter().all(u8::is_ascii) {
            return Ok(None);
        }
        let key = raw.map(|b| b.to_ascii_uppercase());
        let index = site_index();
        return Ok(index
            .by_id
            .binary_search_by_key(&key, |&(candidate, _)| candidate)
            .ok()
            .map(|pos| &crate::radar_sites::sites()[index.by_id[pos].1]));
    }
    let (Some(lat), Some(lon)) = (request.latitude, request.longitude) else {
        return Ok(None);
    };
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return Err(Error::Invalid("Radar coordinates must be in range.".into()));
    }

    const MIN_CURVATURE_RADIUS_M: f64 = 6_335_000.0;
    const MAX_SEARCH_DISTANCE_M: f64 = 500_000.0;

    let sites = crate::radar_sites::sites();
    let index = site_index();
    let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
    let (sin_lon, cos_lon) = lon.to_radians().sin_cos();
    let (qx, qy, qz) = (cos_lat * cos_lon, cos_lat * sin_lon, sin_lat);

    let earth = Geodesic::wgs84();
    let mut best: Option<(&'static RadarSite, f64)> = None;
    let initial_chord = (MAX_SEARCH_DISTANCE_M + 1.0) / MIN_CURVATURE_RADIUS_M;
    let mut max_chord2 = initial_chord * initial_chord;

    let mut chord2_buf = [0.0_f64; 256];
    let mut base = 0;
    while base < sites.len() {
        let count = (sites.len() - base).min(256);
        let sx = &index.sx[base..base + count];
        let sy = &index.sy[base..base + count];
        let sz = &index.sz[base..base + count];
        let out = &mut chord2_buf[..count];
        for i in 0..count {
            let dx = qx - sx[i];
            let dy = qy - sy[i];
            let dz = qz - sz[i];
            out[i] = dx * dx + dy * dy + dz * dz;
        }
        for (offset, &c2) in out.iter().enumerate() {
            if c2 > max_chord2 {
                continue;
            }
            let site = &sites[base + offset];
            let distance: f64 = earth.inverse(lat, lon, site.lat, site.lon);
            let take = match best {
                None => distance <= MAX_SEARCH_DISTANCE_M,
                Some((_, best_distance)) => distance.total_cmp(&best_distance).is_lt(),
            };
            if take {
                best = Some((site, distance));
                let chord = (distance + 1.0) / MIN_CURVATURE_RADIUS_M;
                max_chord2 = chord * chord;
            }
        }
        base += count;
    }

    Ok(best
        .filter(|(site, distance)| {
            let max_distance = if site.country.is_none() {
                460_000.0
            } else {
                500_000.0
            };
            *distance <= max_distance
        })
        .map(|(site, _)| site))
}

/// Combine the bundled catalogue with the current OPERA catalogue when available.
pub async fn sites() -> Vec<RadarSite> {
    let opera = crate::opera_radar::client().sites().await;
    merge_sites(crate::radar_sites::sites(), opera)
}

fn merge_sites(bundled: &[RadarSite], opera: Vec<RadarSite>) -> Vec<RadarSite> {
    if opera.is_empty() {
        return bundled.to_vec();
    }
    let earth = Geodesic::wgs84();
    let mut sites = Vec::with_capacity(bundled.len() + opera.len());
    for site in bundled {
        let shadowed = site.provider.as_deref() == Some("MRRL")
            && opera.iter().any(|candidate| {
                let same_country = candidate.country == site.country
                    || (candidate.country.as_deref() == Some("FR")
                        && matches!(site.country.as_deref(), Some("GP" | "MQ" | "RE" | "NC")));
                if !same_country {
                    return false;
                }
                if (-89.0..=89.0).contains(&site.lat)
                    && (-89.0..=89.0).contains(&candidate.lat)
                    && (-180.0..=180.0).contains(&site.lon)
                    && (-180.0..=180.0).contains(&candidate.lon)
                {
                    if (site.lat - candidate.lat).abs() > 0.01 {
                        return false;
                    }
                    let dlon = (site.lon - candidate.lon).abs();
                    let wrapped_dlon = if dlon > 180.0 { 360.0 - dlon } else { dlon };
                    if wrapped_dlon > 0.3 {
                        return false;
                    }
                }
                let Some((name, other)) = site.name.as_ref().zip(candidate.name.as_ref()) else {
                    return false;
                };
                let same_name = if name.is_ascii() && other.is_ascii() {
                    name.eq_ignore_ascii_case(other)
                } else {
                    name.to_lowercase() == other.to_lowercase()
                };
                if !same_name {
                    return false;
                }
                let distance: f64 = earth.inverse(site.lat, site.lon, candidate.lat, candidate.lon);
                distance <= 500.0
            });
        if !shadowed {
            sites.push(site.clone());
        }
    }
    sites.extend(opera);
    sites
}

pub async fn fetch(request: Request, now: OffsetDateTime) -> Result<Option<Arc<Frame>>, Error> {
    if request
        .site_id
        .as_deref()
        .is_some_and(crate::opera_radar::is_opera_id)
    {
        return crate::opera_radar::client().fetch(request, now).await;
    }
    let Some(site) = resolve(&request)? else {
        return Ok(None);
    };
    if site.country.as_deref() == Some("AU") || site.provider.as_deref() == Some("MRRL") {
        return crate::australian_radar::client()
            .fetch_site(request, now, site)
            .await;
    }
    if site.country.as_deref() == Some("DE") {
        return crate::dwd_radar::client()
            .fetch_site(request, now, site)
            .await;
    }
    if site.country.is_none() {
        return match request.product.as_deref() {
            None | Some("reflectivity" | "correlation-coefficient") => {
                crate::nexrad_level2::client()
                    .fetch_site(request, now, site, None)
                    .await
            }
            Some("velocity" | "echo-tops") => {
                crate::radar_level3::client()
                    .fetch_site(request, now, site)
                    .await
            }
            Some("hydrometeor" | "storm-total" | "one-hour") => {
                crate::radar_site_wms::client()
                    .fetch_site(request, now, site)
                    .await
            }
            Some(other) => Err(Error::Invalid(format!(
                "Unsupported radar product {other:?}."
            ))),
        };
    }
    Ok(None)
}

pub async fn fetch_international(
    request: Request,
    now: OffsetDateTime,
) -> Result<Option<Arc<Frame>>, Error> {
    if request
        .site_id
        .as_deref()
        .is_some_and(crate::opera_radar::is_opera_id)
    {
        return crate::opera_radar::client().fetch(request, now).await;
    }
    let Some(site) = resolve(&request)? else {
        return Ok(None);
    };
    if site.country.as_deref() == Some("AU") || site.provider.as_deref() == Some("MRRL") {
        return crate::australian_radar::client()
            .fetch_site(request, now, site)
            .await;
    }
    match site.country.as_deref() {
        Some("DE") => {
            crate::dwd_radar::client()
                .fetch_site(request, now, site)
                .await
        }
        _ => Ok(None),
    }
}

pub fn clear() {
    crate::australian_radar::client().clear();
    crate::dwd_radar::client().clear();
    crate::nexrad_level2::client().clear();
    crate::opera_radar::client().clear();
    crate::radar_mosaic::client().clear();
    crate::radar_level3::client().clear();
    crate::radar_site_wms::client().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_sites_prefers_opera_when_same_antenna_is_present() {
        let bundled = crate::radar_sites::sites();
        let noumea = bundled.iter().find(|site| site.id == "MF94").unwrap();
        let duplicate_opera = RadarSite {
            id: "0-250-0-frnou".into(),
            lat: noumea.lat + 0.001,
            lon: noumea.lon - 0.001,
            half_span_deg: 0.0,
            products: vec!["reflectivity".into()],
            name: Some("Nouméa".into()),
            // OPERA identifies French overseas sites using the FR node prefix.
            country: Some("FR".into()),
            wmo: None,
            provider: Some("OPERA".into()),
        };
        let merged = merge_sites(bundled, vec![duplicate_opera]);
        assert!(!merged.iter().any(|site| site.id == "MF94"));
        assert!(merged.iter().any(|site| site.id == "0-250-0-frnou"));
        assert!(merged.iter().any(|site| site.id == "MF90"));
    }

    #[test]
    fn matching_names_still_require_a_compatible_country_and_nearby_antenna() {
        let noumea = crate::radar_sites::sites()
            .iter()
            .find(|site| site.id == "MF94")
            .unwrap();
        let candidate = RadarSite {
            id: "0-250-0-frnou".into(),
            name: Some("NOUMÉA".into()),
            country: Some("FR".into()),
            provider: Some("OPERA".into()),
            ..noumea.clone()
        };
        let mut far = candidate.clone();
        far.lat += 0.005;
        let mut foreign = candidate.clone();
        foreign.country = Some("DE".into());
        let mut unnamed = candidate.clone();
        unnamed.name = None;
        for other in [far, foreign, unnamed] {
            let merged = merge_sites(std::slice::from_ref(noumea), vec![other]);
            assert_eq!(merged.len(), 2);
            assert_eq!(merged[0].id, noumea.id);
        }
        let merged = merge_sites(std::slice::from_ref(noumea), vec![candidate]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, "0-250-0-frnou");
    }

    #[test]
    fn merge_sites_keeps_nearby_differently_named_antennas() {
        let bundled = crate::radar_sites::sites();
        let noumea = bundled.iter().find(|site| site.id == "MF94").unwrap();
        let nearby = RadarSite {
            id: "0-250-0-frnew".into(),
            lat: noumea.lat + 0.001,
            lon: noumea.lon,
            name: Some("Another radar".into()),
            provider: Some("OPERA".into()),
            ..noumea.clone()
        };
        let merged = merge_sites(bundled, vec![nearby]);
        assert!(merged.iter().any(|site| site.id == "MF94"));
        assert!(merged.iter().any(|site| site.id == "0-250-0-frnew"));
    }

    fn ref_resolve_e898e956(request: &Request) -> Result<Option<&'static RadarSite>, Error> {
        if let Some(id) = request.site_id.as_deref() {
            return Ok(crate::radar_sites::sites()
                .iter()
                .find(|site| site.id.eq_ignore_ascii_case(id)));
        }
        let (Some(lat), Some(lon)) = (request.latitude, request.longitude) else {
            return Ok(None);
        };
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            return Err(Error::Invalid("Radar coordinates must be in range.".into()));
        }
        let earth = Geodesic::wgs84();
        Ok(crate::radar_sites::sites()
            .iter()
            .map(|site| {
                let distance: f64 = earth.inverse(lat, lon, site.lat, site.lon);
                (site, distance)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(site, distance)| {
                let max_distance = if site.country.is_none() {
                    460_000.0
                } else {
                    500_000.0
                };
                *distance <= max_distance
            })
            .map(|(site, _)| site))
    }

    fn ref_merge_sites_e898e956(bundled: &[RadarSite], opera: Vec<RadarSite>) -> Vec<RadarSite> {
        let earth = Geodesic::wgs84();
        let mut sites: Vec<RadarSite> = bundled
            .iter()
            .filter(|site| {
                site.provider.as_deref() != Some("MRRL")
                    || !opera.iter().any(|candidate| {
                        let same_country = candidate.country == site.country
                            || (candidate.country.as_deref() == Some("FR")
                                && matches!(
                                    site.country.as_deref(),
                                    Some("GP" | "MQ" | "RE" | "NC")
                                ));
                        if !same_country {
                            return false;
                        }
                        let Some((name, other)) = site.name.as_ref().zip(candidate.name.as_ref())
                        else {
                            return false;
                        };
                        if name.to_lowercase() != other.to_lowercase() {
                            return false;
                        }
                        let distance: f64 =
                            earth.inverse(site.lat, site.lon, candidate.lat, candidate.lon);
                        distance <= 500.0
                    })
            })
            .cloned()
            .collect();
        sites.extend(opera);
        sites
    }

    #[test]
    fn resolve_matches_e898e956_across_ids_special_floats_poles_antimeridian_and_boundaries() {
        assert_eq!(site_index().by_id.len(), crate::radar_sites::sites().len());
        for site in crate::radar_sites::sites() {
            for q in [
                site.id.clone(),
                site.id.to_ascii_lowercase(),
                format!("{}{}", site.id[..2].to_ascii_lowercase(), &site.id[2..]),
            ] {
                let req = Request {
                    site_id: Some(q),
                    ..Request::default()
                };
                assert_eq!(
                    resolve(&req).unwrap().map(|s| s.id.as_str()),
                    ref_resolve_e898e956(&req).unwrap().map(|s| s.id.as_str())
                );
            }
            for (lat, lon) in [
                (site.lat, site.lon),
                (site.lat + 4.13, site.lon),
                (site.lat - 4.15, site.lon),
                (site.lat + 4.49, site.lon),
                (site.lat - 4.52, site.lon),
            ] {
                if (-90.0..=90.0).contains(&lat) {
                    let req = Request {
                        latitude: Some(lat),
                        longitude: Some(lon),
                        ..Request::default()
                    };
                    let opt = resolve(&req).unwrap();
                    let r = ref_resolve_e898e956(&req).unwrap();
                    assert_eq!(opt.map(|s| &s.id), r.map(|s| &s.id), "({lat}, {lon})");
                    if let (Some(o), Some(e)) = (opt, r) {
                        assert_eq!(o.lat.to_bits(), e.lat.to_bits());
                        assert_eq!(o.lon.to_bits(), e.lon.to_bits());
                    }
                }
            }
        }

        for bad_id in ["", "KTL", "KTLXX", "0-250-0-frnou", "KéX", "XXXX"] {
            let req = Request {
                site_id: Some(bad_id.into()),
                ..Request::default()
            };
            assert!(resolve(&req).unwrap().is_none());
            assert!(ref_resolve_e898e956(&req).unwrap().is_none());
        }

        let special_coords = [
            (0.0, 0.0),
            (-0.0, -0.0),
            (0.0, -0.0),
            (-0.0, 0.0),
            (90.0, 0.0),
            (-90.0, 0.0),
            (51.88, 180.0),
            (51.88, -180.0),
            (-22.27, 180.0),
            (-22.27, -180.0),
            (35.4, -97.5),
            (f64::NAN, -97.5),
            (35.4, f64::NAN),
            (f64::INFINITY, 0.0),
            (f64::NEG_INFINITY, 0.0),
            (0.0, f64::INFINITY),
            (0.0, f64::NEG_INFINITY),
            (90.0001, 0.0),
            (-90.0001, 0.0),
            (0.0, 180.0001),
            (0.0, -180.0001),
        ];
        for (lat, lon) in special_coords {
            let req = Request {
                latitude: Some(lat),
                longitude: Some(lon),
                ..Request::default()
            };
            match (resolve(&req), ref_resolve_e898e956(&req)) {
                (Ok(opt), Ok(r)) => assert_eq!(opt.map(|s| &s.id), r.map(|s| &s.id)),
                (Err(opt_e), Err(ref_e)) => assert_eq!(opt_e.to_string(), ref_e.to_string()),
                other => panic!("mismatch for ({lat}, {lon}): {other:?}"),
            }
        }

        for req in [
            Request::default(),
            Request {
                latitude: Some(35.0),
                ..Request::default()
            },
            Request {
                longitude: Some(-97.0),
                ..Request::default()
            },
        ] {
            assert_eq!(
                resolve(&req).unwrap().map(|s| &s.id),
                ref_resolve_e898e956(&req).unwrap().map(|s| &s.id)
            );
        }
    }

    #[test]
    fn merge_sites_matches_e898e956_across_unicode_antimeridian_poles_and_nan() {
        let mk =
            |id: &str, lat: f64, lon: f64, name: Option<&str>, country: &str, provider: &str| {
                RadarSite {
                    id: id.into(),
                    lat,
                    lon,
                    half_span_deg: -0.0,
                    products: vec!["reflectivity".into()],
                    name: name.map(str::to_owned),
                    country: Some(country.into()),
                    wmo: None,
                    provider: Some(provider.into()),
                }
            };

        let mut bundled = crate::radar_sites::sites().to_vec();
        bundled.extend([
            mk("MF01", 89.999, -179.9, Some("Pôle Nord"), "FR", "MRRL"),
            mk("MF02", -0.0, 179.999, Some("ΟΔΥΣΣΕΥΣ"), "NC", "MRRL"),
            mk("MF03", 48.0, 2.0, Some("Straße"), "FR", "MRRL"),
            mk("MF04", f64::NAN, 2.0, Some("NaN Site"), "FR", "MRRL"),
            mk("MF05", f64::INFINITY, 2.0, Some("Inf Site"), "FR", "MRRL"),
        ]);

        let opera_cases: Vec<Vec<RadarSite>> = vec![
            vec![],
            vec![mk(
                "0-250-0-frpol",
                89.999,
                179.9,
                Some("pôle nord"),
                "FR",
                "OPERA",
            )],
            vec![
                mk(
                    "0-250-0-frant",
                    0.0,
                    -179.999,
                    Some("οδυσσευς"),
                    "FR",
                    "OPERA",
                ),
                mk(
                    "0-250-0-frstr",
                    48.0044,
                    2.0,
                    Some("STRASSE"),
                    "FR",
                    "OPERA",
                ),
                mk(
                    "0-250-0-frfar",
                    48.0046,
                    2.0,
                    Some("STRASSE"),
                    "FR",
                    "OPERA",
                ),
                mk(
                    "0-250-0-frnan",
                    f64::NAN,
                    2.0,
                    Some("NaN Site"),
                    "FR",
                    "OPERA",
                ),
                mk(
                    "0-250-0-frinf",
                    f64::INFINITY,
                    2.0,
                    Some("Inf Site"),
                    "FR",
                    "OPERA",
                ),
                mk(
                    "0-250-0-frnou",
                    -22.276,
                    166.453,
                    Some("NOUMÉA"),
                    "FR",
                    "OPERA",
                ),
            ],
        ];

        for opera in opera_cases {
            let opt = merge_sites(&bundled, opera.clone());
            let reference = ref_merge_sites_e898e956(&bundled, opera);
            assert_eq!(opt.len(), reference.len());
            for (a, b) in opt.iter().zip(reference.iter()) {
                assert_eq!(a.id, b.id);
                assert_eq!(a.lat.to_bits(), b.lat.to_bits());
                assert_eq!(a.lon.to_bits(), b.lon.to_bits());
                assert_eq!(a.half_span_deg.to_bits(), b.half_span_deg.to_bits());
                assert_eq!(a.name, b.name);
                assert_eq!(a.country, b.country);
                assert_eq!(a.provider, b.provider);
            }
        }
    }

    #[tokio::test]
    async fn fetch_and_fetch_international_pre_network_dispatch_matches_e898e956() {
        let now = OffsetDateTime::UNIX_EPOCH;
        for req in [
            Request {
                site_id: Some("ZZZZ".into()),
                ..Request::default()
            },
            Request {
                latitude: Some(0.0),
                longitude: Some(0.0),
                ..Request::default()
            },
        ] {
            assert!(fetch(req.clone(), now).await.ok().unwrap().is_none());
            assert!(fetch_international(req, now).await.ok().unwrap().is_none());
        }

        let nan_req = Request {
            latitude: Some(f64::NAN),
            longitude: Some(-97.0),
            ..Request::default()
        };
        for err in [
            fetch(nan_req.clone(), now).await.err().unwrap(),
            fetch_international(nan_req, now).await.err().unwrap(),
        ] {
            assert!(matches!(err, Error::Invalid(_)));
            assert_eq!(err.to_string(), "Radar coordinates must be in range.");
        }

        assert!(fetch_international(
            Request {
                site_id: Some("KTLX".into()),
                ..Request::default()
            },
            now
        )
        .await
        .ok()
        .unwrap()
        .is_none());

        let err = fetch(
            Request {
                site_id: Some("KTLX".into()),
                product: Some("bogus".into()),
                ..Request::default()
            },
            now,
        )
        .await
        .err()
        .unwrap();
        assert!(matches!(err, Error::Invalid(_)));
        assert_eq!(err.to_string(), "Unsupported radar product \"bogus\".");
    }
}
