use super::*;
use crate::dto::map::{Place, PlaceLabels};
use crate::dto::models::{Bounds, ForecastModel, ModelCatalog};
use crate::dto::stations::{
    AvailabilityBasis, CatalogOrigin, Station, StationAvailability, StationCatalog,
};
use std::sync::Arc;

fn ref_cached_hours_valid(hours: &[u32], result: &[u32]) -> bool {
    !(result.iter().any(|hour| !hours.contains(hour))
        || result.windows(2).any(|pair| pair[0] >= pair[1]))
}

#[test]
fn parity_shared_json_and_cached_hours_bitset() {
    let places = Arc::new(PlaceLabels {
        places: (0..200_usize)
            .map(|i| Place {
                name: format!("City Δθe #{i}"),
                lat: 35.0 + (i % 10) as f64 * 0.25,
                lon: -97.0 - (i % 10) as f64 * 0.25,
                tier: if i % 4 == 0 { 1 } else { 2 },
            })
            .collect(),
    });
    assert_eq!(
        serde_json::to_vec(&SharedJson(Arc::clone(&places))).unwrap(),
        serde_json::to_vec(&PlaceLabels::clone(&*places)).unwrap()
    );
    let models = Arc::new(ModelCatalog {
        models: vec![ForecastModel {
            key: "hrrr".into(),
            label: "HRRR".into(),
            soundings_available: true,
            domain: "CONUS".into(),
            bounds: Bounds {
                west: -130.0,
                east: -60.0,
                south: 20.0,
                north: 55.0,
            },
            outline: vec![[-130.0, 20.0], [-60.0, 55.0]],
            cycles: vec![0, 12],
            forecast_hours: vec![0, 6, 12],
            max_forecast_hours: vec![12; 24],
            default_forecast_hour: 6,
            grid_spacing_km: Some(3.0),
            notes: "deterministic".into(),
            members: vec![],
            recent_runs: vec!["2026-12-17T18:00:00Z".into()],
            suggested_run: "2026-12-17T18:00:00Z".into(),
        }],
        generated_at: "2026-12-17T18:00:00Z".into(),
    });
    assert_eq!(
        serde_json::to_vec(&SharedJson(Arc::clone(&models))).unwrap(),
        serde_json::to_vec(&ModelCatalog::clone(&*models)).unwrap()
    );
    let stations = Arc::new(StationCatalog {
        stations: vec![Station {
            id: "KOUN".into(),
            name: "Norman".into(),
            latitude: 35.2,
            longitude: -97.4,
            source: "UWYO".into(),
            availability: StationAvailability::Unknown,
        }],
        origin: CatalogOrigin::Bundled,
        availability_basis: AvailabilityBasis::CatalogOnly,
        dropped_count: 0,
    });
    assert_eq!(
        serde_json::to_vec(&SharedJson(Arc::clone(&stations))).unwrap(),
        serde_json::to_vec(&StationCatalog::clone(&*stations)).unwrap()
    );

    let req: Vec<u32> = (0..=384).step_by(3).collect();
    let valid_res: Vec<u32> = (0..=384).step_by(12).collect();
    assert_eq!(
        cached_hours_valid(&req, &valid_res),
        ref_cached_hours_valid(&req, &valid_res)
    );
    for bad in [
        vec![],
        vec![0],
        vec![6, 3],
        vec![6, 6],
        vec![4],
        vec![385],
        vec![0, u32::MAX],
    ] {
        assert_eq!(
            cached_hours_valid(&req, &bad),
            ref_cached_hours_valid(&req, &bad),
            "{bad:?}"
        );
    }
    assert!(cached_hours_valid(&req, &[]));
    assert!(!cached_hours_valid(&[], &[0]));

    let messy_req = [24, 6, 24, 0, 12, 6, 384];
    for candidate in [vec![0, 6, 24, 384], vec![0, 18], vec![24, 6], vec![6, 6]] {
        assert_eq!(
            cached_hours_valid(&messy_req, &candidate),
            ref_cached_hours_valid(&messy_req, &candidate),
            "{candidate:?}"
        );
    }
}
