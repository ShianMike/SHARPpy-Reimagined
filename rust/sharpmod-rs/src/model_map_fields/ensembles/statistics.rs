use super::{
    parameters::{PearpField, Variable},
    pearp::phase::Votes,
    sources::Field,
    Model,
};
use crate::grib::ensemble_grid::Grid;
use sharpmod_weather::model_http::Error;

pub(super) struct Values {
    pub grid: Grid,
    pub values: Vec<f32>,
    pub spread: Option<Vec<f32>>,
}

/// Fixed-size statistics per cell, independent of the number of members.
/// A missing value in any member leaves a hole instead of silently changing N.
pub(super) struct Accumulator {
    model: Model,
    field: Field,
    variable: Variable,
    grid: Option<Grid>,
    seen: u64,
    perturbations: bool,
    mean: Vec<f64>,
    m2: Vec<f64>,
    modes: Vec<Votes>,
}

impl Accumulator {
    pub fn new(model: Model, field: Field, variable: Variable) -> Self {
        Self {
            model,
            field,
            variable,
            grid: None,
            seen: 0,
            perturbations: false,
            mean: Vec::new(),
            m2: Vec::new(),
            modes: Vec::new(),
        }
    }

    pub(super) fn gefs_perturbations(&mut self) {
        self.perturbations = true;
    }

    fn aggregate(&self) -> bool {
        if matches!(self.variable,Variable::Native(q) if q.distribution()) {
            return false;
        }
        self.perturbations
            || !self.model.published_stats() && !matches!(self.field, Field::Member(_))
    }

    pub fn push(&mut self, grid: Grid, id: u8, values: &[f32]) -> Result<(), Error> {
        if id >= 64
            || (self.perturbations && id == 0)
            || self.seen & (1u64 << id) != 0
            || self.grid.is_some_and(|g| g != grid)
            || values.is_empty()
            || (self.seen != 0 && values.len() != self.mean.len().max(self.modes.len()))
        {
            return Err(Error::Invalid(
                "Duplicate member or incompatible ensemble grid".into(),
            ));
        }
        if matches!(self.field, Field::Member(wanted) if wanted!=id)
            || (self.aggregate() && !self.model.member_range().contains(&id))
        {
            return Err(Error::Invalid("Incorrect ensemble realization".into()));
        }
        let aggregate = self.aggregate();
        if matches!(self.variable, Variable::Pe(PearpField::PhaseType(_))) {
            self.grid = Some(grid);
            if aggregate {
                if self.seen == 0 {
                    self.modes.resize(values.len(), Votes::default());
                }
                for (votes, &value) in self.modes.iter_mut().zip(values) {
                    votes.add(value);
                }
            } else {
                self.mean = values
                    .iter()
                    .map(|&v| {
                        if self.variable.valid(v) {
                            f64::from(v.round())
                        } else {
                            f64::NAN
                        }
                    })
                    .collect();
            }
            self.seen |= 1u64 << id;
            return Ok(());
        }
        // A direction has no arithmetic mean. Average unit vectors, and
        // leave exactly opposing directions undefined.
        if aggregate && matches!(self.variable,Variable::Native(q) if q.direction()) {
            if self.seen == 0 {
                self.grid = Some(grid);
                self.mean.resize(values.len(), 0.);
                self.m2.resize(values.len(), 0.);
            }
            for ((sin, cos), &v) in self.mean.iter_mut().zip(&mut self.m2).zip(values) {
                let angle = if self.variable.valid(v) {
                    f64::from(v).to_radians()
                } else {
                    f64::NAN
                };
                let (s, c) = angle.sin_cos();
                *sin += s;
                *cos += c;
            }
            self.seen |= 1u64 << id;
            return Ok(());
        }
        let published_spread = !aggregate && self.field == Field::Spread;
        let valid = |x: f32| {
            if if published_spread {
                (0.0..=120.0).contains(&x)
            } else {
                self.variable.valid(x)
            } {
                f64::from(x)
            } else {
                f64::NAN
            }
        };
        if self.seen == 0 {
            self.grid = Some(grid);
            self.mean = values.iter().copied().map(valid).collect();
            if aggregate && self.variable == Variable::Temperature {
                self.m2 = vec![0.; values.len()];
            }
        } else if aggregate {
            let count = f64::from(self.seen.count_ones() + 1);
            for (i, (mean, &v)) in self.mean.iter_mut().zip(values).enumerate() {
                let t = valid(v);
                let delta = t - *mean;
                *mean += delta / count;
                if let Some(m2) = self.m2.get_mut(i) {
                    *m2 += delta * (t - *mean);
                }
            }
        } else {
            return Err(Error::Invalid(
                "Multiple records for a single ensemble field".into(),
            ));
        }
        self.seen |= 1u64 << id;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Values, Error> {
        let expected = if self.perturbations {
            30
        } else if self.aggregate() {
            self.model.members()
        } else {
            1
        };
        if matches!(self.variable,Variable::Native(q) if q.direction()) {
            for (sin, cos) in self.mean.iter_mut().zip(self.m2.drain(..)) {
                *sin = if sin.hypot(cos) < 1e-10 {
                    f64::NAN
                } else {
                    sin.atan2(cos).to_degrees().rem_euclid(360.)
                };
            }
        }
        if !self.modes.is_empty() {
            self.mean = self
                .modes
                .into_iter()
                .map(|v| f64::from(v.result()))
                .collect();
        }
        if self.seen.count_ones() as usize != expected || !self.mean.iter().any(|v| v.is_finite()) {
            return Err(Error::Invalid(
                "Incomplete ensemble or no valid data".into(),
            ));
        }
        let spread = (!self.m2.is_empty()).then(|| {
            self.m2
                .into_iter()
                .map(|v| (v / expected as f64).sqrt() as f32)
                .collect()
        });
        let values = self.mean.into_iter().map(|v| v as f32).collect();
        Ok(Values {
            grid: self.grid.expect("validated non-empty ensemble"),
            values,
            spread,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spread_uses_temperature_differences_and_a_fixed_member_count() {
        let mut a = Accumulator::new(Model::MogrepsUk, Field::Spread, Variable::Temperature);
        for (i, t) in [273.15, 276.15, 270.15].into_iter().enumerate() {
            a.push(
                Grid::Uk,
                i as u8 + 1,
                &[t, if i == 2 { f32::NAN } else { t }],
            )
            .unwrap();
        }
        let result = a.finish().unwrap();
        assert!((result.values[0] - 273.15).abs() < 0.001);
        assert!(result.values[1].is_nan());
        let spread = result.spread.unwrap();
        assert!((spread[0] - 6f32.sqrt()).abs() < 0.001);
        assert!(spread[1].is_nan());
        let mut published = Accumulator::new(Model::Hgefs, Field::Spread, Variable::Temperature);
        published.push(Grid::Mesh, 0, &[0., 5.]).unwrap();
        assert_eq!(published.finish().unwrap().values, [0., 5.]);
    }

    #[test]
    fn directions_wrap_at_north_and_cancel_when_balanced() {
        let variable = super::super::parameters::Product::lookup(Model::MogrepsUk, "dir-10m")
            .unwrap()
            .0
            .inputs[0];
        let mut a = Accumulator::new(Model::MogrepsUk, Field::Mean, variable);
        for (n, angle) in [359., 1., 3.].into_iter().enumerate() {
            a.push(Grid::Uk, n as u8 + 1, &[angle, n as f32 * 120.])
                .unwrap();
        }
        let result = a.finish().unwrap();
        assert!((result.values[0] - 1.).abs() < 0.001);
        assert!(result.values[1].is_nan());
        let mut selected = Accumulator::new(Model::MogrepsUk, Field::Member(1), variable);
        selected.push(Grid::Uk, 1, &[359.]).unwrap();
        assert_eq!(selected.finish().unwrap().values, [359.]);
    }

    #[test]
    fn rejects_partial_duplicate_and_wrong_members() {
        let mut a = Accumulator::new(Model::Reps, Field::Mean, Variable::Temperature);
        a.push(Grid::Rotated, 0, &[288.]).unwrap();
        assert!(a.push(Grid::Rotated, 0, &[288.]).is_err());
        assert!(a.push(Grid::Rotated, 21, &[288.]).is_err());
        assert!(a.push(Grid::Mesh, 1, &[288.]).is_err());
        assert!(a.finish().is_err());
    }
}
