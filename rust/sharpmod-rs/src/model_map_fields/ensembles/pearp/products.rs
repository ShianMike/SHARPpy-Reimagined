//! GLOB025 quantities that do not share a catalogue entry with GEFS.
use super::{super::parameters::Product, fields::Period, *};

macro_rules! product {
    ($key:literal, $($input:expr),+) => {
        Product {key:$key, inputs:&[$($input),+]}
    };
}

macro_rules! levels {
    ($($p:literal),*) => {
        pub(in super::super) const UPPER:&[Product]=&[$(
            Product{key:concat!("tmp-",stringify!($p)), inputs:&[AirTemp($p)]},
            Product{key:concat!("rh-",stringify!($p)), inputs:&[LevelRh($p)]},
            Product{key:concat!("dpt-",stringify!($p)), inputs:&[AirTemp($p),LevelRh($p)]},
        )*];
    };
}
levels!(200, 250, 300, 400, 500, 700, 800, 850, 925, 1000);

pub(in super::super) const EXTRA: &[Product] = &[
    product!("pres-sfc", Pressure),
    product!("tmp-sfc", Pe(SkinTemp)),
    product!("terrain", Pe(Ground)),
    product!("sea-ice", Pe(SeaIce)),
    product!("tmp-soil-10cm", Pe(SoilTemp)),
    product!("water-soil-sfc", Pe(SurfaceWater)),
    product!("water-soil-deep", Pe(DeepWater)),
    product!("ltng-total", Pe(FlashDensity)),
    product!("mlcape", Pe(LayerCape)),
    product!("ceiling-pres", Pe(CeilingPressure)),
    product!("qpf-12h", Precipitation),
    product!("qpf-24h", Precipitation),
    product!("qpf-48h", Precipitation),
    product!("ptype-1h", Pe(PhaseType(Period::Average(1)))),
    product!("ptype-max-1h", Pe(PhaseType(Period::Maximum(1)))),
    product!("ptype-3h", Pe(PhaseType(Period::Average(3)))),
    product!("ptype-max-3h", Pe(PhaseType(Period::Maximum(3)))),
    product!("prate-ptype", Pe(Phase), Mslp, Height(500), Height(1000)),
    product!("prate-frzr", Pe(Phase)),
    product!("prate-sleet", Pe(Phase)),
    product!("visibility-1h", Pe(Visibility(0, 1))),
    product!("visibility-hydro-1h", Pe(Visibility(201, 1))),
    product!("tmp-min-3h", Pe(MinTemp)),
    product!("tmp-max-3h", Pe(MaxTemp)),
    product!("gust-3h", Pe(Gust3)),
    product!("wind-50m", Pe(East(50)), Pe(North(50))),
    product!("wind-100m", Pe(East(100)), Pe(North(100))),
    product!("wind-500m", Pe(East(500)), Pe(North(500))),
    product!("tmp-10m", Pe(Temp(10))),
    product!("tmp-20m", Pe(Temp(20))),
    product!("tmp-50m", Pe(Temp(50))),
    product!("tmp-100m", Pe(Temp(100))),
    product!("rh-10m", Pe(Rh(10))),
    product!("rh-20m", Pe(Rh(20))),
    product!("rh-50m", Pe(Rh(50))),
    product!("visibility-3h", Pe(Visibility(0, 3))),
    product!("visibility-hydro-3h", Pe(Visibility(201, 3))),
    product!("pbl-height", Pe(Boundary)),
    product!("cin", Pe(Inhibition)),
    product!("swe", Pe(SnowWater)),
    product!("rain-total", Precipitation),
    product!("snow-total", Precipitation),
    product!("prate-rain", Precipitation),
    product!("rain-convective", Precipitation),
    product!("rain-large-scale", Precipitation),
    product!("snow-convective", Precipitation),
    product!("snow-large-scale", Precipitation),
    product!("freezing-level", Pe(Freezing)),
    product!("wet-bulb-zero", Pe(WetBulb(273))),
    product!("wet-bulb-one", Pe(WetBulb(274))),
    product!("cloud-total", Pe(Cloud(1))),
    product!("cloud-convective", Pe(Cloud(2))),
    product!("cloud-low", Pe(Cloud(3))),
    product!("cloud-mid", Pe(Cloud(4))),
    product!("cloud-high", Pe(Cloud(5))),
    product!("ceiling", Pe(Ceiling)),
    product!("cloud-base", Pe(CloudBase)),
    product!("cloud-base-pres", Pe(CloudPressure(2))),
    product!("cloud-top-pres", Pe(CloudPressure(3))),
    product!("cb-top-pres", Pe(CloudPressure(12))),
    product!("cloud-liquid-10m", Pe(Liquid(10))),
    product!("cloud-liquid-20m", Pe(Liquid(20))),
    product!("cloud-ice-10m", Pe(Ice(10))),
    product!("cloud-ice-20m", Pe(Ice(20))),
    product!("papt-850", Pe(PseudoTheta)),
    product!("absv-850", Pe(Vorticity)),
    product!("hgt-50", Height(50)),
    product!("wind-1-5pvu", Pe(TropopauseU(1500)), Pe(TropopauseV(1500))),
    product!("wind-2pvu", Pe(TropopauseU(2000)), Pe(TropopauseV(2000))),
    product!("hgt-1-5pvu", Pe(TropopauseZ(1500))),
    product!("hgt-2pvu", Pe(TropopauseZ(2000))),
    product!("theta-1-5pvu", Pe(TropopauseTheta(1500))),
    product!("theta-2pvu", Pe(TropopauseTheta(2000))),
    product!("sw-down", Pe(Shortwave)),
    product!("lw-down", Pe(Longwave)),
    product!("sw-net", Pe(NetShortwave)),
    product!("lw-net", Pe(NetLongwave)),
    product!("lw-net-top", Pe(TopLongwave)),
    product!("sensible-heat", Pe(Sensible)),
    product!("latent-heat", Pe(Latent)),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_pearp_variant_has_addressable_records_and_a_valid_window() {
        let mut keys = HashSet::new();
        for product in Pearp.products() {
            assert!(keys.insert(product.key), "{}", product.key);
            for var in product.components(Pearp) {
                for &raw in records(&var) {
                    let key = PearpKey::new(raw).unwrap();
                    assert_ne!(index::hints(raw), [500; 5], "{key:?}");
                }
            }
            if product.key != "temp-spread" {
                for id in Pearp.member_range() {
                    let name = format!("{}-member-{id:02}", product.key);
                    assert_eq!(
                        Product::lookup(Pearp, &name).unwrap(),
                        (product, Field::Member(id))
                    );
                }
            }
            assert!(product.valid_request(Pearp, 0, product.first_hour(Pearp), true));
            let short = matches!(
                product.inputs[0],
                Pe(Ground
                    | SeaIce
                    | Visibility(_, 1)
                    | PhaseType(Period::Average(1) | Period::Maximum(1)))
            );
            assert_eq!(product.valid_request(Pearp, 0, 102, true), !short);
            if matches!(product.inputs[0], Pe(Visibility(_, 1))) {
                assert!(product.available(Pearp, 48));
                assert!(!product.available(Pearp, 51));
            }
        }
        for (key, first) in [
            ("prate", 3),
            ("gust", 3),
            ("qpf-6h", 6),
            ("qpf-48h", 48),
            ("tmp-min-3h", 3),
            ("hgt-wind-1000", 0),
            ("dpt-200", 0),
        ] {
            let (product, _) = Product::lookup(Pearp, key).unwrap();
            assert_eq!(product.first_hour(Pearp), first);
            if first > 0 {
                assert!(!product.valid_request(Pearp, 0, first - 3, true));
            }
        }
        for unsupported in [
            "refc",
            "refd-1km",
            "sbcape",
            "sbcin",
            "hgt-wind-50",
            "rh-500-member-35",
        ] {
            assert!(Product::lookup(Pearp, unsupported).is_err());
        }
    }
}
