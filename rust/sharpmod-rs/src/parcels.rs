//! Coarse-grained undiluted parcel and downdraft diagnostics.
//!
//! This is a Rust translation of the thermodynamic and parcel-selection
//! conventions used by SHARPpy 1.4.0a5. One call returns the surface,
//! most-unstable (lowest 300 hPa), and 100-hPa mixed-layer parcels. The
//! extended workspace also provides forecast, effective, and explicit parcel
//! ascents with plotting traces plus DCAPE.

use std::cmp::Ordering;
use std::sync::OnceLock;

mod maximum;
mod start;
pub use maximum::maximum_parcel_level;
pub mod convective_temperature;
pub(crate) mod display;
pub mod trajectory;

pub const PARCEL_COUNT: usize = 3;
pub const CONVECTIVE_PARCEL_COUNT: usize = 5;
pub const PARCEL_WIDTH: usize = 14;

const ZERO_C_K: f64 = 273.15;
const ROCP: f64 = 0.285_714_26;
const GRAVITY: f64 = 9.806_65;
const THERMO_TOLERANCE: f64 = 1.0e-10;
const MAX_PRESSURE_SPAN: f64 = 2_000.0;
const MAX_SATLIFT_ITERATIONS: usize = 200;
const EPS: f64 = 0.621_97;

#[derive(Clone, Copy)]
struct ParcelStart {
    pressure: f64,
    temperature: f64,
    dewpoint: f64,
}

#[derive(Clone)]
pub struct ParcelAscent {
    pub diagnostics: [f64; PARCEL_WIDTH],
    pub pressure_trace: Vec<f64>,
    pub temperature_trace: Vec<f64>,
}

pub struct ConvectiveParcelWorkspace {
    pub parcels: [ParcelAscent; CONVECTIVE_PARCEL_COUNT],
    pub effective_bottom_pressure: f64,
    pub effective_top_pressure: f64,
}

pub struct DowndraftDiagnostics {
    pub cape: f64,
    pub source_pressure: f64,
    pub downrush_temperature: f64,
    pub pressure_trace: Vec<f64>,
    pub temperature_trace: Vec<f64>,
}

pub struct ProfileThermodynamics {
    pub parcels: [[f64; PARCEL_WIDTH]; PARCEL_COUNT],
    pub convective: ConvectiveParcelWorkspace,
    pub downdraft: DowndraftDiagnostics,
}

/// Fixed-width thermodynamic products for batch/ensemble analysis.
///
/// This shares one prepared profile with the traced public workspace but
/// deliberately omits parcel and downdraft plotting traces.
pub struct ProfileThermodynamicDiagnostics {
    pub parcels: [[f64; PARCEL_WIDTH]; PARCEL_COUNT],
    pub convective_parcels: [[f64; PARCEL_WIDTH]; CONVECTIVE_PARCEL_COUNT],
    pub effective_bottom_pressure: f64,
    pub effective_top_pressure: f64,
    /// `[dcape, source_pressure, downrush_temperature]`.
    pub downdraft: [f64; 3],
}

#[derive(Clone, Copy)]
struct Level {
    pressure: f64,
    height: f64,
    env_virtual_temperature: f64,
    theta_factor: f64,
    pressure_power: f64,
}

impl Level {
    #[inline]
    fn new(pressure: f64, height: f64, env_virtual_temperature: f64) -> Self {
        let (theta_factor, pressure_power) = if pressure.is_finite() && pressure > 0.0 {
            // Preserve both rounded powers. Taking the reciprocal changes low bits.
            (
                (1_000.0 / pressure).powf(ROCP),
                (pressure / 1_000.0).powf(ROCP),
            )
        } else {
            (f64::NAN, f64::NAN)
        };
        Self {
            pressure,
            height,
            env_virtual_temperature,
            theta_factor,
            pressure_power,
        }
    }

    #[inline]
    fn lift_to(self, temperature: f64, target: Level) -> f64 {
        let potential_temperature = (temperature + ZERO_C_K) * self.theta_factor - ZERO_C_K;
        lift_from_theta(potential_temperature, temperature, target.pressure, || {
            target.pressure_power
        })
    }
}

#[derive(Clone)]
struct PressureSeries {
    pairs: Vec<(f64, f64)>,
}

impl PressureSeries {
    #[cfg(test)]
    fn new(pressure: &[f64], values: &[f64], missing: Option<f64>) -> Self {
        let log10_pressure: Vec<f64> = pressure
            .iter()
            .map(|&p| {
                if !is_missing(p, missing) && p > 0.0 {
                    p.log10()
                } else {
                    f64::NAN
                }
            })
            .collect();
        Self::from_log_pressure(&log10_pressure, values, missing)
    }

    fn from_log_pressure(log10_pressure: &[f64], values: &[f64], missing: Option<f64>) -> Self {
        let mut pairs = Vec::with_capacity(log10_pressure.len());
        for (&log_p, &value) in log10_pressure.iter().zip(values) {
            if log_p.is_finite() && !is_missing(value, missing) {
                pairs.push((log_p, value));
            }
        }
        if pairs.windows(2).all(|w| w[0].0 > w[1].0) {
            pairs.reverse();
        } else if !pairs.windows(2).all(|w| w[0].0 <= w[1].0) {
            pairs.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(Ordering::Equal));
        }
        Self { pairs }
    }

    fn at(&self, pressure: f64) -> f64 {
        let target = pressure.log10();
        self.at_log(target, || {
            self.pairs.partition_point(|pair| pair.0 <= target)
        })
    }

    /// Reuse a bracket across nearby log-pressure samples. Each field
    /// has its own bracket because missing levels can differ.
    fn log_sampler(&self) -> impl FnMut(f64) -> f64 + '_ {
        let len = self.pairs.len();
        let mut upper = 0_usize;
        move |target| {
            self.at_log(target, || {
                if upper > 0 && upper < len {
                    if self.pairs[upper - 1].0 <= target && target < self.pairs[upper].0 {
                        return upper;
                    }
                    if upper >= 2
                        && self.pairs[upper - 2].0 <= target
                        && target < self.pairs[upper - 1].0
                    {
                        upper -= 1;
                        return upper;
                    }
                    if upper + 1 < len
                        && self.pairs[upper].0 <= target
                        && target < self.pairs[upper + 1].0
                    {
                        upper += 1;
                        return upper;
                    }
                }
                upper = self.pairs.partition_point(|pair| pair.0 <= target);
                upper
            })
        }
    }

    fn at_log(&self, target: f64, bracket: impl FnOnce() -> usize) -> f64 {
        if !target.is_finite() || self.pairs.is_empty() {
            return f64::NAN;
        }
        // Match the endpoint convention used by SHARPpy's interpolation.
        for &(coordinate, value) in [self.pairs.last().unwrap(), &self.pairs[0]] {
            if (target - coordinate).abs() <= 1.0e-8 + 1.0e-5 * coordinate.abs() {
                return value;
            }
        }
        if self.pairs.len() < 2
            || target < self.pairs[0].0
            || target > self.pairs[self.pairs.len() - 1].0
        {
            return f64::NAN;
        }
        let upper = bracket();
        if upper == 0 {
            return self.pairs[0].1;
        }
        if upper == self.pairs.len() {
            return self.pairs[self.pairs.len() - 1].1;
        }
        let lower = upper - 1;
        if self.pairs[lower].0 == target {
            return self.pairs[lower].1;
        }
        let (x0, y0) = self.pairs[lower];
        let (x1, y1) = self.pairs[upper];
        y0 + ((target - x0) / (x1 - x0)) * (y1 - y0)
    }
}

struct ParcelProfile<'a> {
    surface_pressure: f64,
    surface_height: f64,
    top_pressure: f64,
    can_gate_effective: bool,
    pressure: &'a [f64],
    temperature: &'a [f64],
    dewpoint: &'a [f64],
    missing: Option<f64>,
    log10_pressure: Vec<f64>,
    temp_series: PressureSeries,
    dewpoint_series: PressureSeries,
    height_series: PressureSeries,
    env_virtual_series: PressureSeries,
    levels: Vec<Level>,
}

#[inline]
fn is_missing(value: f64, missing: Option<f64>) -> bool {
    !value.is_finite() || missing.is_some_and(|sentinel| value == sentinel)
}

#[inline]
fn theta(pressure: f64, temperature: f64, reference_pressure: f64) -> f64 {
    if !pressure.is_finite()
        || pressure <= 0.0
        || !temperature.is_finite()
        || !reference_pressure.is_finite()
        || reference_pressure <= 0.0
    {
        return f64::NAN;
    }
    (temperature + ZERO_C_K) * (reference_pressure / pressure).powf(ROCP) - ZERO_C_K
}

#[inline]
fn lcl_temperature(temperature: f64, dewpoint: f64) -> f64 {
    let spread = temperature - dewpoint;
    let delta = spread
        * (1.218_5
            + 0.001_278 * temperature
            + spread * (-0.002_19 + 1.173e-5 * spread - 0.000_005_2 * temperature));
    temperature - delta
}

#[inline]
fn dry_lift(pressure: f64, temperature: f64, dewpoint: f64) -> (f64, f64) {
    if [pressure, temperature, dewpoint]
        .iter()
        .any(|value| !value.is_finite())
        || pressure <= 0.0
    {
        return (f64::NAN, f64::NAN);
    }
    let lifted_temperature = lcl_temperature(temperature, dewpoint);
    let potential_temperature = theta(pressure, temperature, 1_000.0);
    let pressure_lcl = 1_000.0
        / ((potential_temperature + ZERO_C_K) / (lifted_temperature + ZERO_C_K)).powf(1.0 / ROCP);
    (pressure_lcl, lifted_temperature)
}

#[inline]
fn vapor_pressure(temperature: f64) -> f64 {
    let mut polynomial = temperature * (1.111_201_8e-17 + temperature * -3.099_457_1e-20);
    polynomial = temperature * (2.187_442_5e-13 + temperature * (-1.789_232e-15 + polynomial));
    polynomial = temperature * (4.388_418_0e-9 + temperature * (-2.988_388e-11 + polynomial));
    polynomial = temperature * (7.873_616_9e-5 + temperature * (-6.111_796e-7 + polynomial));
    polynomial = 0.999_996_83 + temperature * (-9.082_695e-3 + polynomial);
    6.107_8 / polynomial.powi(8)
}

#[inline]
pub(crate) fn mix_ratio(pressure: f64, temperature: f64) -> f64 {
    if !pressure.is_finite() || pressure <= 0.0 || !temperature.is_finite() {
        return f64::NAN;
    }
    let x = 0.02 * (temperature - 12.5 + (7_500.0 / pressure));
    let correction = 1.0 + (0.000_004_5 * pressure) + (0.001_4 * x * x);
    let vapor = correction * vapor_pressure(temperature);
    621.97 * vapor / (pressure - vapor)
}

#[inline]
fn temperature_at_mix_ratio(ratio: f64, pressure: f64) -> f64 {
    if !ratio.is_finite() || ratio <= 0.0 || !pressure.is_finite() || pressure <= 0.0 {
        return f64::NAN;
    }
    let x = (ratio * pressure / (622.0 + ratio)).log10();
    10.0_f64.powf((0.049_864_645_5 * x) + 2.408_296_5) - 7.074_75
        + 38.911_4 * (10.0_f64.powf(0.091_5 * x) - 1.203_5).powi(2)
        - ZERO_C_K
}

#[inline]
fn virtual_temperature(pressure: f64, temperature: f64, dewpoint: f64) -> f64 {
    if !temperature.is_finite() {
        return f64::NAN;
    }
    let ratio = 0.001 * mix_ratio(pressure, dewpoint);
    if !ratio.is_finite() {
        return temperature;
    }
    let kelvin = temperature + ZERO_C_K;
    kelvin * (1.0 + ratio / EPS) / (1.0 + ratio) - ZERO_C_K
}

#[inline]
fn wobus(temperature: f64) -> f64 {
    if !temperature.is_finite() {
        return f64::NAN;
    }
    let shifted = temperature - 20.0;
    if shifted <= 0.0 {
        let polynomial = 1.0
            + shifted
                * (-8.841_660_5e-3
                    + shifted
                        * (1.471_414_3e-4
                            + shifted
                                * (-9.671_989e-7
                                    + shifted * (-3.260_721_7e-8 + shifted * -3.859_807_3e-10))));
        15.13 / polynomial.powi(4)
    } else {
        let nested = shifted
            * (4.961_892_2e-7
                + shifted
                    * (-6.105_936_5e-9
                        + shifted
                            * (3.940_155_1e-11
                                + shifted * (-1.258_812_9e-13 + shifted * 1.668_828e-16))));
        let polynomial = 1.0 + shifted * (3.618_298_9e-3 + shifted * (-1.360_327_3e-5 + nested));
        29.93 / polynomial.powi(4) + 0.96 * shifted - 14.8
    }
}

#[inline]
fn lift_from_theta(
    potential_temperature: f64,
    temperature: f64,
    pressure: f64,
    pressure_power: impl FnOnce() -> f64,
) -> f64 {
    if !potential_temperature.is_finite() || !pressure.is_finite() || pressure <= 0.0 {
        return f64::NAN;
    }
    let moist_theta = potential_temperature - wobus(potential_temperature) + wobus(temperature);
    if !moist_theta.is_finite() {
        return f64::NAN;
    }
    if (pressure - 1_000.0).abs() <= 0.001 {
        return moist_theta;
    }
    let pressure_power = pressure_power();
    let mut first_temperature = (moist_theta + ZERO_C_K) * pressure_power - ZERO_C_K;
    let mut first_error = wobus(first_temperature) - wobus(moist_theta);
    let mut rate = 1.0;
    for _ in 0..MAX_SATLIFT_ITERATIONS {
        let second_temperature = first_temperature - first_error * rate;
        let mut second_error = (second_temperature + ZERO_C_K) / pressure_power - ZERO_C_K;
        second_error += wobus(second_temperature) - wobus(second_error) - moist_theta;
        let error = second_error * rate;
        if !error.is_finite() {
            return f64::NAN;
        }
        if error.abs() <= 0.1 {
            return second_temperature - error;
        }
        let denominator = second_error - first_error;
        if denominator == 0.0 || !denominator.is_finite() {
            return f64::NAN;
        }
        rate = (second_temperature - first_temperature) / denominator;
        first_temperature = second_temperature;
        first_error = second_error;
    }
    f64::NAN
}

#[inline]
fn wet_lift(pressure: f64, temperature: f64, target_pressure: f64) -> f64 {
    let potential_temperature = theta(pressure, temperature, 1_000.0);
    lift_from_theta(potential_temperature, temperature, target_pressure, || {
        (target_pressure / 1_000.0).powf(ROCP)
    })
}

pub(crate) fn wet_bulb(pressure: f64, temperature: f64, dewpoint: f64) -> f64 {
    let (lcl_pressure, lcl_temperature) = dry_lift(pressure, temperature, dewpoint);
    wet_lift(lcl_pressure, lcl_temperature, pressure)
}

pub(crate) fn theta_e(pressure: f64, temperature: f64, dewpoint: f64) -> f64 {
    static THETA_E_FACTORS: OnceLock<(f64, f64)> = OnceLock::new();
    let &(p100_power, theta100_factor) = THETA_E_FACTORS.get_or_init(|| {
        (
            (100.0_f64 / 1_000.0).powf(ROCP),
            (1_000.0_f64 / 100.0).powf(ROCP),
        )
    });
    let (lcl_pressure, lcl_temperature) = dry_lift(pressure, temperature, dewpoint);
    let potential_temperature = theta(lcl_pressure, lcl_temperature, 1_000.0);
    let t_100 = lift_from_theta(potential_temperature, lcl_temperature, 100.0, || p100_power);
    if !t_100.is_finite() {
        return f64::NAN;
    }
    (t_100 + ZERO_C_K) * theta100_factor - ZERO_C_K
}

impl<'a> ParcelProfile<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        pres: &'a [f64],
        hght: &'a [f64],
        tmpc: &'a [f64],
        dwpc: &'a [f64],
        sfc: usize,
        missing: Option<f64>,
    ) -> Result<Option<Self>, String> {
        if !(pres.len() == hght.len() && pres.len() == tmpc.len() && pres.len() == dwpc.len()) {
            return Err(format!(
                "profile parcel column lengths differ: pres={}, hght={}, tmpc={}, dwpc={}",
                pres.len(),
                hght.len(),
                tmpc.len(),
                dwpc.len()
            ));
        }
        if pres.len() < 3 {
            if sfc != 0 {
                return Err("sfc is outside the profile".to_string());
            }
            return Ok(None);
        }
        if sfc >= pres.len() {
            return Err("sfc is outside the profile".to_string());
        }
        let surface_pressure = pres[sfc];
        let surface_height = hght[sfc];
        if is_missing(surface_pressure, missing)
            || surface_pressure <= 0.0
            || is_missing(surface_height, missing)
        {
            return Ok(None);
        }

        let mut log10_pressure = Vec::with_capacity(pres.len());
        let mut env_virtual = Vec::with_capacity(pres.len());
        for (index, &pressure) in pres.iter().enumerate() {
            let valid_p = !is_missing(pressure, missing) && pressure > 0.0;
            log10_pressure.push(if valid_p { pressure.log10() } else { f64::NAN });
            env_virtual.push(if !valid_p || is_missing(tmpc[index], missing) {
                f64::NAN
            } else {
                virtual_temperature(pressure, tmpc[index], dwpc[index])
            });
        }
        let mut levels = Vec::with_capacity(pres.len() - sfc);
        for index in sfc..pres.len() {
            if !log10_pressure[index].is_finite()
                || is_missing(hght[index], missing)
                || !env_virtual[index].is_finite()
            {
                continue;
            }
            levels.push(Level::new(pres[index], hght[index], env_virtual[index]));
        }
        if levels.len() < 2 {
            return Ok(None);
        }
        if !levels.windows(2).all(|w| w[0].pressure >= w[1].pressure) {
            levels.sort_by(|left, right| {
                right
                    .pressure
                    .partial_cmp(&left.pressure)
                    .unwrap_or(Ordering::Equal)
            });
        }
        let top_pressure = levels[levels.len() - 1].pressure;
        let can_gate_effective = top_pressure <= 500.0
            && levels.iter().all(|lvl| {
                lvl.height.is_finite()
                    && lvl.height.abs() < 1.0e7
                    && lvl.env_virtual_temperature.is_finite()
                    && lvl.env_virtual_temperature > -270.0
            });
        let temp_series = PressureSeries::from_log_pressure(&log10_pressure, tmpc, missing);
        let dewpoint_series = PressureSeries::from_log_pressure(&log10_pressure, dwpc, missing);
        let height_series = PressureSeries::from_log_pressure(&log10_pressure, hght, missing);
        let env_virtual_series =
            PressureSeries::from_log_pressure(&log10_pressure, &env_virtual, missing);
        Ok(Some(Self {
            surface_pressure,
            surface_height,
            top_pressure,
            can_gate_effective,
            pressure: pres,
            temperature: tmpc,
            dewpoint: dwpc,
            missing,
            log10_pressure,
            temp_series,
            dewpoint_series,
            height_series,
            env_virtual_series,
            levels,
        }))
    }

    fn start_height(&self, pressure: f64) -> f64 {
        self.height_series.at(pressure) - self.surface_height
    }
}

#[inline]
fn buoyancy_fraction(parcel_virtual: f64, environment_virtual: f64) -> f64 {
    if !parcel_virtual.is_finite() || !environment_virtual.is_finite() {
        return f64::NAN;
    }
    (parcel_virtual - environment_virtual) / (environment_virtual + ZERO_C_K)
}

fn missing_ascent() -> ParcelAscent {
    ParcelAscent {
        diagnostics: [f64::NAN; PARCEL_WIDTH],
        pressure_trace: Vec::new(),
        temperature_trace: Vec::new(),
    }
}

fn missing_convective_workspace() -> ConvectiveParcelWorkspace {
    let ascent = missing_ascent();
    ConvectiveParcelWorkspace {
        parcels: std::array::from_fn(|_| ascent.clone()),
        effective_bottom_pressure: f64::NAN,
        effective_top_pressure: f64::NAN,
    }
}

fn missing_downdraft() -> DowndraftDiagnostics {
    DowndraftDiagnostics {
        cape: f64::NAN,
        source_pressure: f64::NAN,
        downrush_temperature: f64::NAN,
        pressure_trace: Vec::new(),
        temperature_trace: Vec::new(),
    }
}

fn refine_crossing(
    profile: &ParcelProfile<'_>,
    previous_pressure: f64,
    previous_parcel_temperature: f64,
    current_pressure: f64,
    from_nonpositive: bool,
) -> f64 {
    let mut pressure = previous_pressure;
    while pressure > current_pressure {
        let parcel_temperature = wet_lift(previous_pressure, previous_parcel_temperature, pressure);
        let parcel_virtual = virtual_temperature(pressure, parcel_temperature, parcel_temperature);
        let environment_virtual = profile.env_virtual_series.at(pressure);
        let difference = parcel_virtual - environment_virtual;
        if !difference.is_finite() {
            return f64::NAN;
        }
        let crossed = if from_nonpositive {
            difference >= 0.0
        } else {
            difference <= 0.0
        };
        if crossed {
            return pressure;
        }
        pressure -= 5.0;
    }
    current_pressure
}

fn partial_positive_energy(
    profile: &ParcelProfile<'_>,
    previous: Level,
    previous_parcel_temperature: f64,
    target_height: f64,
) -> f64 {
    let upper = profile
        .levels
        .partition_point(|level| level.height <= target_height);
    if upper == 0 {
        return f64::NAN;
    }
    let lower = profile.levels[upper - 1];
    let target_pressure = if lower.height == target_height {
        lower.pressure
    } else if let Some(upper) = profile.levels.get(upper) {
        let log_p = lower.pressure.log10();
        let weight = (target_height - lower.height) / (upper.height - lower.height);
        10.0_f64.powf(log_p + weight * (upper.pressure.log10() - log_p))
    } else {
        return f64::NAN;
    };
    let target_parcel_temperature = wet_lift(
        previous.pressure,
        previous_parcel_temperature,
        target_pressure,
    );
    let previous_parcel_virtual = virtual_temperature(
        previous.pressure,
        previous_parcel_temperature,
        previous_parcel_temperature,
    );
    let target_parcel_virtual = virtual_temperature(
        target_pressure,
        target_parcel_temperature,
        target_parcel_temperature,
    );
    let previous_def = buoyancy_fraction(previous_parcel_virtual, previous.env_virtual_temperature);
    let target_def = buoyancy_fraction(
        target_parcel_virtual,
        profile.env_virtual_series.at(target_pressure),
    );
    let energy = GRAVITY * (previous_def + target_def) / 2.0 * (target_height - previous.height);
    energy.max(0.0)
}

fn lift_parcel<const DIAGNOSTICS: bool, const TRACED: bool, const EFFECTIVE_GATE: bool>(
    profile: &ParcelProfile<'_>,
    start: ParcelStart,
) -> ParcelAscent {
    let gate = EFFECTIVE_GATE && profile.can_gate_effective;
    let mut output = [f64::NAN; PARCEL_WIDTH];
    let mut pressure_trace = if TRACED {
        Vec::with_capacity(profile.levels.len() + 2)
    } else {
        Vec::new()
    };
    let mut temperature_trace = if TRACED {
        Vec::with_capacity(profile.levels.len() + 2)
    } else {
        Vec::new()
    };
    if DIAGNOSTICS {
        output[0] = start.pressure;
        output[1] = profile.start_height(start.pressure);
        output[2] = start.temperature;
        output[3] = start.dewpoint;
    }
    if [start.pressure, start.temperature, start.dewpoint]
        .iter()
        .any(|value| is_missing(*value, profile.missing))
        || start.pressure <= 0.0
    {
        return ParcelAscent {
            diagnostics: output,
            pressure_trace,
            temperature_trace,
        };
    }
    if TRACED {
        pressure_trace.push(start.pressure);
        temperature_trace.push(virtual_temperature(
            start.pressure,
            start.temperature,
            start.dewpoint,
        ));
    }
    let (lcl_pressure, lcl_temperature) =
        dry_lift(start.pressure, start.temperature, start.dewpoint);
    let lcl_height = if DIAGNOSTICS {
        output[4] = lcl_pressure.min(profile.surface_pressure);
        output[5] = profile.start_height(lcl_pressure);
        output[5]
    } else {
        f64::NAN
    };
    if !lcl_pressure.is_finite()
        || !lcl_temperature.is_finite()
        || lcl_pressure < profile.top_pressure
        || start.pressure - profile.top_pressure > MAX_PRESSURE_SPAN
    {
        return ParcelAscent {
            diagnostics: output,
            pressure_trace,
            temperature_trace,
        };
    }
    if TRACED {
        pressure_trace.push(lcl_pressure);
        temperature_trace.push(virtual_temperature(
            lcl_pressure,
            lcl_temperature,
            lcl_temperature,
        ));
    }

    let theta_parcel = theta(lcl_pressure, lcl_temperature, 1_000.0);
    let parcel_mix_ratio = mix_ratio(start.pressure, start.dewpoint);
    let mut negative_energy = 0.0;
    let mut p2 = start.pressure - 1.0;
    if p2 > lcl_pressure - 1.0 {
        let mut height_at = profile.height_series.log_sampler();
        let mut temperature_at = profile.temp_series.log_sampler();
        let mut dewpoint_at = profile.dewpoint_series.log_sampler();
        let mut dry_state = |pressure: f64| {
            let logp = pressure.log10();
            let height = height_at(logp);
            let env_theta = theta(pressure, temperature_at(logp), 1_000.0);
            let env_virtual = virtual_temperature(pressure, env_theta, dewpoint_at(logp));
            let parcel_virtual = virtual_temperature(
                pressure,
                theta_parcel,
                temperature_at_mix_ratio(parcel_mix_ratio, pressure),
            );
            (height, buoyancy_fraction(parcel_virtual, env_virtual))
        };
        let (mut h1, mut def1) = dry_state(start.pressure);
        while p2 > lcl_pressure - 1.0 {
            let (h2, def2) = dry_state(p2);
            let energy = GRAVITY * (def1 + def2) / 2.0 * (h2 - h1);
            if energy.is_finite() && energy < 0.0 {
                negative_energy += energy;
                if gate && negative_energy <= -250.0 {
                    output[10] = 0.0;
                    output[11] = negative_energy;
                    return ParcelAscent {
                        diagnostics: output,
                        pressure_trace,
                        temperature_trace,
                    };
                }
            }
            // The upper endpoint is the next 1-hPa step's lower endpoint.
            // Retain its exact values without changing integration order.
            h1 = h2;
            def1 = def2;
            p2 -= 1.0;
        }
    }

    let mut previous = Level::new(
        lcl_pressure,
        profile.height_series.at(lcl_pressure),
        profile.env_virtual_series.at(lcl_pressure),
    );
    let mut previous_parcel_temperature = lcl_temperature;
    let mut previous_def = buoyancy_fraction(
        virtual_temperature(lcl_pressure, lcl_temperature, lcl_temperature),
        previous.env_virtual_temperature,
    );
    let mut positive_energy = 0.0;
    let mut previous_energy = 0.0;
    let mut terminal_energy = 0.0;
    let mut terminal_pressure = f64::NAN;
    let mut cape_3km = if DIAGNOSTICS && lcl_height >= 3_000.0 {
        0.0
    } else {
        f64::NAN
    };
    let mut cape_6km = if DIAGNOSTICS && lcl_height >= 6_000.0 {
        0.0
    } else {
        f64::NAN
    };

    for (idx, &current) in profile.levels.iter().enumerate() {
        if current.pressure > lcl_pressure {
            continue;
        }
        let parcel_temperature = previous.lift_to(previous_parcel_temperature, current);
        let parcel_virtual =
            virtual_temperature(current.pressure, parcel_temperature, parcel_temperature);
        if TRACED {
            pressure_trace.push(current.pressure);
            temperature_trace.push(parcel_virtual);
        }
        let current_def = buoyancy_fraction(parcel_virtual, current.env_virtual_temperature);
        let energy =
            GRAVITY * (previous_def + current_def) / 2.0 * (current.height - previous.height);
        let positive_before = positive_energy;
        terminal_energy = energy;
        terminal_pressure = current.pressure;
        if energy.is_finite() {
            if energy > 0.0 {
                positive_energy += energy;
            } else if current.pressure > 500.0 {
                negative_energy += energy;
            }
        }
        if gate {
            if negative_energy <= -250.0 {
                output[10] = 0.0;
                output[11] = negative_energy;
                return ParcelAscent {
                    diagnostics: output,
                    pressure_trace,
                    temperature_trace,
                };
            }
            if idx + 1 < profile.levels.len()
                && current.pressure <= 500.0
                && current.pressure < previous.pressure
                && parcel_temperature.is_finite()
                && parcel_temperature.abs() < 1_000.0
                && (101.0..1.0e12).contains(&positive_energy)
                && negative_energy > -250.0
            {
                output[10] = positive_energy;
                output[11] = negative_energy;
                return ParcelAscent {
                    diagnostics: output,
                    pressure_trace,
                    temperature_trace,
                };
            }
        }

        if DIAGNOSTICS {
            let previous_agl = previous.height - profile.surface_height;
            let current_agl = current.height - profile.surface_height;
            if !cape_3km.is_finite() && previous_agl <= 3_000.0 && current_agl >= 3_000.0 {
                cape_3km = positive_before
                    + partial_positive_energy(
                        profile,
                        previous,
                        previous_parcel_temperature,
                        profile.surface_height + 3_000.0,
                    );
            }
            if !cape_6km.is_finite() && previous_agl <= 6_000.0 && current_agl >= 6_000.0 {
                cape_6km = positive_before
                    + partial_positive_energy(
                        profile,
                        previous,
                        previous_parcel_temperature,
                        profile.surface_height + 6_000.0,
                    );
            }

            if energy >= 0.0 && previous_energy <= 0.0 {
                let crossing = refine_crossing(
                    profile,
                    previous.pressure,
                    previous_parcel_temperature,
                    current.pressure,
                    true,
                );
                output[6] = crossing.min(lcl_pressure);
                output[7] = profile.start_height(output[6]).max(lcl_height);
                output[8] = f64::NAN;
                output[9] = f64::NAN;
            }
            if energy <= 0.0 && previous_energy >= 0.0 {
                output[8] = refine_crossing(
                    profile,
                    previous.pressure,
                    previous_parcel_temperature,
                    current.pressure,
                    false,
                );
                output[9] = profile.start_height(output[8]);
            }
        }

        previous = current;
        previous_parcel_temperature = parcel_temperature;
        previous_def = current_def;
        previous_energy = energy;
    }

    // SHARPpy's parcel integration treats the requested top pressure as a
    // fractional boundary and replaces the final full layer with that
    // fractional contribution. The default top is the last observed level,
    // so the replacement is zero-length and the terminal full layer must be
    // removed from the accumulated totals.
    if profile
        .pressure
        .last()
        .is_some_and(|&top| top == terminal_pressure)
    {
        if terminal_energy > 0.0 {
            positive_energy -= terminal_energy;
        } else if terminal_energy < 0.0 && terminal_pressure > 500.0 {
            negative_energy -= terminal_energy;
        }
    }

    output[10] = positive_energy;
    output[11] = if positive_energy.floor() == 0.0 {
        0.0
    } else {
        negative_energy
    };
    if DIAGNOSTICS {
        output[12] = cape_3km;
        output[13] = cape_6km;
    }
    ParcelAscent {
        diagnostics: output,
        pressure_trace,
        temperature_trace,
    }
}

fn profile_parcels_prepared(
    profile: &ParcelProfile<'_>,
    sfc: usize,
) -> [[f64; PARCEL_WIDTH]; PARCEL_COUNT] {
    [
        lift_parcel::<true, false, false>(profile, profile.surface_start(sfc)).diagnostics,
        lift_parcel::<true, false, false>(profile, profile.most_unstable_start()).diagnostics,
        lift_parcel::<true, false, false>(profile, profile.mixed_layer_start()).diagnostics,
    ]
}

/// Compute surface, most-unstable, and mixed-layer parcel summaries.
pub fn profile_parcels(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> Result<[[f64; PARCEL_WIDTH]; PARCEL_COUNT], String> {
    let Some(profile) = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)? else {
        return Ok([[f64::NAN; PARCEL_WIDTH]; PARCEL_COUNT]);
    };
    Ok(profile_parcels_prepared(&profile, sfc))
}

#[inline]
fn effective_candidate_cape_cin(
    profile: &ParcelProfile<'_>,
    sfc: usize,
    index: usize,
    start: ParcelStart,
    surface: &ParcelAscent,
) -> (f64, f64) {
    if index == sfc
        && surface.diagnostics[0].to_bits() == start.pressure.to_bits()
        && surface.diagnostics[2].to_bits() == start.temperature.to_bits()
        && surface.diagnostics[3].to_bits() == start.dewpoint.to_bits()
    {
        (surface.diagnostics[10], surface.diagnostics[11])
    } else {
        let parcel = lift_parcel::<false, false, true>(profile, start);
        (parcel.diagnostics[10], parcel.diagnostics[11])
    }
}

const MIN_INFLOW_CAPE: f64 = 100.0;
const MIN_INFLOW_CIN: f64 = -250.0;

/// SHARPpy's parcel gate for the effective inflow layer search.
pub(crate) fn qualifies_for_effective_inflow(cape: f64, cin: f64) -> bool {
    cape >= MIN_INFLOW_CAPE && cin > MIN_INFLOW_CIN
}

fn effective_layer(
    profile: &ParcelProfile<'_>,
    sfc: usize,
    most_unstable: &ParcelAscent,
    surface: &ParcelAscent,
) -> (f64, f64) {
    let cape = most_unstable.diagnostics[10];
    let cin = most_unstable.diagnostics[11];
    if !cape.is_finite() || !cin.is_finite() || !qualifies_for_effective_inflow(cape, cin) {
        return (f64::NAN, f64::NAN);
    }

    let mut bottom_index = None;
    for index in sfc..profile.pressure.len().saturating_sub(1) {
        let start = ParcelStart {
            pressure: profile.pressure[index],
            temperature: profile.temperature[index],
            dewpoint: profile.dewpoint[index],
        };
        if [start.pressure, start.temperature, start.dewpoint]
            .iter()
            .any(|value| is_missing(*value, profile.missing))
        {
            continue;
        }
        let (cape, cin) = effective_candidate_cape_cin(profile, sfc, index, start, surface);
        if qualifies_for_effective_inflow(cape, cin) {
            bottom_index = Some(index);
            break;
        }
    }
    let Some(bottom_index) = bottom_index else {
        return (f64::NAN, f64::NAN);
    };

    let bottom = profile.pressure[bottom_index];
    let mut previous_valid_pressure = bottom;
    for index in (bottom_index + 1)..profile.pressure.len().saturating_sub(1) {
        let start = ParcelStart {
            pressure: profile.pressure[index],
            temperature: profile.temperature[index],
            dewpoint: profile.dewpoint[index],
        };
        if [start.pressure, start.temperature, start.dewpoint]
            .iter()
            .any(|value| is_missing(*value, profile.missing))
        {
            continue;
        }
        let (cape, cin) = effective_candidate_cape_cin(profile, sfc, index, start, surface);
        // A parcel whose LCL is above the sounding can return NaN. Only
        // a measured failure of a threshold closes an existing layer.
        if cape < MIN_INFLOW_CAPE || cin <= MIN_INFLOW_CIN {
            return (bottom, previous_valid_pressure.min(bottom));
        }
        previous_valid_pressure = start.pressure;
    }
    (f64::NAN, f64::NAN)
}

fn profile_convective_parcels_prepared<const TRACED: bool>(
    profile: &ParcelProfile<'_>,
    sfc: usize,
) -> ConvectiveParcelWorkspace {
    let most_unstable_start = profile.most_unstable_start();
    let most_unstable = lift_parcel::<true, TRACED, false>(profile, most_unstable_start);
    let surface = if most_unstable_start.pressure == profile.surface_pressure {
        most_unstable.clone()
    } else {
        lift_parcel::<true, TRACED, false>(profile, profile.surface_start(sfc))
    };
    let (forecast_start, mixed_layer_start) = profile.forecast_and_mixed_layer_starts();
    let forecast = lift_parcel::<true, TRACED, false>(profile, forecast_start);
    let mixed_layer = lift_parcel::<true, TRACED, false>(profile, mixed_layer_start);
    let (effective_bottom_pressure, effective_top_pressure) =
        effective_layer(profile, sfc, &most_unstable, &surface);
    let effective = if effective_bottom_pressure.is_finite() && effective_top_pressure.is_finite() {
        lift_parcel::<true, TRACED, false>(
            profile,
            profile.effective_start(effective_bottom_pressure, effective_top_pressure),
        )
    } else {
        surface.clone()
    };

    ConvectiveParcelWorkspace {
        parcels: [surface, forecast, most_unstable, mixed_layer, effective],
        effective_bottom_pressure,
        effective_top_pressure,
    }
}

/// Compute surface, forecast, most-unstable, mixed-layer, and effective parcels.
pub fn profile_convective_parcels(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> Result<ConvectiveParcelWorkspace, String> {
    let Some(profile) = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)? else {
        return Ok(missing_convective_workspace());
    };
    Ok(profile_convective_parcels_prepared::<true>(&profile, sfc))
}

/// Lift one explicitly defined parcel and return its full plotting trace.
#[allow(clippy::too_many_arguments)]
pub fn explicit_parcel(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    parcel_pressure: f64,
    parcel_temperature: f64,
    parcel_dewpoint: f64,
    sfc: usize,
    missing: Option<f64>,
) -> Result<ParcelAscent, String> {
    let Some(profile) = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)? else {
        return Ok(ParcelAscent {
            diagnostics: [f64::NAN; PARCEL_WIDTH],
            pressure_trace: Vec::new(),
            temperature_trace: Vec::new(),
        });
    };
    Ok(lift_parcel::<true, true, false>(
        &profile,
        ParcelStart {
            pressure: parcel_pressure,
            temperature: parcel_temperature,
            dewpoint: parcel_dewpoint,
        },
    ))
}

fn mean_theta_e(theta_e_series: &PressureSeries, bottom: f64, top: f64) -> f64 {
    if !bottom.is_finite() || !top.is_finite() || bottom < top {
        return f64::NAN;
    }
    let mut weighted_sum = 0.0;
    let mut weight_sum = 0.0;
    let mut pressure = bottom;
    let mut theta_e_at = theta_e_series.log_sampler();
    while pressure >= top {
        let value = theta_e_at(pressure.log10());
        if value.is_finite() {
            weighted_sum += value * pressure;
            weight_sum += pressure;
        }
        pressure -= 1.0;
    }
    weighted_sum / weight_sum
}

fn profile_dcape_prepared<const TRACED: bool>(
    profile: &ParcelProfile<'_>,
    sfc: usize,
    missing: Option<f64>,
) -> DowndraftDiagnostics {
    let pres = profile.pressure;
    let tmpc = profile.temperature;
    let dwpc = profile.dewpoint;
    let log10_pres = &profile.log10_pressure;
    let lower_bound = profile.surface_pressure - 400.0;
    let has_candidate = (sfc..pres.len()).any(|index| {
        log10_pres[index].is_finite()
            && pres[index] >= lower_bound
            && !is_missing(tmpc[index], missing)
            && !is_missing(dwpc[index], missing)
    });
    if !has_candidate {
        return missing_downdraft();
    }

    let min_query_p = lower_bound - 100.0;
    let cutoff_p = if min_query_p > 5.0 {
        min_query_p * 0.99
    } else {
        0.0
    };
    let mut theta_e_values = vec![f64::NAN; pres.len()];
    for (index, &pressure) in pres.iter().enumerate() {
        if pressure >= cutoff_p
            && log10_pres[index].is_finite()
            && !is_missing(tmpc[index], missing)
            && !is_missing(dwpc[index], missing)
        {
            theta_e_values[index] = theta_e(pressure, tmpc[index], dwpc[index]);
        }
    }
    if cutoff_p > 0.0 {
        if pres.windows(2).all(|w| w[0] >= w[1]) {
            let mut bracket_p = f64::NAN;
            for (index, &pressure) in pres.iter().enumerate() {
                if pressure >= cutoff_p {
                    continue;
                }
                if bracket_p.is_finite() && pressure < bracket_p {
                    break;
                }
                if !log10_pres[index].is_finite()
                    || is_missing(tmpc[index], missing)
                    || is_missing(dwpc[index], missing)
                {
                    continue;
                }
                let val = theta_e(pressure, tmpc[index], dwpc[index]);
                if !is_missing(val, missing) {
                    bracket_p = pressure;
                    theta_e_values[index] = val;
                }
            }
        } else {
            let mut below_indices: Vec<usize> = (0..pres.len())
                .filter(|&index| {
                    log10_pres[index].is_finite()
                        && pres[index] < cutoff_p
                        && !is_missing(tmpc[index], missing)
                        && !is_missing(dwpc[index], missing)
                })
                .collect();
            below_indices.sort_by(|&a, &b| pres[b].total_cmp(&pres[a]));
            let mut bracket_p = f64::NAN;
            for index in below_indices {
                let pressure = pres[index];
                if bracket_p.is_finite() && pressure < bracket_p {
                    break;
                }
                let val = theta_e(pressure, tmpc[index], dwpc[index]);
                if !is_missing(val, missing) {
                    bracket_p = pressure;
                    theta_e_values[index] = val;
                }
            }
        }
    }
    let theta_e_series = PressureSeries::from_log_pressure(log10_pres, &theta_e_values, missing);
    let mut minimum = 1_000.0;
    let mut source_pressure = f64::NAN;
    for index in sfc..pres.len() {
        let pressure = pres[index];
        if pressure < lower_bound || !theta_e_values[index].is_finite() {
            continue;
        }
        let mean = mean_theta_e(&theta_e_series, pressure, pressure - 100.0);
        if mean.is_finite() && mean < minimum {
            minimum = mean;
            source_pressure = pressure - 50.0;
        }
    }
    if !source_pressure.is_finite() {
        return DowndraftDiagnostics {
            cape: f64::NAN,
            source_pressure,
            downrush_temperature: f64::NAN,
            pressure_trace: Vec::new(),
            temperature_trace: Vec::new(),
        };
    }

    let mut valid_levels: Vec<(Level, f64)> = profile
        .levels
        .iter()
        .copied()
        .filter(|level| {
            level.pressure <= profile.surface_pressure && level.pressure >= source_pressure
        })
        .filter_map(|level| {
            let env_temp = profile.temp_series.at(level.pressure);
            env_temp.is_finite().then_some((level, env_temp))
        })
        .collect();
    if valid_levels
        .windows(2)
        .all(|w| w[0].0.pressure > w[1].0.pressure)
    {
        valid_levels.reverse();
    } else if !valid_levels
        .windows(2)
        .all(|w| w[0].0.pressure <= w[1].0.pressure)
    {
        valid_levels.sort_by(|left, right| {
            left.0
                .pressure
                .partial_cmp(&right.0.pressure)
                .unwrap_or(Ordering::Equal)
        });
    }

    let source_environment = profile.temp_series.at(source_pressure);
    let source_temperature = wet_bulb(
        source_pressure,
        source_environment,
        profile.dewpoint_series.at(source_pressure),
    );
    let mut pressure_trace = if TRACED {
        Vec::with_capacity(valid_levels.len() + 1)
    } else {
        Vec::new()
    };
    let mut temperature_trace = if TRACED {
        Vec::with_capacity(valid_levels.len() + 1)
    } else {
        Vec::new()
    };
    if TRACED {
        pressure_trace.push(source_pressure);
        temperature_trace.push(source_temperature);
    }
    let mut previous_height = profile.height_series.at(source_pressure);
    let mut previous_level = Level::new(source_pressure, previous_height, 0.0);
    let mut previous_temperature = source_temperature;
    let mut previous_environment = source_environment;
    let mut cape = 0.0;

    for (level, environment_temperature) in valid_levels {
        let parcel_temperature = previous_level.lift_to(previous_temperature, level);
        let def1 =
            (previous_temperature - previous_environment) / (previous_environment + ZERO_C_K);
        let def2 =
            (parcel_temperature - environment_temperature) / (environment_temperature + ZERO_C_K);
        let energy = 9.8 * (def1 + def2) / 2.0 * (level.height - previous_height);
        if energy.is_finite() {
            cape += energy;
        }
        if TRACED {
            pressure_trace.push(level.pressure);
            temperature_trace.push(parcel_temperature);
        }
        previous_level = level;
        previous_temperature = parcel_temperature;
        previous_environment = environment_temperature;
        previous_height = level.height;
    }

    DowndraftDiagnostics {
        cape,
        source_pressure,
        downrush_temperature: previous_temperature,
        pressure_trace,
        temperature_trace,
    }
}

/// Compute SHARPpy-compatible downdraft CAPE and its temperature trace.
pub fn profile_dcape(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> Result<DowndraftDiagnostics, String> {
    let Some(profile) = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)? else {
        return Ok(missing_downdraft());
    };
    Ok(profile_dcape_prepared::<true>(&profile, sfc, missing))
}

/// Compute all thermodynamic workspaces from one prepared profile snapshot.
pub fn profile_thermodynamics(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> Result<ProfileThermodynamics, String> {
    let Some(profile) = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)? else {
        return Ok(ProfileThermodynamics {
            parcels: [[f64::NAN; PARCEL_WIDTH]; PARCEL_COUNT],
            convective: missing_convective_workspace(),
            downdraft: missing_downdraft(),
        });
    };
    let convective = profile_convective_parcels_prepared::<true>(&profile, sfc);
    let parcels = [
        convective.parcels[0].diagnostics,
        convective.parcels[2].diagnostics,
        convective.parcels[3].diagnostics,
    ];
    let downdraft = profile_dcape_prepared::<true>(&profile, sfc, missing);
    Ok(ProfileThermodynamics {
        parcels,
        convective,
        downdraft,
    })
}

/// Compute fixed-width parcel and downdraft diagnostics without traces.
pub fn profile_thermodynamic_diagnostics(
    pres: &[f64],
    hght: &[f64],
    tmpc: &[f64],
    dwpc: &[f64],
    sfc: usize,
    missing: Option<f64>,
) -> Result<ProfileThermodynamicDiagnostics, String> {
    let Some(profile) = ParcelProfile::new(pres, hght, tmpc, dwpc, sfc, missing)? else {
        return Ok(ProfileThermodynamicDiagnostics {
            parcels: [[f64::NAN; PARCEL_WIDTH]; PARCEL_COUNT],
            convective_parcels: [[f64::NAN; PARCEL_WIDTH]; CONVECTIVE_PARCEL_COUNT],
            effective_bottom_pressure: f64::NAN,
            effective_top_pressure: f64::NAN,
            downdraft: [f64::NAN; 3],
        });
    };
    let convective = profile_convective_parcels_prepared::<false>(&profile, sfc);
    let parcels = [
        convective.parcels[0].diagnostics,
        convective.parcels[2].diagnostics,
        convective.parcels[3].diagnostics,
    ];
    let convective_parcels = convective.parcels.map(|ascent| ascent.diagnostics);
    let downdraft = profile_dcape_prepared::<false>(&profile, sfc, missing);
    Ok(ProfileThermodynamicDiagnostics {
        parcels,
        convective_parcels,
        effective_bottom_pressure: convective.effective_bottom_pressure,
        effective_top_pressure: convective.effective_top_pressure,
        downdraft: [
            downdraft.cape,
            downdraft.source_pressure,
            downdraft.downrush_temperature,
        ],
    })
}

#[cfg(test)]
mod tests;
