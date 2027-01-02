//! Fields which have a single native source plane. The descriptor lives with
//! the title and unit, so map discovery and decoding use the same inventory.
use super::{
    parameters::{Product, Variable},
    Model,
    Model::*,
};
use sharpmod_weather::mogreps::Quantity;

mod style;
pub(crate) use style::Measure;
pub(super) use style::{configure, template};
use Measure::*;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) enum Step {
    Instant,
    Accumulation,
    Mean,
    Minimum,
    Maximum,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) struct Surface(pub u8, pub i8, pub i32);

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) struct Grib {
    pub parameter: [u8; 3],
    pub first: Surface,
    pub second: Option<Surface>,
    pub step: Step,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) enum Source {
    Dwd(&'static str, &'static str, Grib),
    Distribution(&'static str, &'static str, Grib, u32, Statistic),
    Canada(&'static str, &'static str, Grib),
    Noaa(&'static str, &'static str, &'static str, Grib),
    Met(Quantity, u16),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) enum Statistic {
    Percentile(u8),
    Derived(u8),
    Threshold(u8, u32),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(crate) struct Field {
    pub source: Source,
    category: &'static str,
    label: &'static str,
    measure: Measure,
    first: u32,
}

impl Field {
    pub(crate) fn grib(self) -> Option<Grib> {
        match self.source {
            Source::Distribution(_, _, g, ..)
            | Source::Dwd(_, _, g)
            | Source::Canada(_, _, g)
            | Source::Noaa(_, _, _, g) => Some(g),
            Source::Met(..) => None,
        }
    }

    pub(crate) fn distribution(self) -> bool {
        matches!(self.source, Source::Distribution(..))
    }

    pub(super) fn naefs_gefs_only(self) -> bool {
        matches!(self.source, Source::Noaa(_, "ULWRF" | "TCDC", ..))
    }

    pub(super) fn direction(self) -> bool {
        self.measure == Direction
    }

    pub(super) fn nearest(self) -> bool {
        self.direction()
            || matches!(self.measure, Index | Icing)
            || matches!(self.source,Source::Met(q,_) if q.file=="landsea_mask")
            || matches!(self.source, Source::Noaa(_, "LAND", ..))
    }

    pub(super) fn coordinate(self) -> Option<u16> {
        if let Source::Met(Quantity { axis: Some(_), .. }, value) = self.source {
            Some(value)
        } else {
            None
        }
    }

    pub(super) fn first(self, model: Model) -> u32 {
        if self.distribution() {
            return self.first.max(3);
        }
        if model == Naefs {
            return 6;
        }
        if model == MogrepsUk
            && matches!(self.source,Source::Met(q,_) if !matches!(q.file,"cloud_amount_of_total_cloud"|"fog_fraction_at_screen_level"|"geopotential_height_at_freezing_level"|"height_ASL_at_cloud_base_where_cloud_cover_2p5_oktas"|"height_of_orography"|"landsea_mask"|"pressure_on_height_levels"|"specific_humidity_at_screen_level"|"temperature_on_height_levels"|"visibility_at_screen_level"|"wind_direction_on_height_levels"|"wind_direction_at_10m"|"wind_direction_on_pressure_levels"|"wind_speed_on_pressure_levels"|"wind_speed_on_height_levels"|"visibility_at_screen_level_percentile"|"visibility_at_screen_level_probability"))
        {
            return 1;
        }
        if model == Mogreps && matches!(self.source,Source::Met(q,_) if q.file.ends_with("-PT03H"))
        {
            135
        } else {
            self.first
        }
    }

    pub(super) fn available(self, model: Model, h: u32) -> bool {
        match self.source {
            Source::Distribution(_, _, g, hours, _) => match (g.step, hours) {
                (Step::Instant, _) | (Step::Accumulation, 3) => true,
                (Step::Accumulation, 48 | 72) => h.is_multiple_of(24),
                (Step::Accumulation, _) => h.is_multiple_of(6),
                _ => h.is_multiple_of(12),
            },
            Source::Dwd(
                "HSURF" | "HHL" | "FR_LAND" | "FR_LAKE" | "FR_ICE" | "DEPTH_LK" | "LAI" | "PLCOV"
                | "ROOTDP" | "SOILTYP",
                ..,
            ) => h == 0,
            Source::Dwd("TKE", ..) => h <= 36,
            Source::Dwd("ASWDIR_S", ..) if model == Icon => h.is_multiple_of(3),
            Source::Dwd("U" | "V", ..) if model == IconEu => h <= 51 || h.is_multiple_of(6),
            Source::Dwd("T" | "QV", ..) if model == IconEu => {
                h <= 51 || h.is_multiple_of(6) || h <= 78 && h.is_multiple_of(3)
            }
            Source::Met(q, _) if model == Mogreps && q.file.ends_with("-PT01H") => h <= 132,
            Source::Met(q, _) if q.file == "landsea_mask" => {
                if model == MogrepsUk {
                    h == 0
                } else {
                    h.is_multiple_of(3)
                }
            }
            Source::Met(q, _) if model == MogrepsUk && q.file == "height_of_orography" => h == 0,
            Source::Met(q, _)
                if model == MogrepsUk
                    && matches!(
                        q.file,
                        "radiation_flux_in_longwave_downward_at_surface"
                            | "radiation_flux_in_uv_downward_at_surface"
                            | "radiation_flux_in_uv_upward_at_surface"
                    ) =>
            {
                h < 126
            }
            Source::Noaa(..) if model == Naefs => h.is_multiple_of(6),
            _ => true,
        }
    }
    pub(super) fn valid(self, value: f32) -> bool {
        if self.distribution() && self.measure == Precip {
            return value.is_finite() && (-0.5..=5000.).contains(&value);
        }
        self.measure.valid(value)
    }
    pub(super) fn convert(self, x: f32, h: u32) -> f32 {
        if self.distribution() && self.measure == Precip && x.is_finite() {
            return self.measure.convert(x.max(0.), h);
        }
        self.measure.convert(x, h)
    }
}

const SFC: &str = "Surface";
const WIND: &str = "Height and Wind";
const AIR: &str = "Upper Air";
const MOIST: &str = "Clouds and Visibility";
const WINTER: &str = "Winter Weather";
const ENERGY: &str = "Energy Fluxes";
const RAIN: &str = "Precipitation";
const CONVECTIVE: &str = "Explicit Convective";
const STABILITY: &str = "Instability";
const RADAR: &str = "Radar";

macro_rules! scalar {
    ($key:expr,$label:expr,$category:expr,$unit:expr,$first:expr,$src:expr) => {
        Product {
            key: $key,
            inputs: &[Variable::Native(&Field {
                source: $src,
                category: $category,
                label: $label,
                measure: $unit,
                first: $first,
            })],
        }
    };
}

// Fixed-surface digits are exact GRIB scaled integers. Check both
// boundaries for layers sharing a name and statistical period.
macro_rules! grib {
    ([$d:expr,$c:expr,$n:expr],[$a:expr,$b:expr,$v:expr],$step:ident) => {
        Grib {
            parameter: [$d, $c, $n],
            first: Surface($a, $b, $v),
            second: None,
            step: Step::$step,
        }
    };
    ([$d:expr,$c:expr,$n:expr],[$a:expr,$b:expr,$v:expr,$l:expr,$s:expr,$z:expr],$step:ident) => {
        Grib {
            parameter: [$d, $c, $n],
            first: Surface($a, $b, $v),
            second: Some(Surface($l, $s, $z)),
            step: Step::$step,
        }
    };
}

mod canada;
mod distribution;
mod dwd;
mod gefs;
mod met;

pub(super) fn append(model: Model, rows: &mut Vec<Product>) {
    match model {
        Reps => {
            canada::append(rows);
            distribution::append(rows);
        }
        Icon | IconEu | IconD2 => dwd::append(model, rows),
        Gefs => gefs::append(rows),
        Naefs => {
            rows.extend_from_slice(gefs::EXTREMA);
            rows.extend_from_slice(gefs::GEFS_ONLY);
        }
        Mogreps | MogrepsUk => met::append(model, rows),
        _ => {}
    }
}
