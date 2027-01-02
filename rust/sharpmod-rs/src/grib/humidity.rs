//! The decoder's established Magnus conversion, also used by spatial aggregation.

const A: f64 = 17.625;
const B: f64 = 243.04;

/// Keep reported supersaturation aloft so the quality check can flag it.
pub(crate) fn dewpoint_from_rh(temperature_c: f64, relative_humidity: f64) -> f64 {
    let rh = relative_humidity.clamp(1.0e-3, f64::INFINITY);
    // At saturation Td = T exactly. Inverting the Magnus expression can
    // round one ULP above T and spuriously fail the dewpoint quality check.
    if rh == 100.0 {
        return temperature_c;
    }
    let gamma = (rh / 100.0).ln() + (A * temperature_c) / (B + temperature_c);
    (B * gamma) / (A - gamma)
}

/// The surface merge and general conversion API use bounded RH.
pub(crate) fn bounded_dewpoint_from_rh(temperature_c: f64, relative_humidity: f64) -> f64 {
    if relative_humidity > 100.0 {
        temperature_c
    } else {
        dewpoint_from_rh(temperature_c, relative_humidity)
    }
}

pub(crate) fn dewpoint_from_specific_humidity(specific_humidity: f64, pressure_hpa: f64) -> f64 {
    let vapor_pressure =
        ((specific_humidity * pressure_hpa) / (0.622 + 0.378 * specific_humidity)).max(1.0e-6);
    let logarithm = (vapor_pressure / 6.112).ln();
    (B * logarithm) / (A - logarithm)
}

pub(crate) fn relative_humidity_from_specific(
    q: f64,
    pressure_hpa: f64,
    temperature_c: f64,
) -> f64 {
    let vapor = q * pressure_hpa / (0.622 + 0.378 * q);
    let saturated = 6.112 * (A * temperature_c / (B + temperature_c)).exp();
    (100. * vapor / saturated).clamp(0., 100.)
}

pub(crate) fn specific_humidity_from_dewpoint(dewpoint_c: f64, pressure_hpa: f64) -> f64 {
    let vapor_pressure = 6.112 * (A * dewpoint_c / (B + dewpoint_c)).exp();
    0.622 * vapor_pressure / (pressure_hpa - 0.378 * vapor_pressure)
}

#[test]
fn saturated_refs_rows_keep_dewpoint_exactly_at_air_temperature() {
    // REFS members 1 and 2 at 900 hPa, 2026-12-23 06Z F001.
    for t in [4.150000000000034, 3.750000000000057] {
        assert_eq!(dewpoint_from_rh(t, 100.), t);
        assert!(dewpoint_from_rh(t, 101.) > t);
        assert!(dewpoint_from_rh(t, 150.) > t);
        assert!(dewpoint_from_rh(t, 99.99) < t);
        assert!(dewpoint_from_rh(t, f64::NAN).is_nan());
    }
}
