//! Native NOAA REFS fields in the reduced NOMADS streams. The weighted mean
//! and the individual RRFS members have different inventories and levels.
use super::*;
use crate::model_map_fields::ensembles::native::Measure::{self, *};

const CLOUD: &str = "Clouds and Visibility";
const WINTER: &str = "Winter Weather";
const WIND: &str = "Height and Wind";
const UPPER: &str = "Upper Air";
const SURFACE: &str = "Surface";
const ATM: &str = "entire atmosphere (considered as a single layer)";
const STORM: &str = "Explicit Convective";
const CONV: &str = "Instability";
const SUN: &str = "Energy Fluxes";
const PRECIP: &str = "Precipitation";

#[pyclass(frozen)]
struct Convert(Measure);

#[pymethods]
impl Convert {
    fn __call__<'py>(
        &self,
        py: Python<'py>,
        fields: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyArrayDyn<f32>>> {
        let input = fields
            .get_item("value")?
            .ok_or_else(|| PyKeyError::new_err("Missing REFS field"))?;
        let data: PyArrayLikeDyn<'_, f32, AllowTypeChange> = input.extract()?;
        let unit = self.0;
        let values = data.as_array().mapv(|x| {
            if unit.valid(x) {
                unit.convert(x, 1)
            } else {
                f32::NAN
            }
        });
        Ok(values.into_pyarray(py))
    }
}

struct Plane<'a> {
    key: &'a str,
    label: &'a str,
    category: &'static str,
    unit: Measure,
    tag: &'static str,
    level: &'a str,
    forecast: &'static str,
}

macro_rules! fields {
    ($( $key:literal, $label:literal, $group:ident, $unit:ident, $tag:literal, $level:expr $(, $step:literal)? ;)*) => {
        &[$(Plane{key:$key,label:$label,category:$group,unit:$unit,tag:$tag,level:$level,forecast:concat!($($step)?)}),*]
    }
}

const BOTH: &[Plane] = fields! {
    "terrain", "Terrain Height", SURFACE, Height, "HGT", "surface";
    "visibility", "Visibility", CLOUD, Visibility, "VIS", "surface";
    "cloud-low", "Low Cloud Cover", CLOUD, Cloud, "LCDC", "low cloud layer";
    "cloud-mid", "Middle Cloud Cover", CLOUD, Cloud, "MCDC", "middle cloud layer";
    "cloud-high", "High Cloud Cover", CLOUD, Cloud, "HCDC", "high cloud layer";
    "cloud-total", "Total Cloud Cover", CLOUD, Cloud, "TCDC", ATM;
};

const MEAN: &[Plane] = fields! {
    "wind-10m", "10 m Wind Speed", SURFACE, Wind, "WIND", "10 m above ground";
    "wind-80m", "80 m Wind Speed", WIND, Wind, "WIND", "80 m above ground";
    "wind-550", "550 mb Wind Speed", WIND, Wind, "WIND", "550 mb";
    "tmp-sfc", "Surface Temperature", SURFACE, Temp, "TMP", "surface";
    "water-soil", "Topsoil Moisture", SURFACE, Soil, "SOILW", "0-0 m below ground";
    "tmp-soil", "Topsoil Temperature", SURFACE, Temp, "TSOIL", "0-0 m below ground";
    "cape-90", "Lowest 90 mb CAPE", CONV, Cape, "CAPE", "90-0 mb above ground";
    "cape-180", "Lowest 180 mb CAPE", CONV, Cape, "CAPE", "180-0 mb above ground";
    "cin-90", "Lowest 90 mb CIN", CONV, Cin, "CIN", "90-0 mb above ground";
    "cin-180", "Lowest 180 mb CIN", CONV, Cin, "CIN", "180-0 mb above ground";
    "freezing-level", "Freezing Level Height", WINTER, Height, "HGT", "0C isotherm";
    "cloud-base", "Cloud Base Height", CLOUD, Height, "HGT", "cloud base";
    "ceiling", "Cloud Ceiling Height", CLOUD, Height, "HGT", "cloud ceiling";
    "dzdt-700", "700 mb Vertical Velocity", UPPER, Updraft, "DZDT", "700 mb";
    "dzdt-layer", "700–500 mb AGL Vertical Velocity", UPPER, Updraft, "DZDT", "700-500 mb above ground";
    "cat-snow", "Snow Frequency", WINTER, Fraction, "CSNOW", "surface";
    "cat-freezing", "Freezing Rain Frequency", WINTER, Fraction, "CFRZR", "surface";
    "cat-sleet", "Ice Pellet Frequency", WINTER, Fraction, "CICEP", "surface";
    "cat-rain", "Rain Frequency", PRECIP, Fraction, "CRAIN", "surface";
    "qpf-1h", "1 h Precipitation", PRECIP, Precip, "APCP", "surface", "* acc fcst";
};

// AOTK and WFIREPOT are all 9999 in the reduced member stream.
const MEMBER: &[Plane] = fields! {
    "pres-sfc", "Surface Pressure", SURFACE, SurfacePressure, "PRES", "surface";
    "ceiling", "Cloud Ceiling Height", CLOUD, Height, "CEIL", "cloud ceiling";
    "cloud-bl", "Boundary Layer Cloud Cover", CLOUD, Cloud, "TCDC", "boundary layer cloud layer";
    "cloud-total-1h", "1 h Mean Total Cloud Cover", CLOUD, Cloud, "TCDC", ATM, "ave fcst";
    "sw-down-instant", "Downward Shortwave Flux", SUN, Flux, "DSWRF", "surface";
    "sw-down", "1 h Mean Downward Shortwave Flux", SUN, Flux, "DSWRF", "surface", "ave fcst";
    "updraft-max", "1 h Maximum Updraft", STORM, Updraft, "MAXUVV", "100-1000 mb", "max fcst";
    "downdraft-max", "1 h Maximum Downdraft", STORM, Updraft, "MAXDVV", "100-1000 mb", "max fcst";
    "uh-min-0-3km", "1 h Minimum 0–3 km Updraft Helicity", STORM, Srh, "MNUPHL", "3000-0 m above ground", "min fcst";
    "uh-min-2-5km", "1 h Minimum 2–5 km Updraft Helicity", STORM, Srh, "MNUPHL", "5000-2000 m above ground", "min fcst";
    "rh-max-2m", "1 h Maximum 2 m Relative Humidity", SURFACE, Percent, "MAXRH", "2 m above ground", "max fcst";
    "rh-min-2m", "1 h Minimum 2 m Relative Humidity", SURFACE, Percent, "MINRH", "2 m above ground", "min fcst";
    "wind-max-10m", "1 h Maximum 10 m Wind Speed", SURFACE, Wind, "WIND", "10 m above ground", "max fcst";
    "snow-total", "Total Snowfall", WINTER, PrecipM, "ASNOW", "surface", "0-* acc fcst";
    "frozen-precip", "Frozen Precipitation Fraction", WINTER, Percent, "CPOFP", "surface";
    "cat-snow", "Categorical Snow", WINTER, Fraction, "CSNOW", "surface";
    "cat-sleet", "Categorical Ice Pellets", WINTER, Fraction, "CICEP", "surface";
    "cat-freezing", "Categorical Freezing Rain", WINTER, Fraction, "CFRZR", "surface";
    "cat-rain", "Categorical Rain", PRECIP, Fraction, "CRAIN", "surface";
};

impl Plane<'_> {
    fn product(&self, api: &Bound<'_, PyModule>, source: &str) -> PyResult<Py<PyAny>> {
        let py = api.py();
        let field = api.getattr("FieldSpec")?.call1((
            "value",
            source,
            self.tag,
            self.level,
            self.forecast,
        ))?;
        let options = PyDict::new(py);
        options.set_item("chip", self.label)?;
        options.set_item("max_hours", u32::from(!self.forecast.is_empty()))?;
        let (units, palette) = if self.key == "wind-10m" {
            ("kt", api.getattr("PALETTE_SURFACE_WIND")?)
        } else {
            self.unit.palette(api)?
        };
        options.set_item(
            "description",
            format!("{} ({units}) from NOAA {}.", self.label, self.tag),
        )?;
        let convert = Py::new(py, Convert(self.unit))?;
        Ok(api
            .getattr("HrrrProduct")?
            .call(
                (
                    self.key,
                    self.label,
                    self.category,
                    (field,),
                    convert,
                    palette,
                ),
                Some(&options),
            )?
            .unbind())
    }
}

pub(super) fn extend_catalogue(
    py: Python<'_>,
    model: &str,
    rows: &mut Vec<Py<PyAny>>,
) -> PyResult<()> {
    let mean = model == "refs";
    if !mean && !model.starts_with("refs-m") {
        return Ok(());
    }
    let api = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
    let palette = api
        .getattr("PRODUCTS")?
        .get_item("mslp")?
        .getattr("palette")?;
    rows.push(pressure_product(py, "MSLET", Some(palette.unbind()))?);
    for plane in BOTH.iter().chain(if mean { MEAN } else { MEMBER }) {
        rows.push(plane.product(&api, "sfc")?);
    }
    let levels: &[u16] = if mean {
        &[250, 500, 700, 850, 925]
    } else {
        &[
            250, 300, 400, 500, 600, 700, 750, 800, 850, 900, 925, 950, 975, 1000,
        ]
    };
    for &level in levels {
        if !matches!(level, 500 | 700 | 850) && (mean || level != 300) {
            rows.push(api.call_method1("_height_wind_product", (level,))?.unbind());
        }
        for (prefix, description, unit, tag, available) in [
            ("tmp", "Temperature", Temp, "TMP", true),
            (
                "rh",
                "Relative Humidity",
                Percent,
                "RH",
                !mean || level == 700,
            ),
            ("dpt", "Dewpoint", Temp, "DPT", !mean || level != 250),
            ("spfh", "Specific Humidity", Specific, "SPFH", !mean),
            ("absv", "Absolute Vorticity", Vorticity, "ABSV", !mean),
        ] {
            if available {
                let plane = Plane {
                    key: &format!("{prefix}-{level}"),
                    label: &format!("{level} mb {description}"),
                    category: UPPER,
                    unit,
                    tag,
                    level: &format!("{level} mb"),
                    forecast: "",
                };
                rows.push(plane.product(&api, "prs")?);
            }
        }
    }
    if !mean {
        for level in [80, 160, 320] {
            let spec = api.getattr("FieldSpec")?;
            let height = format!("{level} m above ground");
            let u = spec.call1(("u", "sfc", "UGRD", &height))?;
            let v = spec.call1(("v", "sfc", "VGRD", &height))?;
            let derive = api.call_method1("_magnitude", ("u", "v", api.getattr("ms_to_kt")?))?;
            let options = PyDict::new(py);
            options.set_item(
                "description",
                format!("{level} m wind speed in knots from the horizontal components."),
            )?;
            options.set_item("wind", true)?;
            options.set_item("chip", format!("{level} m Wind"))?;
            rows.push(
                api.getattr("HrrrProduct")?
                    .call(
                        (
                            format!("wind-{level}m"),
                            format!("{level} m Wind Speed"),
                            WIND,
                            (u, v),
                            derive,
                            api.getattr("PALETTE_SURFACE_WIND")?,
                        ),
                        Some(&options),
                    )?
                    .unbind(),
            );
        }
    }
    Ok(())
}
