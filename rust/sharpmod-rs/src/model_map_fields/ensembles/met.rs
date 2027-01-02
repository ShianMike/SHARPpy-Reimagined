use super::{
    download::Download,
    parameters::Variable,
    sources::Field,
    statistics::{Accumulator, Values},
    Model,
};
use crate::grib::ensemble_grid::Grid;
use sharpmod_weather::{model_http::Error, mogreps};

pub(super) const GLOBAL: Grid = Grid::Global {
    width: 1280,
    height: 960,
    lon: -179.859375,
    lat: -89.90625,
    dx: 0.28125,
    dy: 0.1875,
};

impl Download<'_> {
    async fn met_data(&self, field: Field, var: Variable) -> Result<mogreps::Data, Error> {
        let s = self.selection;
        let forecast = mogreps::Forecast {
            grid: if s.model == Model::Mogreps {
                mogreps::Grid::Global
            } else {
                mogreps::Grid::Uk
            },
            parameter: var.met_parameter()?,
            reference_time: s.run.unix_timestamp(),
            forecast_hour: s.hour,
        };
        let selected = match field {
            Field::Member(i) => Some(usize::from(i - s.model.first_member())),
            _ => None,
        };
        let coordinate = match var {
            Variable::Native(field) => field.coordinate(),
            _ => var.pressure_level(),
        };
        // A single global member needs 1/18 of the surface data. Read its
        // chunks as we already do for levels. Integer masks use the full reader.
        let mask = matches!(forecast.parameter,mogreps::Parameter::Additional(q) if q.file=="landsea_mask");
        if coordinate.is_some() || (selected.is_some() && s.model == Model::Mogreps && !mask) {
            return forecast
                .plane(
                    &s.variable_url(field, var)?,
                    coordinate,
                    selected,
                    self.timeout,
                    self.stop,
                )
                .await;
        }
        let bytes = self.file(field, var).await?;
        let mut data = forecast.surface(bytes).map_err(Error::Invalid)?;
        if let Some(index) = selected {
            let (w, h, _) = forecast.grid.dimensions();
            data.ids = vec![data.ids[index]];
            data.values = data.values[index * w * h..(index + 1) * w * h].to_vec();
        }
        Ok(data)
    }

    pub(super) async fn met_office(
        &self,
        field: Field,
        var: Variable,
    ) -> Result<Vec<(Variable, Values)>, Error> {
        let s = self.selection;
        let geometry = if s.model == Model::Mogreps {
            GLOBAL
        } else {
            Grid::Uk
        };
        let mut first = Accumulator::new(s.model, field, var);
        let (data, wind) = if let Variable::U(level) = var {
            let (mut speed, mut bearing) = futures_util::future::try_join(
                self.met_data(field, var),
                self.met_data(field, Variable::V(level)),
            )
            .await?;
            if speed.ids != bearing.ids || speed.values.len() != bearing.values.len() {
                return Err(Error::Invalid("MOGREPS wind members differ".into()));
            }
            for (v, d) in speed.values.iter_mut().zip(&mut bearing.values) {
                (*v, *d) = wind_components(*v, *d);
            }
            (speed, Some((Variable::V(level), bearing)))
        } else {
            (self.met_data(field, var).await?, None)
        };
        let cells = data.values.len() / data.ids.len();
        let mut second = wind
            .as_ref()
            .map(|(key, _)| Accumulator::new(s.model, field, *key));
        for (offset, values) in data.values.chunks_exact(cells).enumerate() {
            let id = match field {
                Field::Member(id) => id,
                _ => s.model.first_member() + offset as u8,
            };
            first.push(geometry, id, values)?;
            if let (Some(stats), Some((_, bearing))) = (&mut second, &wind) {
                stats.push(
                    geometry,
                    id,
                    &bearing.values[offset * cells..(offset + 1) * cells],
                )?;
            }
        }
        let mut outputs = vec![(var, first.finish()?)];
        if let (Some(stats), Some((key, _))) = (second, wind) {
            outputs.push((key, stats.finish()?));
        }
        Ok(outputs)
    }
}

// Convert each member before averaging so wind from 359° and 1° stays northerly.
pub(super) fn wind_components(speed: f32, bearing: f32) -> (f32, f32) {
    if !Variable::Speed.valid(speed) || !(0.0..=360.0).contains(&bearing) {
        return (f32::NAN, f32::NAN);
    }
    let (sin, cos) = bearing.to_radians().sin_cos();
    (-speed * sin, -speed * cos)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meteorological_direction_wraps_at_north() {
        let (u, v) = wind_components(10., 359.);
        let (a, b) = wind_components(10., 1.);
        assert!((u + a).abs() < 0.001 && v + b < -19.99);
        assert_eq!(wind_components(4., 90.).0, -4.);
        assert!(wind_components(9999., 10.).0.is_nan());
    }
}
