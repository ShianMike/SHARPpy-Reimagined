use super::*;
use crate::dto::map::RadarSiteResult;
use sharpmod_weather::polar_radar::{Bounds, Palette};

#[test]
fn site_request_and_shrf_match_reference_roundtrip() {
    fn ref_build_site_request(
        ctx: &ErrorContext,
        product: Option<&str>,
        site: Option<&str>,
        latitude: Option<f64>,
        longitude: Option<f64>,
        valid_time: Option<&str>,
        tilt: Option<&str>,
    ) -> Result<sharpmod_weather::radar_provider::Request, String> {
        let has_coords = latitude.is_some() && longitude.is_some();
        if site.is_none() && !has_coords {
            return Err(invalid(ctx, "site, or latitude and longitude, must be given").message);
        }
        if let Some(id) = site {
            if !key_ok(id) {
                return Err(invalid(ctx, "site must be a radar identifier").message);
            }
        }
        if site.is_none() {
            if let (Some(y), Some(x)) = (latitude, longitude) {
                if !(-90.0..=90.0).contains(&y) || !(-180.0..=180.0).contains(&x) {
                    return Err(invalid(ctx, "latitude and longitude must be in range").message);
                }
            }
        }
        if let Some(key) = product {
            if !key_ok(key) {
                return Err(invalid(ctx, "product must be a key").message);
            }
        }
        if let Some(t) = valid_time {
            if !time_ok(t) {
                return Err(invalid(ctx, "validTime must be an RFC 3339 time").message);
            }
        }
        if let Some(c) = tilt {
            if !matches!(c, "x" | "y" | "z" | "0" | "a" | "1" | "b" | "2" | "3") {
                return Err(invalid(ctx, "tilt must be a supported NEXRAD cut").message);
            }
        }
        let use_coords = site.is_none();
        Ok(sharpmod_weather::radar_provider::Request {
            product: product.map(str::to_owned),
            site_id: site.map(str::to_owned),
            latitude: if use_coords { latitude } else { None },
            longitude: if use_coords { longitude } else { None },
            valid_time: valid_time.map(str::to_owned),
            tilt: tilt.map(str::to_owned),
        })
    }

    fn assert_req_eq(
        a: &sharpmod_weather::radar_provider::Request,
        e: &sharpmod_weather::radar_provider::Request,
    ) {
        assert_eq!(a.product, e.product);
        assert_eq!(a.site_id, e.site_id);
        assert_eq!(a.latitude.map(f64::to_bits), e.latitude.map(f64::to_bits));
        assert_eq!(a.longitude.map(f64::to_bits), e.longitude.map(f64::to_bits));
        assert_eq!(a.valid_time, e.valid_time);
        assert_eq!(a.tilt, e.tilt);
    }

    let ctx = context(OP_RADAR_SITE, "test");
    for (p, s, lat, lon, t, cut) in [
        (
            Some("velocity"),
            Some("KTLX"),
            Some(f64::NAN),
            Some(12.5),
            None,
            Some("0"),
        ),
        (
            None,
            None,
            Some(-0.0),
            Some(-180.0),
            Some("2026-05-01T12:00:00Z"),
            None,
        ),
        (
            Some("reflectivity"),
            None,
            Some(35.25),
            Some(-97.5),
            None,
            Some("3"),
        ),
        (Some("KTLX_bad!"), Some("bad!"), None, None, None, None),
        (Some("bad!"), Some("bad!"), None, None, None, None),
        (Some("bad!"), None, Some(f64::NAN), Some(0.0), None, None),
        (Some("bad!"), None, None, None, Some("short"), Some("bad")),
        (
            Some("velocity"),
            Some("KTLX"),
            None,
            None,
            Some("short"),
            Some("bad"),
        ),
        (
            Some("velocity"),
            Some("KTLX"),
            None,
            None,
            Some("2026-05-01T12:00:00Z"),
            Some("bad"),
        ),
        (Some("velocity"), None, Some(91.0), Some(0.0), None, None),
    ] {
        let actual = build_site_request(&ctx, p, s, lat, lon, t, cut).map_err(|e| e.message);
        let expected = ref_build_site_request(&ctx, p, s, lat, lon, t, cut);
        match (actual, expected) {
            (Ok(a), Ok(e)) => assert_req_eq(&a, &e),
            (Err(a), Err(e)) => assert_eq!(a, e),
            (a, e) => panic!(
                "mismatch for ({p:?}, {s:?}, {lat:?}, {lon:?}, {t:?}, {cut:?}): ok_a={} ok_e={}",
                a.is_ok(),
                e.is_ok()
            ),
        }
    }
    let _exhaustive_frame_guard = |f: &sharpmod_weather::radar_provider::Frame| {
        let sharpmod_weather::radar_provider::Frame {
            product,
            site_id,
            elevation_angle,
            palette,
            legend_png_base64,
            label,
            units,
            bounds,
            retrieved_at,
            valid_time,
            update_interval_s,
            attribution,
            source_url,
            byte_length,
            png_base64,
            ..
        } = f;
        let _ = (
            product,
            site_id,
            elevation_angle,
            palette,
            legend_png_base64,
            label,
            units,
            bounds,
            retrieved_at,
            valid_time,
            update_interval_s,
            attribution,
            source_url,
            byte_length,
            png_base64,
        );
    };
    for (west, stop0, tick0, upd, png_b64) in [
        (-98.0, -0.0, -0.0, 120.0, "iVBORw0KGgo="),
        (-98.0, -0.0, -0.0, -0.0, "iVBORw0KGgo="),
        (f64::NAN, 0.0, 0.0, 120.0, "iVBORw0KGgo="),
        (-98.0, f64::INFINITY, 0.0, 120.0, "iVBORw0KGgo="),
        (-98.0, 0.0, f64::NAN, 120.0, "iVBORw0KGgo="),
        (-98.0, 0.0, 0.0, f64::NAN, "%%%"),
        (-98.0, 0.0, 0.0, f64::NEG_INFINITY, "iVBORw0KGgo="),
    ] {
        let pal = Palette {
            stops: vec![(stop0, "#000000".into()), (75.0, "#ffffff".into())],
            units: "dBZ".into(),
            display: "fixed".into(),
            stepped: true,
            floor: Some(-0.0),
            ceiling: Some(f64::INFINITY),
            ticks: vec![tick0, 25.0],
        };
        let bounds = Bounds {
            west,
            east: -96.0,
            south: -0.0,
            north: 36.0,
        };
        let val = json!({
            "product": "reflectivity", "site_id": "KTLX", "elevation_angle": -0.0,
            "palette": &pal, "legend_png_base64": "iVBORw0KGgo=", "label": "Nouméa 雷",
            "units": "dBZ", "bounds": &bounds,
            "retrieved_at": "2026-05-01T12:00:00Z", "valid_time": "2026-05-01T11:58:00Z",
            "update_interval_s": upd, "attribution": "NOAA", "source_url": "https://x",
            "byte_length": 8usize, "png_base64": png_b64
        });
        let ref_out = serde_json::from_value::<RadarSiteResult>(val)
            .map_err(|e| e.to_string())
            .and_then(|r| shrf_frame(&r.header(), &r.png_base64).map(|(b, _)| b));
        let opt_out = BorrowedRadarSiteHeader {
            elevation_angle: Some(-0.0),
            palette: Some(&pal),
            legend_png_base64: Some("iVBORw0KGgo="),
            kind: "radar-site",
            product: "reflectivity",
            site_id: "KTLX",
            label: "Nouméa 雷",
            units: "dBZ",
            bounds,
            retrieved_at: Some("2026-05-01T12:00:00Z"),
            valid_time: Some("2026-05-01T11:58:00Z"),
            update_interval_s: upd,
            attribution: "NOAA",
            source_url: "https://x",
        }
        .encode_shrf(png_b64);
        assert_eq!(opt_out, ref_out);
    }
}
