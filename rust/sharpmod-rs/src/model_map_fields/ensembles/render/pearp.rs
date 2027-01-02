//! Conversions specific to the public GLOB025 fields.
use super::*;
use crate::model_map_fields::ensembles::parameters::PearpField::*;

fn precipitation(key: &str, grids: &HashMap<Variable, Plane>) -> Plane {
    // The four GRIB records contain accumulated liquid water equivalents in
    // kg/m². The reader has differenced the totals for trailing intervals.
    let mm = |field| &grids[&Pe(field)];
    let rain = || mm(ConvRain) + mm(LargeRain);
    let snow = || mm(ConvSnow) + mm(LargeSnow);
    match key {
        "prate" => (rain() + snow()) / (3. * 25.4),
        "prate-rain" => rain() / (3. * 25.4),
        "prate-snow" => snow() / 3.,
        "rain-total" => rain() / 25.4,
        "snow-total" => snow() / 25.4,
        "rain-convective" => mm(ConvRain) / 25.4,
        "snow-convective" => mm(ConvSnow) / 25.4,
        "rain-large-scale" => mm(LargeRain) / 25.4,
        "snow-large-scale" => mm(LargeSnow) / 25.4,
        _ => (rain() + snow()) / 25.4,
    }
}

pub(super) fn values(p: Product, hour: u32, grids: &HashMap<Variable, Plane>) -> Plane {
    let first = p.inputs[0];
    if first == Precipitation {
        return precipitation(p.key, grids);
    }
    if first == Pe(Phase) {
        let layer = |k| &grids[&Pe(PhaseRate(k))];
        return match p.key {
            "prate-frzr" => layer(2).clone(),
            "prate-sleet" => layer(3).clone(),
            _ => Zip::from(layer(0))
                .and(layer(1))
                .and(layer(2))
                .and(layer(3))
                .map_collect(|&r, &s, &f, &i| dominant_rate([r, s, f, i])),
        };
    }
    let g = &grids[&first];
    match first {
        AirTemp(level) if p.inputs.len() == 2 => {
            dewpoints(g, &grids[&LevelRh(level)]).mapv(fahrenheit)
        }
        AirTemp(_) | Pe(MinTemp | MaxTemp | SkinTemp | Temp(_) | SoilTemp) => g.mapv(fahrenheit),
        LevelRh(_) | Pe(Rh(_) | Cloud(_)) => g.mapv(|v| v.clamp(0., 100.)),
        Pressure | Pe(CloudPressure(_) | CeilingPressure) => g * 0.01,
        Pe(East(_) | TropopauseU(_)) => Zip::from(g)
            .and(&grids[&p.inputs[1]])
            .map_collect(|&u, &v| u.hypot(v) * KNOTS),
        Pe(Gust3) => g * KNOTS,
        Pe(SnowWater) => g / 25.4,
        Pe(Visibility(_, _)) => g / 1000.,
        Pe(SeaIce) => g.mapv(|v| v.clamp(0., 1.) * 100.),
        Pe(Liquid(_) | Ice(_)) => g * 1000.,
        Pe(Vorticity) => g * 100_000.,
        Pe(TropopauseZ(_)) => g / 98.0665,
        Height(50) => g * 0.1,
        Pe(Shortwave | Longwave | NetShortwave | NetLongwave | TopLongwave | Sensible | Latent) => {
            g / (hour as f32 * 3600.)
        }
        _ => g.clone(),
    }
}

// The four planes are member-mean contributions, never averaged phase codes.
// Pick the largest contribution after interpolation and encode its own rate.
pub(super) fn dominant_rate(rates: [f32; 4]) -> f32 {
    use crate::map_products::ptype::{encode_ptype_rate, RATE_OFFSETS};
    if rates.iter().any(|x| !x.is_finite()) {
        return f32::NAN;
    }
    let mut best = 0;
    for i in 1..rates.len() {
        if rates[i] > rates[best] {
            best = i;
        }
    }
    encode_ptype_rate(f64::from(rates[best]) / 25.4, RATE_OFFSETS[best]) as f32
}

#[test]
fn precipitation_codes_never_enter_numeric_averages() {
    assert!(dominant_rate([0.; 4]).is_nan());
    assert!(dominant_rate([0., f32::NAN, 4., 1.]).is_nan());
    assert!((dominant_rate([0., 2., 25.4, 5.]) - 21.).abs() < 0.001);
}

#[cfg(test)]
mod tests {
    use super::*;
    use numpy::ndarray::array;
    #[test]
    fn precipitation_accounts_for_both_phases_without_counting_snow_as_depth() {
        let grids = HashMap::from([
            (Pe(ConvRain), array![[5.4]]),
            (Pe(LargeRain), array![[20.]]),
            (Pe(ConvSnow), array![[0.5]]),
            (Pe(LargeSnow), array![[2.5]]),
        ]);
        for (key, expected) in [
            ("rain-total", 1.),
            ("snow-total", 3. / 25.4),
            ("apcp", 28.4 / 25.4),
            ("prate-snow", 1.),
            ("prate", 28.4 / (3. * 25.4)),
            ("prate-rain", 1. / 3.),
        ] {
            assert!((precipitation(key, &grids)[[0, 0]] - expected).abs() < 1e-5);
        }
    }

    #[test]
    fn upper_air_dewpoint_is_bounded_by_temperature() {
        let grids = HashMap::from([
            (AirTemp(500), array![[263.15, 263.15]]),
            (LevelRh(500), array![[100.004, 46.]]),
        ]);
        let (product, _) = Product::lookup(Model::Pearp, "dpt-500-member-34").unwrap();
        let result = values(product, 6, &grids);
        assert!((result[[0, 0]] - 14.).abs() < 0.001);
        assert!(result[[0, 1]] < result[[0, 0]]);
    }
}
