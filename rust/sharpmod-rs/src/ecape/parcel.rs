//! Analytic ECAPE for parcels whose undiluted ascent has already been analyzed.

use super::{dilution_profile, inflow, specific_humidity, KNOTS_PER_MPS};
use std::f64::consts::PI;

pub(crate) struct ParcelBounds {
    pub cape: f64,
    pub lfc_agl: f64,
    pub el_agl: f64,
}

/// Share the environmental dilution profile and Bunkers inflow across the rows.
pub(crate) fn parcel_values(
    columns: [&[f64]; 6],
    surface: usize,
    missing: f64,
    parcels: &[ParcelBounds],
) -> Vec<Option<f64>> {
    let environment = ParcelEnvironment::new(columns, surface, missing);
    parcels
        .iter()
        .map(|bounds| match bounds.cape {
            0. => Some(0.),
            _ => environment.as_ref()?.ecape(bounds),
        })
        .collect()
}

struct ParcelEnvironment {
    height: Vec<f64>,
    dilution: Vec<f64>,
    inflow: f64,
}

fn clean_surface_profile(
    columns: [&[f64]; 4],
    surface: usize,
    surface_height: f64,
    missing: f64,
) -> Option<[Vec<f64>; 4]> {
    let mut clean: [Vec<f64>; 4] = std::array::from_fn(|_| Vec::new());
    for index in surface..columns[0].len() {
        let row = columns.map(|column| column[index]);
        if row[0] > 0. && row.iter().all(|v| v.is_finite() && *v != missing) {
            for (column, value) in clean.iter_mut().zip(row) {
                column.push(value);
            }
        }
    }
    let [p, height, ..] = &clean;
    if height.len() < 3
        || height[0] != surface_height
        || height.windows(2).any(|pair| pair[0] > pair[1])
        || p.windows(2).any(|pair| pair[0] < pair[1])
    {
        return None;
    }
    Some(clean)
}

impl ParcelEnvironment {
    fn new(columns: [&[f64]; 6], surface: usize, missing: f64) -> Option<Self> {
        let [p, z, t, td, u, v] = columns;
        let surface_height = *z.get(surface)?;
        if columns.iter().any(|column| column.len() != p.len()) {
            return None;
        }
        let [wind_p, wind_z, mut u, mut v] =
            clean_surface_profile([p, z, u, v], surface, surface_height, missing)?;
        for value in u.iter_mut().chain(&mut v) {
            *value /= KNOTS_PER_MPS;
        }
        let inflow = inflow::storm_relative(&wind_p, &wind_z, &u, &v)?;

        let [p, height, mut t, mut td] =
            clean_surface_profile([p, z, t, td], surface, surface_height, missing)?;
        for value in t.iter_mut().chain(&mut td) {
            *value += 273.15;
        }
        let humidity: Vec<_> = p
            .iter()
            .zip(td)
            .map(|(&p, td)| specific_humidity(p, td))
            .collect();
        let dilution = dilution_profile(&p, &height, &t, &humidity);
        Some(Self {
            height,
            dilution,
            inflow,
        })
    }

    fn ecape(&self, bounds: &ParcelBounds) -> Option<f64> {
        let ParcelBounds {
            cape,
            lfc_agl,
            el_agl,
        } = *bounds;
        let bottom = self.height[0] + lfc_agl;
        let top = self.height[0] + el_agl;
        if !cape.is_finite()
            || cape < 0.
            || !(0. <= lfc_agl && lfc_agl < el_agl && 0. < top && top <= *self.height.last()?)
        {
            return None;
        }
        let ncape: f64 = self
            .height
            .windows(2)
            .zip(self.dilution.windows(2))
            .filter_map(|(z, n)| {
                let start = bottom.max(z[0]);
                let end = top.min(z[1]);
                (start < end).then(|| {
                    let midpoint = (start + end) * 0.5;
                    let mean = n[0] + (n[1] - n[0]) * (midpoint - z[0]) / (z[1] - z[0]);
                    mean * (end - start)
                })
            })
            .sum();
        if !ncape.is_finite() {
            return None;
        }
        let wind_squared = self.inflow.powi(2);
        if wind_squared < 1e-10 {
            return Some(0.);
        }
        // Use the application's ECAPE reference constants and EL in metres MSL.
        let psi =
            (0.18 * 0.8_f64.powi(2) * PI.powi(2) * 120.) / (4. * (1. / 3.) * 1.6_f64.powi(2) * top);
        let a = psi / wind_squared;
        let term = 1. + psi + 2. * a * ncape;
        let root = (term.powi(2) + 8. * a * (cape - psi * ncape))
            .max(0.)
            .sqrt();
        let value = wind_squared * 0.5 + (-term + root) / (4. * a);
        value.is_finite().then(|| value.clamp(0., cape))
    }
}
