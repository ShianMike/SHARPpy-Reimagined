use super::*;
use crate::dto::map::RadarSiteResult;
use sharpmod_weather::polar_radar::{Bounds, Palette};

#[test]
fn site_request_and_shrf_match_reference_roundtrip() {
    let ctx = context(OP_RADAR_SITE, "test");
    for (p, s, lat, lon, t, cut, ok) in [
        (
            Some("velocity"),
            Some("KTLX"),
            Some(f64::NAN),
            None,
            None,
            Some("0"),
            true,
        ),
        (
            None,
            None,
            Some(-0.0),
            Some(-180.0),
            Some("2026-05-01T12:00:00Z"),
            None,
            true,
        ),
        (Some("bad!"), Some("bad!"), None, None, None, None, false),
        (
            Some("bad!"),
            None,
            Some(f64::NAN),
            Some(0.0),
            None,
            None,
            false,
        ),
        (
            Some("bad!"),
            None,
            None,
            None,
            Some("short"),
            Some("bad"),
            false,
        ),
    ] {
        assert_eq!(build_site_request(&ctx, p, s, lat, lon, t, cut).is_ok(), ok);
    }
    let pal = Palette {
        stops: vec![(-0.0, "#000000".into()), (75.0, "#ffffff".into())],
        units: "dBZ".into(),
        display: "fixed".into(),
        stepped: true,
        floor: Some(-0.0),
        ceiling: Some(f64::INFINITY),
        ticks: vec![-0.0, 25.0],
    };
    for upd in [120.0, -0.0, f64::NAN, f64::NEG_INFINITY] {
        let val = json!({
            "product": "reflectivity", "site_id": "KTLX", "elevation_angle": -0.0,
            "palette": &pal, "legend_png_base64": "iVBORw0KGgo=", "label": "Nouméa 雷",
            "units": "dBZ", "bounds": {"west": -98.0, "east": -96.0, "south": -0.0, "north": 36.0},
            "retrieved_at": "2026-05-01T12:00:00Z", "valid_time": "2026-05-01T11:58:00Z",
            "update_interval_s": upd, "attribution": "NOAA", "source_url": "https://x",
            "byte_length": 8usize, "png_base64": "iVBORw0KGgo="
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
            bounds: Bounds {
                west: -98.0,
                east: -96.0,
                south: -0.0,
                north: 36.0,
            },
            retrieved_at: Some("2026-05-01T12:00:00Z"),
            valid_time: Some("2026-05-01T11:58:00Z"),
            update_interval_s: upd,
            attribution: "NOAA",
            source_url: "https://x",
        }
        .encode_shrf("iVBORw0KGgo=");
        assert_eq!(opt_out, ref_out);
    }
}
