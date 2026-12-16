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
    // Skip building the full thermo + Bunkers inflow workspace when no parcel
    // has positive CAPE (e.g. stable / nocturnal / winter columns).
    if parcels.iter().all(|bounds| bounds.cape == 0.) {
        return vec![Some(0.); parcels.len()];
    }
    let environment = ParcelEnvironment::new(columns, surface, missing, parcels);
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
    max_height: f64,
    dilution: Vec<f64>,
    inflow: f64,
}

fn clean_surface_profile(
    columns: [&[f64]; 4],
    surface: usize,
    surface_height: f64,
    missing: f64,
) -> Option<[Vec<f64>; 4]> {
    let cap = columns[0].len().saturating_sub(surface);
    let mut clean: [Vec<f64>; 4] = std::array::from_fn(|_| Vec::with_capacity(cap));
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
    fn new(
        columns: [&[f64]; 6],
        surface: usize,
        missing: f64,
        parcels: &[ParcelBounds],
    ) -> Option<Self> {
        let [p, z, t, td, u, v] = columns;
        let surface_height = *z.get(surface)?;
        if columns.iter().any(|column| column.len() != p.len()) {
            return None;
        }
        let [p, mut height, mut t, mut td] =
            clean_surface_profile([p, z, t, td], surface, surface_height, missing)?;
        let max_height = *height.last()?;

        // Only evaluate liquid saturation and cumulative MSE up to the highest
        // valid parcel EL rather than into the unused upper stratosphere.
        let mut max_valid_top = 0.0_f64;
        let mut any_valid_parcel = false;
        for bounds in parcels {
            if bounds.cape.is_finite() && bounds.cape > 0. {
                let top = surface_height + bounds.el_agl;
                if 0. <= bounds.lfc_agl
                    && bounds.lfc_agl < bounds.el_agl
                    && 0. < top
                    && top <= max_height
                {
                    any_valid_parcel = true;
                    max_valid_top = max_valid_top.max(top);
                }
            }
        }
        if !any_valid_parcel {
            return None;
        }

        let [wind_p, wind_z, mut u, mut v] =
            clean_surface_profile([columns[0], z, u, v], surface, surface_height, missing)?;
        for value in u.iter_mut().chain(&mut v) {
            *value /= KNOTS_PER_MPS;
        }
        let inflow = inflow::storm_relative(&wind_p, &wind_z, &u, &v)?;

        let active_len = height
            .partition_point(|&h| h < max_valid_top)
            .saturating_add(1)
            .min(height.len())
            .max(2);
        height.truncate(active_len);
        for value in t[..active_len].iter_mut().chain(&mut td[..active_len]) {
            *value += 273.15;
        }
        let humidity: Vec<_> = p[..active_len]
            .iter()
            .zip(&td[..active_len])
            .map(|(&pres, &dew)| specific_humidity(pres, dew))
            .collect();
        let dilution = dilution_profile(&p[..active_len], &height, &t[..active_len], &humidity);
        Some(Self {
            height,
            max_height,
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
            || !(0. <= lfc_agl && lfc_agl < el_agl && 0. < top && top <= self.max_height)
        {
            return None;
        }
        let first_seg = self
            .height
            .partition_point(|&h| h <= bottom)
            .saturating_sub(1);
        let mut ncape = 0.0;
        for idx in first_seg..self.height.len() - 1 {
            let z0 = self.height[idx];
            if z0 >= top {
                break;
            }
            let z1 = self.height[idx + 1];
            let start = bottom.max(z0);
            let end = top.min(z1);
            if start < end {
                let midpoint = (start + end) * 0.5;
                let n0 = self.dilution[idx];
                let n1 = self.dilution[idx + 1];
                let mean = n0 + (n1 - n0) * (midpoint - z0) / (z1 - z0);
                ncape += mean * (end - start);
            }
        }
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
