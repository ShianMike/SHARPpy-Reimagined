//! MSC Datamart. Each REPS object contains the 21 forecasts for one quantity.
use super::*;

const AFRAIN: Product = scalar!(
    "frzr-total",
    "Total Freezing Rain",
    WINTER,
    Precip,
    3,
    Source::Canada("AFRAIN", "SFC", grib!([0, 1, 67], [1, 0, 0], Accumulation))
);
const AICEP: Product = scalar!(
    "sleet-total",
    "Total Ice Pellets",
    WINTER,
    Precip,
    3,
    Source::Canada("AICEP", "SFC", grib!([0, 1, 68], [1, 0, 0], Accumulation))
);
const ARAIN: Product = scalar!(
    "rain-total",
    "Total Rainfall",
    RAIN,
    Precip,
    3,
    Source::Canada("ARAIN", "SFC", grib!([0, 1, 65], [1, 0, 0], Accumulation))
);
const ASNOW: Product = scalar!(
    "snow-total",
    "Total Snowfall Water Equivalent",
    WINTER,
    Precip,
    3,
    Source::Canada("ASNOW", "SFC", grib!([0, 1, 66], [1, 0, 0], Accumulation))
);

macro_rules! fields {
    ($($id:literal,$level:literal,$key:literal,$name:literal,$group:ident,$unit:ident,$first:literal,$grib:expr;)*)=>{
        const FIELDS:&[Product]=&[$(
            scalar!($key,$name,$group,$unit,$first,Source::Canada($id,$level,$grib)),
        )*];
    };
}

fields! {
    "SFCWRO", "SFC", "runoff", "Surface Runoff", SFC, Water, 0, grib!([2,0,34],[1,0,0],Instant);
    "DSWRF", "SFC", "sw-down", "Mean Downward Shortwave Flux", ENERGY, FluxTotal, 3, grib!([0,4,7],[1,0,0],Accumulation);
    "DLWRF", "SFC", "lw-down", "Mean Downward Longwave Flux", ENERGY, FluxTotal, 3, grib!([0,5,3],[1,0,0],Accumulation);
    "ULWRF", "NTAT", "lw-up-top", "Mean Outgoing Longwave Flux", ENERGY, FluxTotal, 3, grib!([0,5,4],[8,0,0],Accumulation);
    "SHTFL", "SFC", "sensible-heat", "Sensible Heat Flux", ENERGY, Flux, 3, grib!([0,0,11],[1,0,0],Instant);
    "LHTFL", "SFC", "latent-heat", "Latent Heat Flux", ENERGY, Flux, 3, grib!([0,0,10],[1,0,0],Instant);
    "TCDC", "SFC", "cloud-total", "Total Cloud Cover", MOIST, Cloud, 0, grib!([0,6,1],[200,0,0],Instant);
    "WEASD", "SFC", "snow-water", "Snow Water Equivalent", WINTER, SnowMass, 0, grib!([0,1,13],[1,0,0],Instant);
    "TSOIL", "DBS-10cm", "tmp-soil-10cm", "Soil Temperature, 0–10 cm", SFC, Temp, 0, grib!([2,3,18],[106,0,0,106,1,1],Instant);
    "VSOILM", "DBS-10cm", "soil-moisture-10cm", "Volumetric Soil Moisture, 0–10 cm", SFC, Soil, 0, grib!([2,0,25],[106,0,0,106,1,1],Instant);
    "SPFH", "AGL-2m", "spfh-2m", "2 m Specific Humidity", SFC, Specific, 0, grib!([0,1,0],[103,0,2],Instant);
    "SPFH", "AGL-40m", "spfh-40m", "40 m Specific Humidity", SFC, Specific, 0, grib!([0,1,0],[103,0,40],Instant);
    "TMP", "AGL-40m", "tmp-40m", "40 m Temperature", SFC, Temp, 0, grib!([0,0,0],[103,0,40],Instant);
    "WIND", "AGL-40m", "wind-40m", "40 m Wind Speed", WIND, Wind, 0, grib!([0,2,1],[103,0,40],Instant);
    "SPFH", "AGL-80m", "spfh-80m", "80 m Specific Humidity", SFC, Specific, 0, grib!([0,1,0],[103,0,80],Instant);
    "TMP", "AGL-80m", "tmp-80m", "80 m Temperature", SFC, Temp, 0, grib!([0,0,0],[103,0,80],Instant);
    "WIND", "AGL-80m", "wind-80m", "80 m Wind Speed", WIND, Wind, 0, grib!([0,2,1],[103,0,80],Instant);
    "SPFH", "AGL-120m", "spfh-120m", "120 m Specific Humidity", SFC, Specific, 0, grib!([0,1,0],[103,0,120],Instant);
    "TMP", "AGL-120m", "tmp-120m", "120 m Temperature", SFC, Temp, 0, grib!([0,0,0],[103,0,120],Instant);
    "WIND", "AGL-120m", "wind-120m", "120 m Wind Speed", WIND, Wind, 0, grib!([0,2,1],[103,0,120],Instant);
}

pub(super) fn append(rows: &mut Vec<Product>) {
    use super::super::parameters::Variable::{Height, Mslp};
    rows.extend_from_slice(FIELDS);
    rows.extend_from_slice(&[
        ARAIN,
        ASNOW,
        AFRAIN,
        AICEP,
        Product {
            key: "prate-rain",
            inputs: ARAIN.inputs,
        },
        Product {
            key: "prate-snow",
            inputs: ASNOW.inputs,
        },
        Product {
            key: "prate-frzr",
            inputs: AFRAIN.inputs,
        },
        Product {
            key: "prate-sleet",
            inputs: AICEP.inputs,
        },
        Product {
            key: "prate-ptype",
            inputs: const {
                &[
                    ARAIN.inputs[0],
                    ASNOW.inputs[0],
                    AFRAIN.inputs[0],
                    AICEP.inputs[0],
                    Mslp,
                    Height(500),
                    Height(1000),
                ]
            },
        },
    ]);
}
