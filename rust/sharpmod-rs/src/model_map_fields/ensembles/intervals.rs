//! Periods differ between the centres. DWD and MSC publish running totals,
//! NCEP and the Met Office publish disjoint intervals. Never sum running
//! totals or difference independent intervals.
use super::{
    parameters::{Product, Variable, Variable::*},
    Model,
    Model::*,
};
use numpy::ndarray::{Array2, Zip};
use sharpmod_weather::model_http::Error;

pub(super) fn append(model: Model, rows: &mut Vec<Product>) {
    if matches!(model, Naefs | Pearp) {
        return;
    }
    let mut add = |key| {
        rows.push(Product {
            key,
            inputs: &[Precipitation],
        })
    };
    if matches!(model, Icon | IconEu | IconD2) {
        add("qpf-1h");
    }
    if matches!(model, Reps | Icon | IconEu | IconD2 | MogrepsUk) {
        add("qpf-3h");
    }
    if !matches!(model, Gefs | Aigefs | Hgefs) {
        add("qpf-6h");
    }
    if !model.met_office() {
        for key in ["qpf-12h", "qpf-24h", "qpf-48h"] {
            add(key);
        }
        if model != Gefs {
            add("prate");
        }
    }
}

impl Product {
    pub(super) fn accumulated_rate(self) -> bool {
        self.key.starts_with("prate")
            && (self.inputs[0] == Precipitation
                || matches!(self.inputs[0], Native(q) if q.grib().is_some_and(|g|g.step==super::native::Step::Accumulation)))
    }

    pub(super) fn interval(self, model: Model) -> u32 {
        if self.accumulated_rate() {
            return if matches!(model, Aigefs | Hgefs | Gefs) {
                6
            } else {
                3
            };
        }
        match self.inputs[0] {
            Precipitation | ThreeHourRain => self.window(),
            _ => 0,
        }
    }

    /// For a period to be selectable, both ends must be covered by the
    /// same run. F000 is the implicit zero of a running total.
    pub(super) fn interval_available(self, model: Model, cycle: u8, hour: u32) -> bool {
        let hours = self.interval(model);
        if hours == 0 || model == Pearp {
            return true;
        }
        if hours > hour {
            return false;
        }
        match model {
            Icon | IconD2 | IconEu | Reps => model.accepts(cycle, hour - hours),
            Gefs if hours == 3 => hour <= 240 && hour % 6 == 3,
            Gefs | Aigefs | Hgefs => hour.is_multiple_of(6),
            Mogreps if hours == 1 => hour <= 132,
            _ => true,
        }
    }

    pub(super) fn combine_interval(
        self,
        model: Model,
        hour: u32,
        var: Variable,
        values: &mut Array2<f32>,
        mut read: impl FnMut(u32, Variable) -> Result<Array2<f32>, Error>,
    ) -> Result<(), Error> {
        let hours = self.interval(model);
        if hours == 0 || !matches!(var, Precipitation | ThreeHourRain | Native(_)) {
            return Ok(());
        }
        let start = hour - hours;
        if matches!(model, Reps | Icon | IconEu | IconD2) {
            if start > 0 {
                let earlier = read(start, var)?;
                Zip::from(values).and(&earlier).for_each(|v, &prev| {
                    let delta = *v - prev;
                    *v = if delta.is_finite() {
                        delta.max(0.)
                    } else {
                        f32::NAN
                    };
                });
            }
        } else {
            let mut end = hour;
            while end > start {
                let (step, input) = match model {
                    Mogreps if end > 132 => (3, ThreeHourRain),
                    Mogreps | MogrepsUk => (1, Precipitation),
                    _ => (6, Precipitation),
                };
                if end != hour {
                    *values += &read(end, input)?;
                }
                end = end.saturating_sub(step);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use numpy::ndarray::array;

    #[test]
    fn totals_preserve_missing_values_and_do_not_go_negative() {
        let (p, _) = Product::lookup(Reps, "qpf-6h-member-00").unwrap();
        let mut current = array![[9., 1., f32::NAN, 2.]];
        p.combine_interval(Reps, 9, Precipitation, &mut current, |hour, input| {
            assert_eq!((hour, input), (3, Precipitation));
            Ok(array![[5., 1.00001, 4., f32::NAN]])
        })
        .unwrap();
        assert_eq!(current[[0, 0]], 4.);
        assert_eq!(current[[0, 1]], 0.);
        assert!(current[[0, 2]].is_nan() && current[[0, 3]].is_nan());
        assert!(!p.available_at(Icon, 6, 9));
        assert!(p.available_at(Icon, 6, 12));
    }

    #[test]
    fn sum_independent_periods_and_cross_the_mogreps_cadence_change() {
        let (p, _) = Product::lookup(Mogreps, "qpf-6h").unwrap();
        let mut current = array![[3.]];
        let mut read = Vec::new();
        p.combine_interval(Mogreps, 135, ThreeHourRain, &mut current, |hour, v| {
            read.push((hour, v));
            Ok(array![[1.]])
        })
        .unwrap();
        assert_eq!(
            read,
            [
                (132, Precipitation),
                (131, Precipitation),
                (130, Precipitation)
            ]
        );
        assert_eq!(current[[0, 0]], 6.);
        let (p, _) = Product::lookup(Gefs, "qpf-24h").unwrap();
        assert!(!p.available_at(Gefs, 0, 27));
        assert!(p.available_at(Gefs, 0, 30));
        p.combine_interval(Gefs, 30, Precipitation, &mut current, |hour, v| {
            assert!([12, 18, 24].contains(&hour));
            assert_eq!(v, Precipitation);
            Ok(array![[6.]])
        })
        .unwrap();
        assert_eq!(current[[0, 0]], 24.);
    }
}
