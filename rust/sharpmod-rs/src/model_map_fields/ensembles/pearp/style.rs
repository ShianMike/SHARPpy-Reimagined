//! Native PEARP map metadata. Reuse the app's physical scales whenever the
//! quantity and units match, with cold-range scales for upper-air fields.
use super::super::parameters::{PearpField::*, Product, Variable::*};
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

pub(in super::super) fn template(p: Product) -> &'static str {
    match p.inputs[0] {
        Pressure | Height(50) if p.key != "thetae-2m" => "tmp-2m",
        AirTemp(_) if p.key != "lapse-700-500" => {
            if p.inputs.len() == 2 {
                "dpt-2m"
            } else {
                "tmp-2m"
            }
        }
        LevelRh(_) | Pe(Rh(_)) => "rh-2m",
        Pe(East(_) | TropopauseU(_)) => "wind-10m",
        Pe(Gust3) => "gust",
        Pe(Inhibition) => "sbcin",
        Pe(Phase) => p.key,
        Pe(LayerCape) => "mlcape",
        Pe(SnowWater) => "apcp",
        Pe(_) => "tmp-2m",
        Precipitation if p.key == "prate-rain" => "prate",
        Precipitation if !matches!(p.key, "prate" | "prate-snow") => "apcp",
        _ => p.key,
    }
}

const THERMAL: [&str; 9] = [
    "#473c85", "#3453a1", "#338ec0", "#71cfd0", "#dee8d7", "#eec677", "#e3874b", "#b84147",
    "#802153",
];
const MOIST: [&str; 9] = [
    "#775239", "#b48457", "#e3bb85", "#f1dbb4", "#dde7cf", "#a2d5bd", "#50b894", "#16857c",
    "#0f5467",
];
const CLOUD: [&str; 9] = [
    "#1c334b", "#344d66", "#526d86", "#738ba2", "#92a6b6", "#abbec9", "#c9d6dc", "#e0e8eb",
    "#ffffff",
];
const VISIBILITY: [&str; 9] = [
    "#9b285c", "#cc4a40", "#ec9347", "#efc96c", "#d3e5a2", "#72c6aa", "#3a9598", "#32718b",
    "#233f64",
];

pub(in super::super) fn configure(
    api: &Bound<'_, PyModule>,
    attrs: &Bound<'_, PyDict>,
    p: Product,
) -> PyResult<()> {
    let scale = |unit: &str, values: [f64; 9], colors: [&str; 9]| {
        let stops = PyTuple::new(api.py(), values.into_iter().zip(colors))?;
        attrs.set_item("palette", api.getattr("Palette")?.call1((stops, unit))?)
    };
    let caption = |category: &str, label: &str, chip: &str, description: &str| -> PyResult<()> {
        attrs.set_item("category", category)?;
        attrs.set_item("label", label)?;
        attrs.set_item("chip", chip)?;
        attrs.set_item("description", description)
    };
    let upper = "Upper Air";
    let clouds = "Clouds and Visibility";
    let sfc = "Surface";
    let winter = "Winter Weather";
    let precip = "Precipitation";
    let wind = "Height and Wind";
    let first = p.inputs[0];
    match first {
        AirTemp(level) if p.key != "lapse-700-500" => {
            let dew = p.inputs.len() == 2;
            let (name, abbr) = if dew {
                ("Dewpoint", "Dewpt")
            } else {
                ("Temperature", "Temp")
            };
            // The surface scales hide cold grid points at altitude.
            let stops = if dew {
                [-180., -145., -110., -75., -40., -5., 25., 55., 85.]
            } else if level <= 400 {
                [-140., -120., -100., -80., -60., -40., -20., 0., 20.]
            } else {
                [-100., -70., -40., -10., 20., 50., 75., 100., 125.]
            };
            scale("°F", stops, if dew { MOIST } else { THERMAL })?;
            caption(
                upper,
                &format!("{level} mb {name}"),
                &format!("{level} mb {abbr}"),
                &if dew {
                    format!("Dewpoint from temperature and relative humidity at {level} hPa.")
                } else {
                    format!("Air temperature at {level} hPa.")
                },
            )
        }
        LevelRh(level) => caption(
            upper,
            &format!("{level} mb Relative Humidity"),
            &format!("{level} mb RH"),
            &format!("Relative humidity at {level} hPa."),
        ),
        Pressure if p.key != "thetae-2m" => {
            scale(
                "hPa",
                [450., 550., 650., 750., 850., 925., 975., 1010., 1050.],
                THERMAL,
            )?;
            caption(
                sfc,
                "Surface Pressure",
                "Sfc Pres",
                "Pressure at the model surface, including terrain effects.",
            )
        }
        Height(50) => {
            scale(
                "dam",
                [
                    1850., 1900., 1930., 1960., 1990., 2020., 2050., 2080., 2120.,
                ],
                THERMAL,
            )?;
            caption(
                upper,
                "50 mb Geopotential Height",
                "50 mb Hgt",
                "Height of the 50 hPa pressure surface in decametres.",
            )
        }
        Pe(SoilTemp) => caption(
            sfc,
            "10 cm Soil Temperature",
            "10 cm Soil",
            "Soil temperature 10 cm below ground.",
        ),
        Pe(Ground) => {
            scale(
                "m",
                [-500., 0., 100., 300., 600., 1000., 1800., 3500., 7000.],
                THERMAL,
            )?;
            caption(
                sfc,
                "Terrain Height",
                "Terrain",
                "Surface elevation in the analysis.",
            )
        }
        Pe(SeaIce) => {
            scale("%", [0., 10., 25., 40., 50., 60., 75., 90., 100.], CLOUD)?;
            caption(
                winter,
                "Sea Ice Cover",
                "Sea Ice",
                "Fraction of each grid cell covered by sea ice in the analysis.",
            )
        }
        Pe(SurfaceWater) => {
            scale("kg/m²", [0., 0.5, 1., 1.5, 2., 3., 4., 6., 10.], MOIST)?;
            caption(
                sfc,
                "Surface Soil Water",
                "Sfc Soil Water",
                "Liquid water in the model's surface soil reservoir.",
            )
        }
        Pe(DeepWater) => {
            scale(
                "kg/m²",
                [0., 100., 200., 350., 500., 650., 800., 1000., 1500.],
                MOIST,
            )?;
            caption(
                sfc,
                "Deep Soil Water",
                "Deep Soil Water",
                "Liquid water in the deep soil reservoir (2.5 m level).",
            )
        }
        Pe(FlashDensity) => {
            scale(
                "km⁻²",
                [0., 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1., 5.],
                THERMAL,
            )?;
            caption(
                "Explicit Convective",
                "Total Lightning Flash Density",
                "Flash Density",
                "Accumulated flash density since the start of the run.",
            )
        }
        Pe(LayerCape) => caption(
            "Instability",
            "Mixed Layer CAPE",
            "MLCAPE",
            "Météo-France mixed-layer CAPE for the surface to 5,500 m layer.",
        ),
        Pe(CeilingPressure) => {
            scale(
                "hPa",
                [100., 200., 300., 400., 500., 650., 800., 925., 1050.],
                THERMAL,
            )?;
            caption(
                clouds,
                "Cloud Ceiling Pressure",
                "Ceiling Pres",
                "Pressure at the cloud base for 50% coverage. Zero pressure is masked.",
            )
        }
        Pe(PhaseType(period)) => {
            use super::fields::Period;
            let opts = PyDict::new(api.py());
            opts.set_item("stepped", true)?;
            opts.set_item("display", "fixed")?;
            opts.set_item("floor", 0.5)?;
            let types = super::phase::TYPES
                .iter()
                .skip(1)
                .map(|&(id, c)| (f64::from(id) - 0.5, c));
            let stops = PyTuple::new(api.py(), types)?;
            attrs.set_item(
                "palette",
                api.getattr("Palette")?
                    .call((stops, "PEARP type"), Some(&opts))?,
            )?;
            attrs.set_item(
                "caveat",
                "Most likely is the most frequent type among all 35 members, \
                    including dry. Ties are left blank.",
            )?;
            let (title, h) = match period {
                Period::Average(n) => ("Dominant", n),
                Period::Maximum(n) => ("Maximum", n),
                _ => unreachable!("PEARP precipitation period"),
            };
            caption(
                precip,
                &format!("{h}-hour {title} Precipitation Type"),
                &format!("{h} h {title} Type"),
                &format!(
                    "{title} precipitation type reported by Météo-France during \
                    the preceding {h} h."
                ),
            )
        }
        Pe(Phase) => {
            attrs.set_item(
                "caveat",
                "Rate for the member’s reported type over three hours. Mixed \
                    rain and snow, graupel and hail are separate in the native \
                    type map. The mean uses all 35 members.",
            )?;
            match p.key {
                "prate-frzr" => caption(
                    winter,
                    "3-hour Mean Freezing Rain Rate",
                    "3 h Frz Rain",
                    "Total liquid-equivalent rate for freezing rain or freezing \
                    drizzle (WMO 3 or 12).",
                ),
                "prate-sleet" => caption(
                    winter,
                    "3-hour Mean Sleet Rate",
                    "3 h Sleet",
                    "Total liquid-equivalent rate for ice pellets (WMO 8).",
                ),
                _ => {
                    attrs.set_item("thickness_interval", 6.)?;
                    caption(
                        precip,
                        "Precipitation Type, 3 h Average Rate, 1000–500 mb Thickness",
                        "P-Type / 3 h Rate + Thick",
                        "Rate of the dominant classified phase, with sea-level \
                    pressure and 1000–500 mb thickness. The mean compares the \
                    member-mean contributions of each phase.",
                    )
                }
            }
        }
        Pe(SkinTemp) => caption(
            sfc,
            "Surface Temperature",
            "Skin Temp",
            "Temperature of the model surface.",
        ),
        Pe(MinTemp) => caption(
            sfc,
            "3-hour Minimum 2 m Temperature",
            "3 h Min",
            "Lowest 2 m temperature over the preceding three hours.",
        ),
        Pe(MaxTemp) => caption(
            sfc,
            "3-hour Maximum 2 m Temperature",
            "3 h Max",
            "Highest 2 m temperature over the preceding three hours.",
        ),
        Pe(Temp(h)) => caption(
            sfc,
            &format!("{h} m AGL Temperature"),
            &format!("{h} m Temp"),
            &format!("Air temperature {h} m above ground."),
        ),
        Pe(Rh(h)) => caption(
            sfc,
            &format!("{h} m AGL Relative Humidity"),
            &format!("{h} m RH"),
            &format!("Relative humidity {h} m above ground."),
        ),
        Pe(East(h)) => caption(
            wind,
            &format!("{h} m Wind Speed"),
            &format!("{h} m Wind"),
            &format!("Wind speed {h} m above ground. The mean uses the mean vector."),
        ),
        Gust => caption(
            sfc,
            "1-hour Wind Gust",
            "1 h Gust",
            "Magnitude of the 10 m gust vector over the preceding hour. \
                    Gust speeds are averaged across members.",
        ),
        Pe(Gust3) => caption(
            sfc,
            "3-hour Wind Gust",
            "3 h Gust",
            "Magnitude of the 10 m gust vector over the preceding three \
                    hours. Gust speeds are averaged across members.",
        ),
        Pe(Inhibition) => caption(
            "Instability",
            "Convective Inhibition",
            "CIN",
            "Météo-France CIN for the surface to 5,500 m layer.",
        ),
        UnstableCape => caption(
            "Instability",
            "Most Unstable CAPE",
            "MUCAPE",
            "CAPE of the most unstable parcel in the lowest 3 km.",
        ),
        Pe(SnowWater) => caption(
            winter,
            "Snow Water Equivalent",
            "SWE",
            "Liquid equivalent of the snowpack on the ground.",
        ),
        Pe(Cloud(n)) => {
            let layer = match n {
                1 => "Total",
                2 => "Convective",
                3 => "Low",
                4 => "Mid-level",
                _ => "High",
            };
            scale("%", [0., 10., 25., 40., 50., 60., 75., 90., 100.], CLOUD)?;
            caption(
                clouds,
                &format!("{layer} Cloud Cover"),
                &format!("{layer} Cloud"),
                "Cloud cover as a percentage of the grid cell.",
            )
        }
        Pe(Visibility(n, h)) => {
            scale("km", [0., 0.2, 0.5, 1., 2., 4., 8., 12., 20.], VISIBILITY)?;
            if n == 0 {
                caption(
                    clouds,
                    &format!("{h}-hour Minimum Visibility"),
                    &format!("{h} h Min Vis"),
                    "Minimum horizontal visibility over the indicated interval.",
                )
            } else {
                caption(
                    clouds,
                    &format!("{h}-hour Hydrometeor Visibility"),
                    &format!("{h} h Hydro Vis"),
                    "Minimum visibility due to hydrometeors over the indicated interval.",
                )
            }
        }
        Pe(CloudBase | Ceiling) => {
            scale(
                "m",
                [0., 100., 200., 300., 500., 1000., 2000., 5000., 20000.],
                VISIBILITY,
            )?;
            if first == Pe(CloudBase) {
                caption(
                    clouds,
                    "Cloud Base Height",
                    "Cloud Base",
                    "Model cloud base height in metres.",
                )
            } else {
                caption(
                    clouds,
                    "Cloud Ceiling",
                    "Ceiling",
                    "Model ceiling height in metres.",
                )
            }
        }
        Pe(CloudPressure(n)) => {
            let name = match n {
                2 => "Cloud Base",
                3 => "Cloud Top",
                _ => "Cumulonimbus Top",
            };
            scale(
                "hPa",
                [100., 200., 300., 400., 500., 650., 800., 925., 1050.],
                THERMAL,
            )?;
            caption(
                clouds,
                &format!("{name} Pressure"),
                name,
                "Pressure at the indicated cloud boundary. Zero pressure is masked.",
            )
        }
        Pe(Ice(h) | Liquid(h)) => {
            let phase = if first == Pe(Ice(h)) {
                "Ice"
            } else {
                "Liquid Water"
            };
            scale(
                "g/kg",
                [0., 0.005, 0.01, 0.025, 0.05, 0.1, 0.2, 0.4, 0.8],
                CLOUD,
            )?;
            caption(
                clouds,
                &format!("{h} m Cloud {phase}"),
                &format!("{h} m {phase}"),
                &format!(
                    "Specific cloud water content in the {} phase {h} m above ground.",
                    if first == Pe(Ice(h)) { "ice" } else { "liquid" }
                ),
            )
        }
        Pe(Boundary) => {
            scale(
                "m",
                [0., 100., 250., 500., 1000., 1500., 2000., 3000., 5000.],
                THERMAL,
            )?;
            caption(
                sfc,
                "Boundary Layer Height",
                "PBL Height",
                "Depth of the atmospheric boundary layer above ground.",
            )
        }
        Pe(Freezing | WetBulb(_)) => {
            scale(
                "m",
                [0., 250., 500., 750., 1000., 1500., 2500., 4000., 6000.],
                THERMAL,
            )?;
            match first {
                Pe(Freezing) => caption(
                    winter,
                    "Freezing Level",
                    "0 °C Level",
                    "Geometric height of the 0 °C isotherm.",
                ),
                Pe(WetBulb(273)) => caption(
                    winter,
                    "Wet-bulb Zero Level",
                    "Wet-bulb 0°",
                    "Height of the 0 °C wet-bulb potential temperature surface.",
                ),
                _ => caption(
                    winter,
                    "Wet-bulb 1 °C Level",
                    "Wet-bulb 1°",
                    "Height of the 1 °C wet-bulb potential temperature surface.",
                ),
            }
        }
        Pe(PseudoTheta) => {
            scale(
                "K",
                [235., 245., 255., 265., 275., 285., 295., 305., 315.],
                THERMAL,
            )?;
            caption(
                upper,
                "850 mb Pseudo-adiabatic Potential Temperature",
                "850 mb PAPT",
                "Pseudo-adiabatic potential temperature at 850 hPa.",
            )
        }
        Pe(Vorticity) => {
            scale(
                "10⁻⁵ s⁻¹",
                [-50., -30., -20., -10., 0., 10., 20., 30., 50.],
                THERMAL,
            )?;
            caption(
                upper,
                "850 mb Absolute Vorticity",
                "850 mb Vort",
                "Vertical component of absolute vorticity at 850 hPa.",
            )
        }
        Pe(TropopauseU(v) | TropopauseZ(v) | TropopauseTheta(v)) => {
            let pv = if v == 1500 { "1.5 PVU" } else { "2 PVU" };
            let (name, chip) = match first {
                Pe(TropopauseU(_)) => ("Wind Speed", "Wind"),
                Pe(TropopauseZ(_)) => {
                    scale(
                        "dam",
                        [0., 300., 600., 800., 1000., 1200., 1400., 1600., 1900.],
                        THERMAL,
                    )?;
                    ("Geopotential Height", "Hgt")
                }
                _ => {
                    scale(
                        "K",
                        [235., 260., 285., 310., 335., 360., 385., 410., 435.],
                        THERMAL,
                    )?;
                    ("Potential Temperature", "Theta")
                }
            };
            caption(
                upper,
                &format!("{pv} {name}"),
                &format!("{pv} {chip}"),
                &format!("{name} on the {pv} potential vorticity surface."),
            )
        }
        Pe(Shortwave | Longwave | NetShortwave | NetLongwave | TopLongwave | Sensible | Latent) => {
            let (label, chip) = match first {
                Pe(Shortwave) => ("Downward Shortwave Radiation", "SW Down"),
                Pe(Longwave) => ("Downward Longwave Radiation", "LW Down"),
                Pe(NetShortwave) => ("Net Shortwave Radiation", "Net SW"),
                Pe(NetLongwave) => ("Net Longwave Radiation", "Net LW"),
                Pe(TopLongwave) => ("Top of Atmosphere Net Longwave", "TOA Net LW"),
                Pe(Sensible) => ("Sensible Heat Flux", "Sensible Heat"),
                _ => ("Latent Heat Flux", "Latent Heat"),
            };
            scale(
                "W/m²",
                [-600., -350., -200., -75., 0., 100., 300., 600., 1100.],
                THERMAL,
            )?;
            caption(
                "Energy Fluxes",
                label,
                chip,
                "Mean flux since the forecast run began, calculated from \
                    integrated energy.",
            )
        }
        Precipitation => match p.key {
            "prate" => caption(
                precip,
                "3-hour Mean Precipitation Rate",
                "3 h Rate",
                "Liquid-equivalent rain and snow over the last three hours, \
                    divided by three.",
            ),
            "prate-snow" => caption(
                winter,
                "3-hour Mean Snowfall Rate",
                "3 h Snow Rate",
                "Mean liquid-equivalent snowfall rate over the preceding three hours.",
            ),
            "prate-rain" => caption(
                precip,
                "3-hour Mean Rain Rate",
                "3 h Rain Rate",
                "Mean liquid rain rate over the preceding three hours.",
            ),
            "rain-total" => caption(
                precip,
                "Total Rainfall",
                "Rain",
                "Accumulated liquid rain since the run began.",
            ),
            "snow-total" => caption(
                winter,
                "Total Snowfall Water Equivalent",
                "Snowfall WE",
                "Accumulated snowfall since the run began, expressed as liquid water.",
            ),
            "rain-convective" => caption(
                precip,
                "Convective Rainfall",
                "Conv Rain",
                "Accumulated convective rainfall since the run began.",
            ),
            "rain-large-scale" => caption(
                precip,
                "Large-scale Rainfall",
                "Large-scale Rain",
                "Accumulated large-scale rainfall since the run began.",
            ),
            "snow-convective" => caption(
                winter,
                "Convective Snowfall Water Equivalent",
                "Conv Snow WE",
                "Liquid equivalent of accumulated convective snowfall.",
            ),
            "snow-large-scale" => caption(
                winter,
                "Large-scale Snowfall Water Equivalent",
                "Large-scale Snow WE",
                "Liquid equivalent of accumulated large-scale snowfall.",
            ),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}
