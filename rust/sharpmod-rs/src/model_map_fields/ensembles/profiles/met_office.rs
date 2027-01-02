//! Each MOGREPS file covers one variable. Match the run-relative member
//! position to the actual NetCDF realization across all files.
use super::*;
use sharpmod_weather::mogreps::{self, Forecast};

impl Download<'_> {
    pub(super) async fn met_profile(
        &self,
        member: u8,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        use Variable::*;
        let s = self.selection;
        let (grid, cell) = if s.model == Mogreps {
            (mogreps::Grid::Global, Cell::regular(met::GLOBAL, lat, lon))
        } else {
            (mogreps::Grid::Uk, Cell::regional(Grid::Uk, lat, lon)?)
        };
        let (width, _, _) = grid.dimensions();
        let position = [cell.index % width, cell.index / width];
        let field = Field::Member(member);
        let id = usize::from(member - s.model.first_member());
        // The pressure NetCDF files each hold the complete vertical axis.
        let fields = [
            Pressure,
            Temperature,
            Dewpoint,
            U(0),
            V(0),
            Height(500),
            AirTemp(500),
            LevelQ(500),
            U(500),
            V(500),
        ];
        let data: Vec<_> = stream::iter(fields)
            .map(|var| async move {
                let f = Forecast {
                    grid,
                    parameter: var.met_parameter()?,
                    reference_time: s.run.unix_timestamp(),
                    forecast_hour: s.hour,
                };
                let url = s.variable_url(field, var)?;
                f.column(&url, position, id, self.timeout, self.stop).await
            })
            .buffered(3)
            .try_collect()
            .await?;
        let realization = data[0].realization;
        let axis = &data[5].pressure_hpa;
        if data.iter().any(|d| d.realization != realization)
            || data[5..].iter().any(|d| d.pressure_hpa != *axis)
        {
            return Err(Error::Invalid(
                "MOGREPS files disagree on realization or pressure levels".into(),
            ));
        }
        let value = |k: usize, i: usize| {
            let v = data[k].values[i];
            if fields[k].valid(v) {
                f64::from(v)
            } else {
                f64::NAN
            }
        };
        let wind = |k: usize, i: usize| {
            let (u, v) = met::wind_components(data[k].values[i], data[k + 1].values[i]);
            (u.into(), v.into())
        };
        let surface = Surface {
            height: None,
            pressure: value(0, 0) * 0.01,
            temperature: value(1, 0),
            moisture: Moisture::Dewpoint(value(2, 0)),
            wind: wind(3, 0),
        };
        let levels = axis
            .iter()
            .enumerate()
            .map(|(i, &p)| Level {
                omega: None,
                pressure: p.into(),
                height: value(5, i),
                temperature: value(6, i),
                moisture: Moisture::Specific(value(7, i)),
                wind: wind(8, i),
            })
            .collect();
        let point = assemble(cell.latitude, cell.longitude, surface, levels)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(Profile {
            point,
            supplement: None,
            realization: Some(realization),
        })
    }
}
