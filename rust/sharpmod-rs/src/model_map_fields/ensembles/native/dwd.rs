//! DWD ICON EPS inventory. Pressure levels are shared with the other
//! ensembles. The native model coordinates here are **not** pressure.
use super::*;

const RAIN_CON: Product = scalar!(
    "rain-convective",
    "Convective Rainfall",
    RAIN,
    Precip,
    1,
    Source::Dwd("RAIN_CON", "", grib!([0, 1, 76], [1, 0, 0], Accumulation))
);
const RAIN_GSP: Product = scalar!(
    "rain-large-scale",
    "Large-scale Rainfall",
    RAIN,
    Precip,
    1,
    Source::Dwd("RAIN_GSP", "", grib!([0, 1, 77], [1, 0, 0], Accumulation))
);
const SNOW_CON: Product = scalar!(
    "snow-convective",
    "Convective Snowfall Water Equivalent",
    WINTER,
    Precip,
    1,
    Source::Dwd("SNOW_CON", "", grib!([0, 1, 55], [1, 0, 0], Accumulation))
);
const SNOW_GSP: Product = scalar!(
    "snow-large-scale",
    "Large-scale Snowfall Water Equivalent",
    WINTER,
    Precip,
    1,
    Source::Dwd("SNOW_GSP", "", grib!([0, 1, 56], [1, 0, 0], Accumulation))
);

macro_rules! fields {
    ($($id:literal, $path:literal, $key:literal, $name:literal, $group:ident, $unit:ident, $first:literal, $grib:expr;)*) => {
        &[$(scalar!($key, $name, $group, $unit, $first, Source::Dwd($id, $path, $grib))),*]
    };
}
const GLOBAL_EU: &[Product] = fields! {
    "SOBS_RAD", "", "sw-net-now", "Net Shortwave Flux", ENERGY, Flux, 0, grib!([0,4,9],[1,0,0],Instant);
    "THBS_RAD", "", "lw-net-now", "Net Longwave Flux", ENERGY, Flux, 0, grib!([0,5,5],[1,0,0],Instant);
};

const D2: &[Product] = fields! {
    "ALB_RAD", "", "albedo", "Surface Albedo", ENERGY, Percent, 0, grib!([0,19,1],[1,0,0],Instant);
    "ALHFL_S", "", "latent-heat", "Mean Latent Heat Flux", ENERGY, Flux, 1, grib!([0,0,10],[1,0,0],Mean);
    "ASHFL_S", "", "sensible-heat", "Mean Sensible Heat Flux", ENERGY, Flux, 1, grib!([0,0,11],[1,0,0],Mean);
    "ASOB_T", "", "sw-net-top", "Mean Net Shortwave Flux at TOA", ENERGY, Flux, 1, grib!([0,4,9],[8,0,0],Mean);
    "ASWDIFU_S", "", "sw-diffuse-up", "Mean Upward Diffuse Shortwave Flux", ENERGY, Flux, 1, grib!([0,4,8],[1,0,0],Mean);
    "ATHB_T", "", "lw-net-top", "Mean Net Longwave Flux at TOA", ENERGY, Flux, 1, grib!([0,5,5],[8,0,0],Mean);
    "CEILING", "", "ceiling", "Cloud Ceiling ASL", MOIST, Height, 0, grib!([0,6,13],[2,0,0,101,0,0],Instant);
    "CLCH", "", "cloud-high", "High Cloud Cover", MOIST, Cloud, 0, grib!([0,6,22],[100,0,0,100,0,40000],Instant);
    "CLCL", "", "cloud-low", "Low Cloud Cover", MOIST, Cloud, 0, grib!([0,6,22],[100,0,80000,1,0,0],Instant);
    "CLCM", "", "cloud-mid", "Middle Cloud Cover", MOIST, Cloud, 0, grib!([0,6,22],[100,0,40000,100,0,80000],Instant);
    "CLCT_MOD", "", "cloud-modified", "Modified Total Cloud Cover", MOIST, Cloud, 0, grib!([0,6,199],[1,0,0],Instant);
    "DBZ_850", "", "refd-850", "850 mb Reflectivity", RADAR, Dbz, 0, grib!([0,15,1],[1,0,0],Instant);
    "DBZ_CTMAX", "", "refc-max-1h", "1-hour Maximum Composite Reflectivity", RADAR, Dbz, 1, grib!([0,15,1],[1,0,0,8,0,0],Maximum);
    "DEPTH_LK", "", "lake-depth", "Lake Depth", SFC, Metres, 0, grib!([1,2,0],[1,0,0,162,0,0],Instant);
    "ECHOTOP", "lvt1/25/lv1/18/", "echo-top-18", "18 dBZ Echo Top Pressure, 15 min", RADAR, Pressure, 1, grib!([0,3,0],[25,0,18],Minimum);
    "FRESHSNW", "", "fresh-snow", "Fresh Snow Fraction", WINTER, Fraction, 0, grib!([0,1,203],[1,0,0],Instant);
    "FR_ICE", "", "sea-ice", "Sea Ice Fraction", WINTER, Fraction, 0, grib!([10,2,0],[1,0,0],Instant);
    "FR_LAKE", "", "lake-fraction", "Lake Fraction", SFC, Fraction, 0, grib!([1,2,2],[1,0,0],Instant);
    "GRAU_GSP", "", "graupel-total", "Graupel Water Equivalent", WINTER, Precip, 1, grib!([0,1,75],[1,0,0],Accumulation);
    "HBAS_SC", "", "cloud-base-sc", "Shallow Convective Cloud Base ASL", MOIST, Height, 0, grib!([0,6,192],[2,0,0,101,0,0],Instant);
    "HTOP_SC", "", "cloud-top-sc", "Shallow Convective Cloud Top ASL", MOIST, Height, 0, grib!([0,6,193],[3,0,0,101,0,0],Instant);
    "LAI", "", "leaf-area", "Leaf Area Index", SFC, Area, 0, grib!([2,0,28],[1,0,0],Instant);
    "LPI", "", "lightning-potential", "Lightning Potential Index", CONVECTIVE, Energy, 0, grib!([0,17,192],[1,0,0],Instant);
    "LPI_MAX", "", "lightning-max-1h", "1-hour Maximum Lightning Potential", CONVECTIVE, Energy, 1, grib!([0,17,192],[1,0,0],Maximum);
    "PLCOV", "", "vegetation", "Vegetation Fraction", SFC, Fraction, 0, grib!([2,0,4],[1,0,0],Instant);
    "QV_S", "", "spfh-sfc", "Surface Specific Humidity", SFC, Specific, 0, grib!([0,1,0],[1,0,0],Instant);
    "RHO_SNOW", "", "snow-density", "Snow Density", WINTER, Density, 0, grib!([0,1,61],[1,0,0],Instant);
    "ROOTDP", "", "root-depth", "Root Depth", SFC, Depth, 0, grib!([2,0,32],[1,0,0],Instant);
    "RUNOFF_G", "", "runoff-deep", "Subsurface Runoff", SFC, Water, 1, grib!([2,0,5],[106,1,1,106,0,1],Accumulation);
    "RUNOFF_S", "", "runoff", "Surface Runoff", SFC, Water, 1, grib!([2,0,5],[106,0,0,106,1,1],Accumulation);
    "SDI_2", "", "sdi-2", "Supercell Detection Index 2", CONVECTIVE, Signed, 0, grib!([0,7,193],[1,0,0],Instant);
    "SNOWC", "", "snow-cover", "Snow Cover", WINTER, Fraction, 0, grib!([0,1,42],[1,0,0],Instant);
    "SOILTYP", "", "soil-type", "Soil Type", SFC, Index, 0, grib!([2,3,196],[1,0,0],Instant);
    "TCOND10_MX", "", "condensate-cold-max", "Maximum Condensate Above −10°C, 1 h", CONVECTIVE, Water, 1, grib!([0,1,81],[20,2,26315,8,0,0],Maximum);
    "TCOND_MAX", "", "condensate-max", "1-hour Maximum Column Condensate", CONVECTIVE, Water, 1, grib!([0,1,81],[1,0,0,8,0,0],Maximum);
    "TMAX_2M", "", "tmp-max-period", "2 m Maximum Temperature, 6 h Block", SFC, Temp, 1, grib!([0,0,0],[103,0,2],Maximum);
    "TMIN_2M", "", "tmp-min-period", "2 m Minimum Temperature, 6 h Block", SFC, Temp, 1, grib!([0,0,0],[103,0,2],Minimum);
    "TQC", "", "cloud-water", "Column Cloud Water", MOIST, Water, 0, grib!([0,1,69],[1,0,0],Instant);
    "TQC_DIA", "", "cloud-water-diag", "Diagnostic Column Cloud Water", MOIST, Water, 0, grib!([0,1,215],[1,0,0],Instant);
    "TQG", "", "graupel-column", "Column Graupel", WINTER, Water, 0, grib!([0,1,74],[1,0,0],Instant);
    "TQI", "", "cloud-ice", "Column Cloud Ice", MOIST, Water, 0, grib!([0,1,70],[1,0,0],Instant);
    "TQI_DIA", "", "cloud-ice-diag", "Diagnostic Column Cloud Ice", MOIST, Water, 0, grib!([0,1,216],[1,0,0],Instant);
    "TQV_DIA", "", "pwat-diag", "Diagnostic Column Water Vapour", MOIST, Water, 0, grib!([0,1,214],[1,0,0],Instant);
    "TWATER", "", "water-column", "Total Column Water", MOIST, Water, 0, grib!([0,1,78],[1,0,0],Instant);
    "T_G", "", "tmp-sfc", "Ground Temperature", SFC, Temp, 0, grib!([0,0,0],[1,0,0],Instant);
    "T_SNOW", "", "tmp-snow", "Snow Temperature", WINTER, Temp, 0, grib!([0,0,18],[1,0,0],Instant);
    "UH_MAX", "", "uh-max", "2–8 km Maximum Updraft Helicity, 1 h", CONVECTIVE, Srh, 1, grib!([0,7,15],[102,0,2000,102,0,8000],Maximum);
    "VORW_CTMAX", "", "vorticity-max", "0–3 km Maximum Vertical Vorticity, 1 h", CONVECTIVE, Divergence, 1, grib!([0,2,206],[102,0,0,102,0,3000],Maximum);
    "W_CTMAX", "", "updraft-max", "0–10 km Maximum Updraft, 1 h", CONVECTIVE, Updraft, 1, grib!([0,2,207],[102,0,0,102,0,10000],Maximum);
    "W_I", "", "intercepted-water", "Canopy Water", SFC, Water, 0, grib!([2,0,13],[1,0,0],Instant);
    "W_SNOW", "", "snow-water", "Snow Water Equivalent", WINTER, SnowMass, 0, grib!([0,1,60],[1,0,0],Instant);
};

const GLOBAL_D2: &[Product] = fields! {
    "ASOB_S", "", "sw-net", "Mean Net Shortwave Flux", ENERGY, Flux, 1, grib!([0,4,9],[1,0,0],Mean);
};

const EU_D2: &[Product] = fields! {
    "ASWDIFD_S", "", "sw-diffuse-down", "Mean Downward Diffuse Shortwave Flux", ENERGY, Flux, 1, grib!([0,4,199],[1,0,0],Mean);
};

const ALL_DOMAINS: &[Product] = fields! {
    "ASWDIR_S", "", "sw-direct-down", "Mean Direct Shortwave Flux", ENERGY, Flux, 1, grib!([0,4,198],[1,0,0],Mean);
    "ATHB_S", "", "lw-net", "Mean Net Longwave Flux", ENERGY, Flux, 1, grib!([0,5,5],[1,0,0],Mean);
    "CLCT", "", "cloud-total", "Total Cloud Cover", MOIST, Cloud, 0, grib!([0,6,1],[1,0,0],Instant);
    "FR_LAND", "", "land-fraction", "Land Fraction", SFC, Fraction, 0, grib!([2,0,0],[1,0,0],Instant);
    "HSURF", "", "terrain", "Terrain Height", SFC, Height, 0, grib!([0,3,6],[1,0,0,101,0,0],Instant);
};

// Paths carry de-scaled metres while GRIB uses exact scaled integers.
const SOIL: &[Product] = fields! {
    "SMI", "lvt1/106/lv1/0.0/", "smi-0mm", "Soil Moisture Index, 0.0–0.01 m", SFC, Signed, 0, grib!([2,3,200],[106,0,0,106,2,1],Instant);
    "SMI", "lvt1/106/lv1/0.01/", "smi-10mm", "Soil Moisture Index, 0.01–0.03 m", SFC, Signed, 0, grib!([2,3,200],[106,2,1,106,2,3],Instant);
    "SMI", "lvt1/106/lv1/0.03/", "smi-30mm", "Soil Moisture Index, 0.03–0.09 m", SFC, Signed, 0, grib!([2,3,200],[106,2,3,106,2,9],Instant);
    "SMI", "lvt1/106/lv1/0.09/", "smi-90mm", "Soil Moisture Index, 0.09–0.27 m", SFC, Signed, 0, grib!([2,3,200],[106,2,9,106,2,27],Instant);
    "SMI", "lvt1/106/lv1/0.27/", "smi-270mm", "Soil Moisture Index, 0.27–0.81 m", SFC, Signed, 0, grib!([2,3,200],[106,2,27,106,2,81],Instant);
    "SMI", "lvt1/106/lv1/0.81/", "smi-810mm", "Soil Moisture Index, 0.81–2.43 m", SFC, Signed, 0, grib!([2,3,200],[106,2,81,106,2,243],Instant);
    "SMI", "lvt1/106/lv1/2.43/", "smi-2430mm", "Soil Moisture Index, 2.43–7.29 m", SFC, Signed, 0, grib!([2,3,200],[106,2,243,106,2,729],Instant);
    "SMI", "lvt1/106/lv1/7.29/", "smi-7290mm", "Soil Moisture Index, 7.29–21.87 m", SFC, Signed, 0, grib!([2,3,200],[106,2,729,106,2,2187],Instant);
    "T_SO", "lvt1/106/lv1/0.0/", "tmp-soil-0mm", "Soil Temperature, 0.0 m", SFC, Temp, 0, grib!([2,3,18],[106,0,0],Instant);
    "T_SO", "lvt1/106/lv1/0.005/", "tmp-soil-5mm", "Soil Temperature, 0.005 m", SFC, Temp, 0, grib!([2,3,18],[106,3,5],Instant);
    "T_SO", "lvt1/106/lv1/0.02/", "tmp-soil-20mm", "Soil Temperature, 0.02 m", SFC, Temp, 0, grib!([2,3,18],[106,2,2],Instant);
    "T_SO", "lvt1/106/lv1/0.06/", "tmp-soil-60mm", "Soil Temperature, 0.06 m", SFC, Temp, 0, grib!([2,3,18],[106,2,6],Instant);
    "T_SO", "lvt1/106/lv1/0.18/", "tmp-soil-180mm", "Soil Temperature, 0.18 m", SFC, Temp, 0, grib!([2,3,18],[106,2,18],Instant);
    "T_SO", "lvt1/106/lv1/0.54/", "tmp-soil-540mm", "Soil Temperature, 0.54 m", SFC, Temp, 0, grib!([2,3,18],[106,2,54],Instant);
    "T_SO", "lvt1/106/lv1/1.62/", "tmp-soil-1620mm", "Soil Temperature, 1.62 m", SFC, Temp, 0, grib!([2,3,18],[106,2,162],Instant);
    "T_SO", "lvt1/106/lv1/4.86/", "tmp-soil-4860mm", "Soil Temperature, 4.86 m", SFC, Temp, 0, grib!([2,3,18],[106,2,486],Instant);
    "T_SO", "lvt1/106/lv1/14.58/", "tmp-soil-14580mm", "Soil Temperature, 14.58 m", SFC, Temp, 0, grib!([2,3,18],[106,2,1458],Instant);
    "W_SO", "lvt1/106/lv1/0.0/", "water-soil-0mm", "Soil Water, 0.0–0.01 m", SFC, Water, 0, grib!([2,3,20],[106,0,0,106,2,1],Instant);
    "W_SO", "lvt1/106/lv1/0.01/", "water-soil-10mm", "Soil Water, 0.01–0.03 m", SFC, Water, 0, grib!([2,3,20],[106,2,1,106,2,3],Instant);
    "W_SO", "lvt1/106/lv1/0.03/", "water-soil-30mm", "Soil Water, 0.03–0.09 m", SFC, Water, 0, grib!([2,3,20],[106,2,3,106,2,9],Instant);
    "W_SO", "lvt1/106/lv1/0.09/", "water-soil-90mm", "Soil Water, 0.09–0.27 m", SFC, Water, 0, grib!([2,3,20],[106,2,9,106,2,27],Instant);
    "W_SO", "lvt1/106/lv1/0.27/", "water-soil-270mm", "Soil Water, 0.27–0.81 m", SFC, Water, 0, grib!([2,3,20],[106,2,27,106,2,81],Instant);
    "W_SO", "lvt1/106/lv1/0.81/", "water-soil-810mm", "Soil Water, 0.81–2.43 m", SFC, Water, 0, grib!([2,3,20],[106,2,81,106,2,243],Instant);
    "W_SO", "lvt1/106/lv1/2.43/", "water-soil-2430mm", "Soil Water, 2.43–7.29 m", SFC, Water, 0, grib!([2,3,20],[106,2,243,106,2,729],Instant);
    "W_SO", "lvt1/106/lv1/7.29/", "water-soil-7290mm", "Soil Water, 7.29–21.87 m", SFC, Water, 0, grib!([2,3,20],[106,2,729,106,2,2187],Instant);
    "W_SO_ICE", "lvt1/106/lv1/0.0/", "ice-soil-0mm", "Soil Ice, 0.0–0.01 m", SFC, Water, 0, grib!([2,3,22],[106,0,0,106,2,1],Instant);
    "W_SO_ICE", "lvt1/106/lv1/0.01/", "ice-soil-10mm", "Soil Ice, 0.01–0.03 m", SFC, Water, 0, grib!([2,3,22],[106,2,1,106,2,3],Instant);
    "W_SO_ICE", "lvt1/106/lv1/0.03/", "ice-soil-30mm", "Soil Ice, 0.03–0.09 m", SFC, Water, 0, grib!([2,3,22],[106,2,3,106,2,9],Instant);
    "W_SO_ICE", "lvt1/106/lv1/0.09/", "ice-soil-90mm", "Soil Ice, 0.09–0.27 m", SFC, Water, 0, grib!([2,3,22],[106,2,9,106,2,27],Instant);
    "W_SO_ICE", "lvt1/106/lv1/0.27/", "ice-soil-270mm", "Soil Ice, 0.27–0.81 m", SFC, Water, 0, grib!([2,3,22],[106,2,27,106,2,81],Instant);
    "W_SO_ICE", "lvt1/106/lv1/0.81/", "ice-soil-810mm", "Soil Ice, 0.81–2.43 m", SFC, Water, 0, grib!([2,3,22],[106,2,81,106,2,243],Instant);
    "W_SO_ICE", "lvt1/106/lv1/2.43/", "ice-soil-2430mm", "Soil Ice, 2.43–7.29 m", SFC, Water, 0, grib!([2,3,22],[106,2,243,106,2,729],Instant);
    "W_SO_ICE", "lvt1/106/lv1/7.29/", "ice-soil-7290mm", "Soil Ice, 7.29–21.87 m", SFC, Water, 0, grib!([2,3,22],[106,2,729,106,2,2187],Instant);
};

macro_rules! model_levels {
    ($id:literal, $key:literal, $label:literal, $group:ident, $unit:ident, $param:tt, [$($level:literal),+], $second:ident) => {{
        const FIELDS: &[Product] = &[$(
            scalar!(concat!($key, "-", $level), concat!($label," ",$level), $group, $unit, 0,
                Source::Dwd($id,concat!("lvt1/150/lv1/", $level, "/"),
                    model_levels!(@grib $param, $level, $second)))
        ),+];
        FIELDS
    }};
    (@grib $p:tt, $l:literal, above_sea) => { grib!($p,[150,0,$l,101,0,0],Instant) };
    (@grib $p:tt, $l:literal, interface) => { grib!($p,[150,0,$l],Instant) };
    (@grib $p:tt, $l:literal, layer) => { grib!($p,[150,0,$l,150,0,$l+1],Instant) };
}

macro_rules! boundary_layer {
    ($rows:ident, $lev:tt) => {{
        $rows.extend_from_slice(model_levels!(
            "T",
            "tmp-ml",
            "Temperature at Model Level",
            AIR,
            Temp,
            [0, 0, 0],
            $lev,
            layer
        ));
        $rows.extend_from_slice(model_levels!(
            "QV",
            "spfh-ml",
            "Specific Humidity at Model Level",
            AIR,
            Specific,
            [0, 1, 0],
            $lev,
            layer
        ));
        $rows.extend_from_slice(model_levels!(
            "U",
            "u-ml",
            "Zonal Wind at Model Level",
            WIND,
            Component,
            [0, 2, 2],
            $lev,
            layer
        ));
        $rows.extend_from_slice(model_levels!(
            "V",
            "v-ml",
            "Meridional Wind at Model Level",
            WIND,
            Component,
            [0, 2, 3],
            $lev,
            layer
        ));
    }};
}

pub(super) fn append(model: Model, rows: &mut Vec<Product>) {
    rows.extend_from_slice(ALL_DOMAINS);
    if model != IconD2 {
        rows.extend_from_slice(GLOBAL_EU);
    }
    if model != IconEu {
        rows.extend_from_slice(GLOBAL_D2);
    }
    if model != Icon {
        rows.extend_from_slice(EU_D2);
        rows.extend_from_slice(&[
            SNOW_CON,
            SNOW_GSP,
            Product {
                key: "prate-snow",
                inputs: const { &[SNOW_CON.inputs[0], SNOW_GSP.inputs[0]] },
            },
        ]);
    }
    match model {
        Icon => {
            rows.extend_from_slice(model_levels!(
                "HHL",
                "hhl",
                "Height of Model Interface",
                WIND,
                Height,
                [0, 3, 6],
                [
                    99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114,
                    115, 116, 117, 118, 119, 120, 121
                ],
                above_sea
            ));
            rows.extend_from_slice(model_levels!(
                "TKE",
                "tke",
                "Turbulent Kinetic Energy at Interface",
                AIR,
                Energy,
                [0, 19, 11],
                [99, 100, 101, 102, 103, 104],
                interface
            ));
        }
        IconEu => {
            rows.extend_from_slice(model_levels!(
                "HHL",
                "hhl",
                "Height of Model Interface",
                WIND,
                Height,
                [0, 3, 6],
                [72, 73, 74, 75],
                above_sea
            ));
            boundary_layer!(rows, [72, 73, 74]);
        }
        IconD2 => {
            rows.extend_from_slice(D2);
            rows.extend_from_slice(&[
                RAIN_CON,
                RAIN_GSP,
                Product {
                    key: "prate-rain",
                    inputs: const { &[RAIN_CON.inputs[0], RAIN_GSP.inputs[0]] },
                },
            ]);
            rows.extend_from_slice(SOIL);
            rows.extend_from_slice(model_levels!(
                "HHL",
                "hhl",
                "Height of Model Interface",
                WIND,
                Height,
                [0, 3, 6],
                [56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66],
                above_sea
            ));
            boundary_layer!(rows, [56, 57, 58, 59, 60, 61, 62, 63, 64, 65]);
        }
        _ => unreachable!(),
    }
}
