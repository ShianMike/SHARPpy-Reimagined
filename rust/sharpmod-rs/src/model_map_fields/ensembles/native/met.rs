//! Met Office single-level files and NetCDF coordinate planes. The size
//! of an axis is validated by the reader before a byte range is decoded.
use super::*;
use sharpmod_weather::mogreps::Axis;

macro_rules! planes {
    ($rows:ident, None, $key:literal, $label:literal, $measure:ident, $group:ident, $first:literal, $q:expr) => {{
        const Q: Quantity=$q;
        $rows.push(scalar!($key,$label,$group,$measure,$first,Source::Met(Q,0)));
    }};
    ($rows:ident, $axis:ident, $key:literal, $label:literal, $measure:ident, $group:ident, $first:literal, $q:expr) => {{
        const Q: Quantity=Quantity{axis:Some(Axis::$axis),..$q};
        planes!(@levels $axis,$rows,$key,$label,$measure,$group,$first,Q);
    }};
    (@levels Pressure, $r:ident, $key:literal, $label:literal, $unit:ident, $group:ident, $start:literal, $q:ident) => {
        planes!(@expand $r,$key,$label,$unit,$group,$start,$q," mb",[1000,975,950,925,900,850,800,750,700,650,600,550,500,450,400,375,350,325,300,275,250,225,200,175,150,125,100,70,50,40,30,20,10]);
    };
    (@levels Height, $r:ident, $key:literal, $label:literal, $unit:ident, $group:ident, $start:literal, $q:ident) => {
        planes!(@expand $r,$key,$label,$unit,$group,$start,$q," m AGL",[5,10,20,30,50,75,100,150,200,250,300,400,500,600,700,800,1000,1250,1500,1750,2000,2250,2500,2750,3000,3250,3500,3750,4000,4500,5000,5500,6000]);
    };
    (@levels WetBulbPressure, $r:ident, $key:literal, $label:literal, $unit:ident, $group:ident, $start:literal, $q:ident) => {
        planes!(@expand $r,$key,$label,$unit,$group,$start,$q," mb",[850,700,500]);
    };
    (@levels Soil, $r:ident, $key:literal, $label:literal, $unit:ident, $group:ident, $start:literal, $q:ident) => {
        planes!(@expand $r,$key,$label,$unit,$group,$start,$q," mm deep",[50,225,675,2000]);
    };
    (@levels Threshold, $r:ident, $key:literal, $label:literal, $unit:ident, $group:ident, $start:literal, $q:ident) => {
        planes!(@expand $r,$key,$label,$unit,$group,$start,$q," m",[50,100,200,400,600,800,1000,1500,2000,5000,10000,20000,40000]);
    };
    (@levels Percentile, $r:ident, $key:literal, $label:literal, $unit:ident, $group:ident, $start:literal, $q:ident) => {
        planes!(@expand $r,$key,$label,$unit,$group,$start,$q,"",[1,10,50,90,99]);
    };
    (@expand $rows:ident,$key:literal,$label:literal,$measure:ident,$group:ident,$first:literal,$q:ident,$suffix:literal,[$($n:literal),+]) => {{
        const ITEMS:&[Product]=&[$(
            scalar!(concat!($key,"-",$n),concat!($label," ",$n,$suffix),$group,$measure,$first,Source::Met($q,$n))
        ),*];
        $rows.extend_from_slice(ITEMS);
    }};
}

macro_rules! files {
    ($rows:ident; $($axis:ident, $key:literal, $name:literal, $measure:ident, $group:ident, $first:literal,
        $file:literal, $var:literal, $unit:literal, $long:literal;)*)=>{
        $(planes!($rows, $axis, $key, $name, $measure, $group, $first,
            Quantity {file:$file, variable:$var, unit:$unit, long_name:$long, axis:None});)*
    }
}

pub(super) fn append(model: Model, rows: &mut Vec<Product>) {
    files! {rows;
    None, "hpbl", "Boundary Layer Depth", Height, SFC, 0,
        "boundary_layer_depth", "atmosphere_boundary_layer_thickness", "m", false;
    None, "cloud-1000ft", "Cloud Cover Below 1,000 ft ASL", Cover, MOIST, 0,
        "cloud_amount_below_1000ft_ASL", "cloud_area_fraction_assuming_only_consider_surface_to_1000_feet_asl", "1", true;
    None, "cloud-high", "High Cloud Cover", Cover, MOIST, 0,
        "cloud_amount_of_high_cloud", "high_type_cloud_area_fraction", "1", false;
    None, "cloud-low", "Low Cloud Cover", Cover, MOIST, 0,
        "cloud_amount_of_low_cloud", "low_type_cloud_area_fraction", "1", false;
    None, "cloud-mid", "Middle Cloud Cover", Cover, MOIST, 0,
        "cloud_amount_of_medium_cloud", "medium_type_cloud_area_fraction", "1", false;
    None, "cloud-total", "Total Cloud Cover", Cover, MOIST, 0,
        "cloud_amount_of_total_cloud", "cloud_area_fraction", "1", false;
    Height, "cloud-agl", "Cloud Fraction", Cover, MOIST, 0,
        "cloud_amount_on_height_levels", "cloud_volume_fraction_in_atmosphere_layer", "1", true;
    Pressure, "cloud", "Cloud Fraction", Cover, MOIST, 0,
        "cloud_amount_on_pressure_levels", "cloud_volume_fraction_in_atmosphere_layer", "1", true;
    None, "fog", "Fog Fraction at Screen Level", Cover, MOIST, 0,
        "fog_fraction_at_screen_level", "fog_area_fraction", "1", false;
    None, "freezing-level", "Freezing Level ASL", Height, WINTER, 0,
        "geopotential_height_at_freezing_level", "freezing_level_altitude", "m", false;
    None, "inflow-base", "Effective Inflow Base ASL", Height, STABILITY, 0,
        "height_ASL_at_base_of_convective_inflow", "altitude_at_base_of_effective_convective_inflow", "m", true;
    None, "cloud-base-25", "Cloud Base ASL Above 2.5 Oktas", Height, MOIST, 0,
        "height_ASL_at_cloud_base_where_cloud_cover_2p5_oktas", "cloud_base_altitude_assuming_only_consider_cloud_area_fraction_greater_than_2p5_oktas", "m", true;
    None, "cloud-base-45", "Cloud Base ASL Above 4.5 Oktas", Height, MOIST, 0,
        "height_ASL_at_cloud_base_where_cloud_cover_4p5_oktas", "cloud_base_altitude_assuming_only_consider_cloud_area_fraction_greater_than_4p5_oktas", "m", true;
    None, "ml-el", "Mixed-layer Equilibrium Level ASL", Height, STABILITY, 0,
        "height_ASL_at_mixed_layer_CAPE_equilibrium_level", "altitude_at_mixed_layer_atmosphere_convective_available_potential_energy_equilibrium_level", "m", true;
    None, "mu-el", "Most Unstable Equilibrium Level ASL", Height, STABILITY, 0,
        "height_ASL_at_most_unstable_CAPE_equilibrium_level", "altitude_at_most_unstable_atmosphere_convective_available_potential_energy_equilibrium_level", "m", true;
    None, "mu-init", "Most Unstable Initiation Level ASL", Height, STABILITY, 0,
        "height_ASL_at_most_unstable_CAPE_initiation_level", "altitude_at_most_unstable_atmosphere_convective_available_potential_energy_initiation_level", "m", true;
    None, "inflow-top", "Effective Inflow Top ASL", Height, STABILITY, 0,
        "height_ASL_at_top_of_convective_inflow", "altitude_at_top_of_effective_convective_inflow", "m", true;
    None, "wet-bulb-zero", "Wet Bulb Zero Height ASL", Height, WINTER, 0,
        "height_ASL_at_wet_bulb_freezing_level", "wet_bulb_freezing_level_altitude", "m", true;
    None, "terrain", "Terrain Height", Height, SFC, 0,
        "height_of_orography", "surface_altitude", "m", false;
    None, "land-mask", "Land Mask", Fraction, SFC, 0,
        "landsea_mask", "land_binary_mask", "1", false;
    None, "latent-heat", "Latent Heat Flux", Flux, ENERGY, 0,
        "latent_heat_flux_at_surface", "surface_upward_latent_heat_flux", "W m-2", false;
    Height, "pres-agl", "Air Pressure", SurfacePressure, AIR, 0,
        "pressure_on_height_levels", "air_pressure", "Pa", false;
    None, "lw-down", "Downward Longwave Flux", Flux, ENERGY, 0,
        "radiation_flux_in_longwave_downward_at_surface", "surface_downwelling_longwave_flux_in_air", "W m-2", false;
    None, "sw-diffuse-down", "Diffuse Downward Shortwave Flux", Flux, ENERGY, 0,
        "radiation_flux_in_shortwave_diffuse_downward_at_surface", "surface_diffusive_downwelling_shortwave_flux_in_air", "W m-2", true;
    None, "sw-direct-down", "Direct Downward Shortwave Flux", Flux, ENERGY, 0,
        "radiation_flux_in_shortwave_direct_downward_at_surface", "surface_direct_downwelling_shortwave_flux_in_air", "W m-2", false;
    None, "sw-net", "Net Shortwave Flux", Flux, ENERGY, 0,
        "radiation_flux_in_shortwave_net_at_surface", "net_downward_shortwave_flux_in_air", "W m-2", false;
    None, "sw-down", "Total Downward Shortwave Flux", Flux, ENERGY, 0,
        "radiation_flux_in_shortwave_total_downward_at_surface", "surface_downwelling_shortwave_flux_in_air", "W m-2", false;
    None, "uv-down", "Downward UV Flux", Flux, ENERGY, 0,
        "radiation_flux_in_uv_downward_at_surface", "surface_downwelling_ultraviolet_flux_in_air", "W m-2", true;
    None, "uv-up", "Upward UV Flux", Flux, ENERGY, 0,
        "radiation_flux_in_uv_upward_at_surface", "surface_upwelling_ultraviolet_flux_in_air", "W m-2", true;
    None, "rain-1h", "1-hour Rainfall", PrecipM, RAIN, 1,
        "rainfall_accumulation-PT01H", "thickness_of_rainfall_amount", "m", false;
    None, "rain-max-1h", "1-hour Maximum Rain Rate", RateM, RAIN, 1,
        "rainfall_rate_max-PT01H", "rainfall_rate", "m s-1", false;
    None, "prate-rain", "Rain Rate", RateM, RAIN, 0,
        "rainfall_rate", "rainfall_rate", "m s-1", false;
    Height, "rh-agl", "Relative Humidity", Fraction, AIR, 0,
        "relative_humidity_on_height_levels", "relative_humidity", "1", false;
    None, "sensible-heat", "Sensible Heat Flux", Flux, ENERGY, 0,
        "sensible_heat_flux_at_surface", "surface_upward_sensible_heat_flux", "W m-2", false;
    None, "snow-1h", "1-hour Snowfall Water Equivalent", PrecipM, WINTER, 1,
        "snowfall_accumulation-PT01H", "lwe_thickness_of_snowfall_amount", "m", false;
    None, "snow-max-1h", "1-hour Maximum Snowfall Rate", RateM, WINTER, 1,
        "snowfall_rate_max-PT01H", "lwe_snowfall_rate", "m s-1", false;
    None, "snow-water", "Snow Water Equivalent", PrecipM, WINTER, 0,
        "snow_depth_water_equivalent", "lwe_thickness_of_surface_snow_amount", "m", false;
    Soil, "soil-water", "Soil Water Concentration", Concentration, SFC, 0,
        "soil_mass_concentration_of_water_on_soil_levels", "mass_concentration_of_condensed_water_in_soil", "kg m-3", false;
    Soil, "tmp-soil", "Soil Temperature", Temp, SFC, 0,
        "soil_temperature_on_soil_levels", "soil_temperature", "K", false;
    None, "spfh-2m", "Specific Humidity at Screen Level", Specific, SFC, 0,
        "specific_humidity_at_screen_level", "specific_humidity", "kg kg-1", false;
    Height, "spfh-agl", "Specific Humidity", Specific, AIR, 0,
        "specific_humidity_on_height_levels", "specific_humidity", "kg kg-1", false;
    None, "tmp-max-1h", "1-hour Maximum Temperature at Screen Level", Temp, SFC, 1,
        "temperature_at_screen_level_max-PT01H", "air_temperature", "K", false;
    None, "tmp-min-1h", "1-hour Minimum Temperature at Screen Level", Temp, SFC, 1,
        "temperature_at_screen_level_min-PT01H", "air_temperature", "K", false;
    None, "tmp-sfc", "Surface Temperature", Temp, SFC, 0,
        "temperature_at_surface", "surface_temperature", "K", false;
    Height, "tmp-agl", "Temperature", Temp, AIR, 0,
        "temperature_on_height_levels", "air_temperature", "K", false;
    None, "visibility", "Visibility at Screen Level", Visibility, MOIST, 0,
        "visibility_at_screen_level", "visibility_in_air", "m", false;
    WetBulbPressure, "thetaw", "Wet Bulb Potential Temperature", DegreesK, AIR, 0,
        "wet_bulb_potential_temperature_on_pressure_levels", "wet_bulb_potential_temperature", "K", false;
    Height, "dir-agl", "Wind Direction", Direction, WIND, 0,
        "wind_direction_on_height_levels", "wind_from_direction", "degrees", false;
    None, "dir-10m", "10 m Wind Direction", Direction, WIND, 0,
        "wind_direction_at_10m", "wind_from_direction", "degrees", false;
    Pressure, "dir", "Wind Direction", Direction, WIND, 0,
        "wind_direction_on_pressure_levels", "wind_from_direction", "degrees", false;
    Pressure, "speed", "Wind Speed", Wind, WIND, 0,
        "wind_speed_on_pressure_levels", "wind_speed", "m s-1", false;
    None, "gust-max-1h", "1-hour Maximum 10 m Wind Gust", Wind, WIND, 1,
        "wind_gust_at_10m_max-PT01H", "wind_speed_of_gust", "m s-1", false;
    None, "wind-max-1h", "1-hour Maximum 10 m Wind Speed", Wind, WIND, 1,
        "wind_speed_at_10m_max-PT01H", "wind_speed", "m s-1", false;
    Height, "wind-agl", "Wind Speed", Wind, WIND, 0,
        "wind_speed_on_height_levels", "wind_speed", "m s-1", false;
    Height, "w-agl", "Vertical Velocity", Updraft, AIR, 0,
        "wind_vertical_velocity_on_height_levels", "upward_air_velocity", "m s-1", false;
    Pressure, "w", "Vertical Velocity", Updraft, AIR, 0,
        "wind_vertical_velocity_on_pressure_levels", "upward_air_velocity", "m s-1", false;
    None, "mucin", "Most Unstable CIN", Cin, STABILITY, 0,
        "CIN_most_unstable_below_500hPa", "atmosphere_convective_inhibition", "J kg-1", false;
    }
    if model == Mogreps {
        files! {rows;
        Height, "cloud-conv-agl", "Convective Cloud Fraction", Cover, MOIST, 0,
            "cloud_amount_of_convective_cloud_on_height_levels", "convective_cloud_area_fraction_in_atmosphere_layer", "1", false;
        Pressure, "cloud-conv", "Convective Cloud Fraction", Cover, MOIST, 0,
            "cloud_amount_of_convective_cloud_on_pressure_levels", "convective_cloud_area_fraction_in_atmosphere_layer", "1", false;
        None, "cloud-conv-total", "Convective Cloud Cover", Cover, MOIST, 0,
            "cloud_amount_of_total_convective_cloud", "convective_cloud_area_fraction", "1", false;
        None, "cloud-base-conv", "Convective Cloud Base Pressure", Pressure, MOIST, 0,
            "pressure_at_convective_cloud_base", "air_pressure_at_convective_cloud_base", "Pa", false;
        None, "cloud-top-conv", "Convective Cloud Top Pressure", Pressure, MOIST, 0,
            "pressure_at_convective_cloud_top", "air_pressure_at_convective_cloud_top", "Pa", false;
        None, "pres-trop", "Tropopause Pressure", Pressure, AIR, 0,
            "pressure_at_tropopause", "tropopause_air_pressure", "Pa", false;
        None, "lw-top", "Outgoing Longwave Flux at TOA", Flux, ENERGY, 0,
            "radiation_flux_in_longwave_outgoing_at_top_of_atmosphere", "toa_outgoing_longwave_flux", "W m-2", false;
        None, "rain-conv-1h", "1-hour Convective Rainfall", PrecipM, RAIN, 1,
            "rainfall_accumulation_from_convection-PT01H", "thickness_of_convective_rainfall_amount", "m", false;
        None, "rain-conv-max-1h", "1-hour Maximum Convective Rain Rate", RateM, RAIN, 1,
            "rainfall_rate_from_convection_max-PT01H", "convective_rainfall_rate", "m s-1", false;
        None, "rain-conv-rate", "Convective Rain Rate", RateM, RAIN, 0,
            "rainfall_rate_from_convection", "convective_rainfall_rate", "m s-1", false;
        None, "snow-conv-1h", "1-hour Convective Snowfall Water Equivalent", PrecipM, WINTER, 1,
            "snowfall_accumulation_from_convection-PT01H", "lwe_thickness_of_convective_snowfall_amount", "m", false;
        None, "snow-conv-max-1h", "1-hour Maximum Convective Snowfall Rate", RateM, WINTER, 1,
            "snowfall_rate_from_convection_max-PT01H", "lwe_convective_snowfall_rate", "m s-1", false;
        None, "snow-conv-rate", "Convective Snowfall Rate", RateM, WINTER, 0,
            "snowfall_rate_from_convection", "lwe_convective_snowfall_rate", "m s-1", false;
        None, "rain-3h", "3-hour Rainfall", PrecipM, RAIN, 1,
            "rainfall_accumulation-PT03H", "thickness_of_rainfall_amount", "m", false;
        None, "rain-conv-3h", "3-hour Convective Rainfall", PrecipM, RAIN, 1,
            "rainfall_accumulation_from_convection-PT03H", "thickness_of_convective_rainfall_amount", "m", false;
        None, "rain-conv-max-3h", "3-hour Maximum Convective Rain Rate", RateM, RAIN, 1,
            "rainfall_rate_from_convection_max-PT03H", "convective_rainfall_rate", "m s-1", false;
        None, "rain-max-3h", "3-hour Maximum Rain Rate", RateM, RAIN, 1,
            "rainfall_rate_max-PT03H", "rainfall_rate", "m s-1", false;
        None, "snow-3h", "3-hour Snowfall Water Equivalent", PrecipM, WINTER, 1,
            "snowfall_accumulation-PT03H", "lwe_thickness_of_snowfall_amount", "m", false;
        None, "snow-conv-3h", "3-hour Convective Snowfall Water Equivalent", PrecipM, WINTER, 1,
            "snowfall_accumulation_from_convection-PT03H", "lwe_thickness_of_convective_snowfall_amount", "m", false;
        None, "snow-conv-max-3h", "3-hour Maximum Convective Snowfall Rate", RateM, WINTER, 1,
            "snowfall_rate_from_convection_max-PT03H", "lwe_convective_snowfall_rate", "m s-1", false;
        None, "snow-max-3h", "3-hour Maximum Snowfall Rate", RateM, WINTER, 1,
            "snowfall_rate_max-PT03H", "lwe_snowfall_rate", "m s-1", false;
        None, "tmp-max-3h", "3-hour Maximum Temperature at Screen Level", Temp, SFC, 1,
            "temperature_at_screen_level_max-PT03H", "air_temperature", "K", false;
        None, "tmp-min-3h", "3-hour Minimum Temperature at Screen Level", Temp, SFC, 1,
            "temperature_at_screen_level_min-PT03H", "air_temperature", "K", false;
        None, "gust-max-3h", "3-hour Maximum 10 m Wind Gust", Wind, WIND, 1,
            "wind_gust_at_10m_max-PT03H", "wind_speed_of_gust", "m s-1", false;
        None, "wind-max-3h", "3-hour Maximum 10 m Wind Speed", Wind, WIND, 1,
            "wind_speed_at_10m_max-PT03H", "wind_speed", "m s-1", false;
            }
    } else {
        files! {rows;
        None, "evap-flux", "Evaporation Flux", Evaporation, ENERGY, 1,
            "evaporation_flux_at_surface", "water_evaporation_flux_from_soil", "kg m-2 s-1", false;
        None, "hail-1h", "1-hour Hail and Graupel Water Equivalent", PrecipM, CONVECTIVE, 1,
            "hail_fall_accumulation-PT01H", "lwe_thickness_of_graupel_and_hail_fall_amount", "m", true;
        None, "hail-15m", "15-minute Hail and Graupel Water Equivalent", PrecipM, CONVECTIVE, 1,
            "hail_fall_accumulation-PT15M", "lwe_thickness_of_graupel_and_hail_fall_amount", "m", true;
        None, "hail-max-1h", "1-hour Maximum Hail and Graupel Rate", RateM, CONVECTIVE, 1,
            "hail_fall_rate_max-PT01H", "lwe_graupel_and_hail_fall_rate", "m s-1", true;
        None, "hail-rate", "Hail and Graupel Rate", RateM, CONVECTIVE, 1,
            "hail_fall_rate", "lwe_graupel_and_hail_fall_rate", "m s-1", true;
        None, "lightning-1h", "1-hour Lightning Flash Density", Lightning, CONVECTIVE, 1,
            "lightning_flash_accumulation-PT01H", "number_of_lightning_flashes_per_unit_area", "m-2", true;
        None, "qpf-15m", "15-minute Precipitation", PrecipM, RAIN, 1,
            "precipitation_accumulation-PT15M", "lwe_thickness_of_precipitation_amount", "m", false;
        None, "rain-15m", "15-minute Rainfall", PrecipM, RAIN, 1,
            "rainfall_accumulation-PT15M", "thickness_of_rainfall_amount", "m", false;
        None, "snow-15m", "15-minute Snowfall Water Equivalent", PrecipM, WINTER, 1,
            "snowfall_accumulation-PT15M", "lwe_thickness_of_snowfall_amount", "m", false;
        Pressure, "refd", "Radar Reflectivity", Dbz, RADAR, 1,
            "total_radar_reflectivity_on_pressure_levels", "total_radar_reflectivity", "dBZ", true;
        Percentile, "visibility-p", "Visibility Percentile", Visibility, MOIST, 0,
            "visibility_at_screen_level_percentile", "visibility_in_air", "m", false;
        Threshold, "visibility-lt", "Probability of Visibility Below", Fraction, MOIST, 0,
            "visibility_at_screen_level_probability", "probability_of_visibility_in_air_below_threshold", "1", true;
            }
    }
}
