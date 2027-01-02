use super::super::parameters::Variable::{
    AirTemp, LevelQ, LevelRh, Native, Omega as Vertical, Pressure as Pres, U,
};
use super::{Model, Product};
use crate::model_map_fields::ensembles::pearp;
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) enum Measure {
    Temp,
    Direction,
    Evaporation,
    DegreesK,
    Pressure,
    Height,
    Depth,
    Metres,
    Wind,
    Component,
    Speed,
    Updraft,
    Omega,
    Fraction,
    Percent,
    Cloud,
    Cover,
    Visibility,
    Dbz,
    Cape,
    Cin,
    Srh,
    Energy,
    Vorticity,
    Specific,
    Water,
    Precip,
    PrecipM,
    Rate,
    RateM,
    Flux,
    FluxTotal,
    Soil,
    Concentration,
    SnowMass,
    Index,
    Area,
    Density,
    Seconds,
    Lightning,
    Stress,
    Divergence,
    Liquid,
    Icing,
    Pv,
    Ozone,
    OzoneColumn,
    Montgomery,
    Ventilation,
    Signed,
    TempDiff,
    SurfacePressure,
}
use Measure::*;

impl Measure {
    pub(crate) fn valid(self, x: f32) -> bool {
        if !x.is_finite() || x.abs() >= 1e19 {
            return false;
        }
        match self {
            Direction => (0. ..=360.).contains(&x),
            Temp | DegreesK => (80. ..=390.).contains(&x),
            Pressure | SurfacePressure => (0. ..=125000.).contains(&x),
            Percent | Cloud => (-0.5..=150.).contains(&x),
            Fraction | Cover => (-0.01..=1.01).contains(&x),
            Specific => (0. ..=0.15).contains(&x),
            Visibility => (0. ..=1e6).contains(&x),
            Wind | Speed => (0. ..=260.).contains(&x),
            Component => x.abs() <= 300.,
            Dbz => (-150. ..=140.).contains(&x),
            Water | Precip | PrecipM | Rate | RateM | SnowMass | Lightning => x >= -1e-7,
            Height => (-15000. ..=100000.).contains(&x),
            _ => true,
        }
    }
    pub(crate) fn convert(self, x: f32, h: u32) -> f32 {
        match self {
            Evaporation => x * 3600.,
            Temp => (x - 273.15) * 1.8 + 32.,
            Pressure | SurfacePressure => x * 0.01,

            Wind | Component => x * 1.9438445,
            Fraction | Cover => x * 100.,
            Specific => x * 1000.,
            PrecipM => x / 0.0254,
            Precip | SnowMass => x / 25.4,
            Rate => x * (3600. / 25.4),
            RateM => x * (3600. / 0.0254),
            FluxTotal => x / (h as f32 * 3600.),
            Visibility => x / 1000.,
            Lightning | Pv | Ozone | Liquid => x * 1e6,
            Vorticity => x * 1e5,
            Cin => -x.abs(),
            _ => x,
        }
    }

    pub(crate) fn palette<'py>(
        self,
        api: &Bound<'py, PyModule>,
    ) -> PyResult<(&'static str, Bound<'py, PyAny>)> {
        let (unit, steps, colors) = self.scale();
        let stops = PyTuple::new(api.py(), steps.into_iter().zip(colors))?;
        Ok((unit, api.getattr("Palette")?.call1((stops, unit))?))
    }

    fn scale(self) -> (&'static str, [f64; 7], [&'static str; 7]) {
        const HEAT: [&str; 7] = [
            "#523783", "#3a75b1", "#7cced3", "#eee9d3", "#efb059", "#c54d3c", "#7f1b46",
        ];
        const WATER: [&str; 7] = [
            "#734735", "#c48d52", "#e8ce9a", "#e1ece1", "#72bb9b", "#2d8c8e", "#264b79",
        ];
        const SKY: [&str; 7] = [
            "#192a40", "#284663", "#486584", "#7891a6", "#a3bac9", "#d1e4eb", "#fcfdff",
        ];
        const INTENSITY: [&str; 7] = [
            "#284560", "#37939b", "#8ac473", "#f2de75", "#f58a43", "#c33958", "#813b9f",
        ];
        let a = HEAT;
        let b = WATER;
        let c = SKY;
        let d = INTENSITY;
        match self {
            Direction => (
                "°",
                [0., 60., 120., 180., 240., 300., 360.],
                [
                    "#216db2", "#43bf99", "#b3c24e", "#f79b46", "#ca445c", "#915aba", "#216db2",
                ],
            ),
            Evaporation => ("mm/h", [-0.1, 0., 0.05, 0.1, 0.25, 0.5, 1.], b),
            Temp => ("°F", [-130., -80., -40., 0., 40., 80., 120.], a),
            DegreesK => ("K", [180., 225., 255., 280., 300., 330., 360.], a),
            Pressure => ("hPa", [0., 100., 250., 500., 700., 850., 1050.], a),
            SurfacePressure => ("hPa", [450., 700., 850., 950., 990., 1015., 1050.], a),
            Height => ("m", [-100., 0., 500., 1500., 3500., 7500., 15000.], d),

            Depth => ("m", [0., 0.02, 0.1, 0.3, 1., 2., 5.], b),
            Metres => ("m", [0., 0.5, 1., 5., 15., 50., 100.], b),
            Wind => ("kt", [0., 10., 25., 40., 65., 100., 150.], d),
            Component => ("kt", [-100., -60., -20., 0., 20., 60., 100.], a),
            Speed => ("m/s", [0., 0.1, 0.3, 0.5, 1., 2., 4.], d),
            Updraft => ("m/s", [-10., -3., -0.5, 0., 0.5, 3., 12.], a),
            Omega => ("Pa/s", [-4., -1., -0.3, 0., 0.3, 1., 4.], a),
            Percent | Fraction => ("%", [0., 10., 25., 50., 75., 90., 100.], b),
            Cover | Cloud => ("%", [0., 10., 25., 50., 75., 90., 100.], c),
            Visibility => (
                "km",
                [0., 0.2, 0.5, 1., 3., 10., 30.],
                [
                    "#972c55", "#df4e3c", "#f6a254", "#ece2b0", "#7cc7b0", "#398c99", "#27486d",
                ],
            ),
            Dbz => ("dBZ", [-10., 5., 20., 35., 45., 55., 70.], d),
            Cape => ("J/kg", [0., 100., 500., 1000., 2000., 3000., 5000.], d),
            Cin => ("J/kg", [-500., -250., -125., -75., -50., -25., 0.], a),
            Srh => ("m²/s²", [-300., -100., 0., 100., 200., 400., 750.], a),
            Energy => ("J/kg", [0., 0.5, 1., 3., 8., 20., 50.], d),
            Vorticity => ("10⁻⁵ s⁻¹", [-40., -20., -5., 0., 5., 20., 40.], a),
            Specific => ("g/kg", [0., 0.2, 1., 3., 6., 12., 20.], b),
            Water => ("kg/m²", [0., 0.05, 0.2, 0.5, 1., 5., 30.], b),
            Precip | PrecipM => ("in", [0., 0.01, 0.1, 0.25, 0.5, 1., 3.], d),
            Rate | RateM => ("in/h", [0., 0.01, 0.04, 0.15, 0.35, 0.75, 2.], d),
            Flux | FluxTotal => ("W/m²", [-400., -100., 0., 100., 300., 600., 1100.], a),
            Soil => ("m³/m³", [0., 0.05, 0.1, 0.2, 0.3, 0.45, 0.6], b),
            Concentration => ("kg/m³", [0., 50., 100., 180., 260., 350., 500.], b),
            SnowMass => ("in", [0., 0.05, 0.2, 0.4, 1., 2., 4.], b),
            Index => ("index", [0., 1., 2., 3., 5., 8., 10.], d),
            Area => ("m²/m²", [0., 0.5, 1., 2., 3., 5., 8.], b),
            Density => ("kg/m³", [0., 50., 100., 150., 250., 350., 500.], c),
            Seconds => ("s", [0., 900., 1800., 3600., 10800., 21600., 43200.], d),
            Lightning => ("flashes/km²", [0., 0.01, 0.05, 0.1, 0.25, 0.5, 1.], d),

            Stress => ("N/m²", [-1., -0.4, -0.1, 0., 0.1, 0.4, 1.], a),
            Divergence => ("s⁻¹", [-0.01, -0.003, -0.001, 0., 0.001, 0.003, 0.01], a),
            Liquid => ("mg/kg", [0., 0.5, 2., 10., 50., 200., 500.], d),
            Icing => ("index", [0., 0.1, 0.5, 1., 2., 3., 4.], d),
            Pv => ("PVU", [-5., -2., -0.5, 0., 0.5, 2., 5.], a),
            Ozone => ("mg/kg", [0., 0.05, 0.1, 0.2, 1., 5., 10.], d),
            OzoneColumn => ("DU", [150., 200., 250., 300., 350., 400., 500.], d),
            Montgomery => (
                "m²/s²",
                [
                    200000., 250000., 300000., 350000., 400000., 500000., 650000.,
                ],
                a,
            ),
            Ventilation => ("m²/s", [0., 1000., 2500., 5000., 10000., 20000., 40000.], d),
            Signed => ("index", [-10., -3., -1., 0., 1., 3., 10.], a),
            TempDiff => ("K", [-12., -6., -3., 0., 3., 6., 12.], a),
        }
    }
}

pub(in super::super) fn template(p: Product) -> &'static str {
    if p.accumulated_rate() {
        return if p.key == "prate-rain" {
            "prate"
        } else {
            p.key
        };
    }
    match p.inputs[0] {
        Native(_) | Vertical(_) | LevelQ(_) => "tmp-2m",
        U(1..) if p.inputs.len() == 2 => "wind-10m",
        _ => pearp::style::template(p),
    }
}

pub(in super::super) fn configure(
    model: Model,
    api: &Bound<'_, PyModule>,
    attrs: &Bound<'_, PyDict>,
    p: Product,
) -> PyResult<()> {
    if p.accumulated_rate() {
        let n = p.interval(model);
        let phase = match p.key {
            "prate-snow" => "Snowfall",
            "prate-rain" => "Rainfall",
            "prate-sleet" => "Sleet",
            "prate-frzr" => "Freezing Rain",
            "prate-ptype" => {
                attrs.set_item("thickness_interval", 6.)?;
                attrs.set_item(
                    "label",
                    "Precipitation Type, 3 h Average Rate, 1000–500 mb Thickness",
                )?;
                attrs.set_item("chip", "P-Type / 3 h Rate + Thick")?;
                return attrs.set_item("description","Dominant 3-hour liquid-equivalent rate from rain, snow, freezing rain and ice pellets, with MSLP and 1000–500 mb thickness.");
            }
            _ => "Precipitation",
        };
        attrs.set_item("label", format!("{n}-hour Mean {phase} Rate"))?;
        attrs.set_item("chip", format!("{n} h {phase} Rate"))?;
        return attrs.set_item(
            "description",
            format!("Mean liquid-equivalent rate during the preceding {n} hours."),
        );
    }
    let (category, name, measure) = match p.inputs[0] {
        Native(q) => (q.category, q.label.to_string(), q.measure),
        Vertical(l) => (
            "Upper Air",
            format!("{l} mb Vertical Velocity (Omega)"),
            Omega,
        ),
        LevelQ(l) if p.inputs.len() == 2 => {
            ("Upper Air", format!("{l} mb Relative Humidity"), Percent)
        }
        LevelQ(l) => ("Upper Air", format!("{l} mb Specific Humidity"), Specific),
        U(l @ 1..) if p.inputs.len() == 2 => ("Height and Wind", format!("{l} mb Wind"), Wind),
        AirTemp(l) if p.inputs.get(1) == Some(&LevelQ(l)) => {
            pearp::style::configure(api, attrs, p)?;
            return attrs.set_item(
                "description",
                format!("Dewpoint from specific humidity at {l} hPa, capped at air temperature."),
            );
        }
        AirTemp(_) | LevelRh(_) | Pres => return pearp::style::configure(api, attrs, p),
        _ => return Ok(()),
    };
    attrs.set_item("category", category)?;
    attrs.set_item("label", &name)?;
    attrs.set_item(
        "chip",
        if name.chars().count() <= 40 {
            name.clone()
        } else {
            name.chars().take(39).collect::<String>() + "…"
        },
    )?;
    let (unit, palette) = measure.palette(api)?;
    attrs.set_item("palette", palette)?;
    let detail = match p.inputs[0] {
        Native(q) if q.distribution() => " Published by ECCC from the 20 perturbed members.",
        Vertical(_) => " Negative values indicate ascent.",
        LevelQ(_) if p.inputs.len() == 2 => " Calculated from specific humidity and temperature.",
        _ => "",
    };
    attrs.set_item(
        "description",
        format!("{name} ({unit}) from {}.{detail}", model.label()),
    )
}
