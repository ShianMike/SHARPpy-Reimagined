//! Resample native radial codes without interpolating through missing sectors.

use rayon::prelude::*;

pub struct Radials<'a> {
    codes: &'a [u8],
    count: usize,
    gates: usize,
    starts: &'a [f64],
    ends: &'a [f64],
    gate_width: f32,
    gate_start: f32,
}

impl<'a> Radials<'a> {
    pub fn new(
        codes: &'a [u8],
        count: usize,
        gates: usize,
        starts: &'a [f64],
        ends: &'a [f64],
        gate_width: f32,
        gate_start: f32,
    ) -> Result<Self, String> {
        if count == 0
            || gates == 0
            || count.checked_mul(gates) != Some(codes.len())
            || starts.len() != count
            || ends.len() != count
            || !gate_width.is_finite()
            || gate_width <= 0.
            || !gate_start.is_finite()
            || starts.iter().chain(ends).any(|angle| !angle.is_finite())
            || starts.windows(2).any(|pair| pair[0] > pair[1])
        {
            return Err("unsupported NEXRAD geometry or units".into());
        }
        Ok(Self {
            codes,
            count,
            gates,
            starts,
            ends,
            gate_width,
            gate_start,
        })
    }

    pub fn sample(&self, bearings: &[f32], ranges: &[f32]) -> Result<Vec<u8>, String> {
        if bearings.len() != ranges.len() {
            return Err("unsupported NEXRAD projection dimensions".into());
        }
        let Self {
            codes,
            count,
            gates,
            starts,
            ends,
            gate_width,
            gate_start,
        } = *self;
        // Limit the search to starts in the same degree. A small negative
        // f32 can round to 360 after wrapping, so include that bin too.
        let bounds: Option<[usize; 362]> = (bearings.len() >= 4096 && count >= 32)
            .then(|| std::array::from_fn(|degree| starts.partition_point(|&s| s < degree as f64)));
        Ok(bearings
            .par_iter()
            .zip(ranges)
            .with_min_len(4096)
            .map(|(&azimuth, &distance)| {
                if !azimuth.is_finite() || !distance.is_finite() {
                    return 0;
                }
                let gate = ((distance - gate_start) / gate_width).floor();
                if gate < 0. || gate >= gates as f32 {
                    return 0;
                }
                let azimuth = f64::from(if (0.0..360.0).contains(&azimuth) {
                    azimuth
                } else {
                    azimuth.rem_euclid(360.)
                });
                let right = if let Some(bounds) = &bounds {
                    let degree = azimuth as usize;
                    let lo = bounds[degree];
                    lo + starts[lo..bounds[degree + 1]].partition_point(|&s| s <= azimuth)
                } else {
                    starts.partition_point(|&s| s <= azimuth)
                };
                let radial = if right == 0 { count - 1 } else { right - 1 };
                let offset = azimuth - starts[radial];
                let width = ends[radial] - starts[radial];
                if wrap_degrees(offset) < wrap_degrees(width) {
                    codes[radial * gates + gate as usize]
                } else {
                    0
                }
            })
            .collect())
    }
}

fn wrap_degrees(angle: f64) -> f64 {
    if (0.0..360.0).contains(&angle) {
        angle
    } else {
        angle.rem_euclid(360.0)
    }
}

#[cfg(test)]
mod tests;
