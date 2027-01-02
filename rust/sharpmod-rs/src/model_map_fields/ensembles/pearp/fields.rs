//! Extra, explicitly identified GLOB025 messages. Some variables share
//! a GRIB parameter and level, but represent different time intervals.
use super::super::parameters::{Variable, Variable::*};
use PearpField::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PearpField {
    SkinTemp,
    Ground,
    SeaIce,
    SoilTemp,
    SurfaceWater,
    DeepWater,
    FlashDensity,
    CeilingPressure,
    LayerCape,
    Phase,
    PhaseType(Period),
    PhaseRate(u8),
    Temp(u16),
    Rh(u16),
    East(u16),
    North(u16),
    MinTemp,
    MaxTemp,
    Gust3,
    GustEast(u8),
    GustNorth(u8),
    ConvRain,
    ConvSnow,
    LargeRain,
    LargeSnow,
    SnowWater,
    Cloud(u8),
    Ceiling,
    CloudBase,
    CloudPressure(u8),
    Visibility(u8, u8),
    Boundary,
    Inhibition,
    PseudoTheta,
    Vorticity,
    TropopauseU(u16),
    TropopauseV(u16),
    TropopauseZ(u16),
    TropopauseTheta(u16),
    Freezing,
    WetBulb(u16),
    Liquid(u16),
    Ice(u16),
    Shortwave,
    Longwave,
    NetShortwave,
    NetLongwave,
    TopLongwave,
    Sensible,
    Latent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Period {
    Instant,
    Accumulation,
    Average(u8),
    Maximum(u8),
    Minimum(u8),
}

impl Period {
    pub(crate) fn for_var(var: Variable) -> Self {
        match var {
            Pe(
                ConvRain | LargeRain | ConvSnow | LargeSnow | FlashDensity | Shortwave | Longwave
                | NetShortwave | NetLongwave | TopLongwave | Sensible | Latent,
            ) => Self::Accumulation,
            Pe(GustEast(h) | GustNorth(h)) => Self::Maximum(h),
            Pe(MaxTemp) => Self::Maximum(3),
            Pe(MinTemp) => Self::Minimum(3),
            Pe(Visibility(_, h)) => Self::Minimum(h),
            Pe(Phase) => Self::Average(3),
            Pe(PhaseType(period)) => period,
            _ => Self::Instant,
        }
    }

    pub(crate) fn interval(self, hour: u32) -> Option<(u8, u32)> {
        match self {
            Self::Instant => None,
            Self::Accumulation => Some((1, hour)),
            Self::Average(h) => Some((0, u32::from(h))),
            Self::Maximum(h) => Some((2, u32::from(h))),
            Self::Minimum(h) => Some((3, u32::from(h))),
        }
    }
}

impl PearpField {
    pub(crate) fn discipline(self) -> u8 {
        match self {
            SeaIce => 10,
            SoilTemp | SurfaceWater | DeepWater => 2,
            _ => 0,
        }
    }

    pub(crate) fn descriptor(self) -> (u8, u8, u8, Option<u16>) {
        match self {
            SkinTemp => (0, 0, 1, None),
            Ground => (3, 6, 1, None),
            SeaIce => (2, 0, 101, None),
            SoilTemp => (3, 18, 106, None),
            SurfaceWater => (3, 193, 1, None),
            DeepWater => (3, 193, 106, None),
            FlashDensity => (17, 4, 1, None),
            CeilingPressure => (3, 0, 13, Some(50)),
            LayerCape => (7, 200, 1, None),
            Phase | PhaseType(_) => (1, 19, 1, None),
            PhaseRate(_) => unreachable!("phase rates use an interval and a phase mask"),
            Temp(h) => (0, 0, 103, Some(h)),
            Rh(h) => (1, 1, 103, Some(h)),
            East(h) => (2, 2, 103, Some(h)),
            North(h) => (2, 3, 103, Some(h)),
            MinTemp | MaxTemp => (0, 0, 103, Some(2)),
            GustEast(_) => (2, 23, 103, Some(10)),
            GustNorth(_) => (2, 24, 103, Some(10)),
            ConvRain => (1, 76, 1, None),
            ConvSnow => (1, 55, 1, None),
            LargeRain => (1, 77, 1, None),
            LargeSnow => (1, 56, 1, None),
            SnowWater => (1, 60, 1, None),
            Cloud(n) => (6, n, 1, None),
            Ceiling => (6, 13, 1, None),
            CloudBase => (6, 11, 1, None),
            CloudPressure(n) => (3, 0, n, None),
            Visibility(n, _) => (19, n, 1, None),
            Boundary => (3, 18, 1, None),
            Inhibition => (7, 7, 1, None),
            PseudoTheta => (0, 3, 100, Some(850)),
            Vorticity => (2, 10, 100, Some(850)),
            TropopauseU(v) => (2, 2, 109, Some(v)),
            TropopauseV(v) => (2, 3, 109, Some(v)),
            TropopauseZ(v) => (3, 4, 109, Some(v)),
            TropopauseTheta(v) => (0, 2, 109, Some(v)),
            Freezing => (3, 6, 197, Some(273)),
            WetBulb(t) => (3, 6, 198, Some(t)),
            Liquid(h) => (1, 83, 103, Some(h)),
            Ice(h) => (1, 84, 103, Some(h)),
            Shortwave => (4, 7, 1, None),
            Longwave => (5, 3, 1, None),
            NetShortwave => (4, 9, 1, None),
            NetLongwave => (5, 5, 1, None),
            TopLongwave => (5, 5, 8, None),
            Sensible => (0, 11, 1, None),
            Latent => (0, 10, 1, None),
            Gust3 => unreachable!("gust speed uses two components"),
        }
    }

    pub(crate) fn forecast_only(self) -> bool {
        matches!(
            self,
            Ceiling | CeilingPressure | CloudBase | CloudPressure(_) | Gust3
        ) || Period::for_var(Pe(self)) != Period::Instant
    }

    pub(crate) fn valid(self, value: f32) -> bool {
        match self {
            SkinTemp | Temp(_) | MinTemp | MaxTemp | SoilTemp => Temperature.valid(value),
            Ground => Terrain.valid(value),
            SeaIce => (0.0..=1.001).contains(&value),
            SurfaceWater | DeepWater => (0.0..=10000.).contains(&value),
            FlashDensity => (0.0..=100000.).contains(&value),
            Phase | PhaseType(_) => super::phase::category(value).is_some(),
            PhaseRate(_) => (0.0..=5000.).contains(&value),
            LayerCape => MixedCape.valid(value),
            Rh(_) | Cloud(_) => (0.0..=100.02).contains(&value),
            East(_) | North(_) | TropopauseU(_) | TropopauseV(_) | GustEast(_) | GustNorth(_) => {
                U(0).valid(value)
            }
            Gust3 => Gust.valid(value),
            ConvRain | ConvSnow | LargeRain | LargeSnow => Precipitation.valid(value),
            SnowWater => (0.0..=100_000.0).contains(&value),
            CloudPressure(_) | CeilingPressure => (1.0..=115_000.0).contains(&value),
            Ceiling | CloudBase | Visibility(_, _) | Boundary => (0.0..=30_000.0).contains(&value),
            Inhibition => (-10000.0..=0.0).contains(&value),
            PseudoTheta | TropopauseTheta(_) => (100.0..=600.0).contains(&value),
            Vorticity => value.abs() < 0.1,
            TropopauseZ(_) => (-50_000.0..=500_000.0).contains(&value),
            Freezing | WetBulb(_) => (-10_000.0..=30_000.0).contains(&value),
            Liquid(_) | Ice(_) => (0.0..=0.1).contains(&value),
            Shortwave | Longwave | NetShortwave | NetLongwave | TopLongwave | Sensible | Latent => {
                value.is_finite()
            }
        }
    }
}
