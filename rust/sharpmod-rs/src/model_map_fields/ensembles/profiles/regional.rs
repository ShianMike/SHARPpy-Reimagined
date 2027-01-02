//! REPS groups 21 members in one GRIB per field. DWD publishes one member
//! per file. Both paths validate native record identities before sampling.
use super::super::statistics::Accumulator;
use super::*;
use crate::grib::{
    ensemble_grid::{decode_at, Record},
    PyEccodesGuard,
};
use crate::model_field_cache::Cache;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

// A Canadian field file already includes every member. Keep only the
// sampled values, keyed by the actual cell, cycle, and forecast hour.
type Samples = HashMap<Variable, Vec<(u8, f32)>>;
type SampleCache = Cache<(Selection, usize), Samples>;
static REPS: LazyLock<Arc<SampleCache>> = LazyLock::new(|| Cache::new(1 << 20, 16));

pub(crate) fn clear_cache() {
    REPS.clear();
}

const CANADA: &[u16] = &[1000, 925, 850, 700, 500, 250, 200, 100, 50];
const GERMANY: &[u16] = &[1000, 975, 950, 850, 700, 500];

impl Download<'_> {
    pub(super) fn sample(
        &self,
        bytes: &[u8],
        var: Variable,
        field: Field,
        cell: Cell,
    ) -> Result<Vec<(u8, f32)>, Error> {
        let _guard = PyEccodesGuard::try_acquire_cancellable(&|| (self.stop)().unwrap_or(true))
            .map_err(|e| e.map_or(Error::Cancelled, |err| Error::Invalid(err.to_string())))?;
        let decoded = decode_at(
            self.library,
            bytes,
            self.selection,
            Record::Data(var, field),
            Some((cell.grid, cell.index)),
        )
        .map_err(|e| Error::Invalid(format!("{var:?}: {e}")))?;
        Ok(decoded
            .members
            .into_iter()
            .map(|(id, values)| (id, values[0]))
            .collect())
    }

    async fn samples(
        &self,
        field: Field,
        cell: Cell,
        pressures: &[u16],
        humidity: Variable,
    ) -> Result<Samples, Error> {
        use Variable::*;
        let mut vars = vec![Pressure, Temperature, humidity, U(0), V(0)];
        for &p in pressures {
            vars.extend([Height(p), AirTemp(p), LevelRh(p), U(p), V(p)]);
        }
        let mut downloads = stream::iter(vars)
            .map(|var| async move { self.file(field, var).await.map(|bytes| (var, bytes)) })
            .buffer_unordered(6);
        let mut data = HashMap::new();
        while let Some((var, bytes)) = downloads.try_next().await? {
            let value = self.sample(&bytes, var, field, cell)?;
            data.insert(var, value);
        }
        Ok(data)
    }

    pub(super) fn regional_profile(
        &self,
        runtime: &tokio::runtime::Runtime,
        field: Field,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        use Variable::*;
        let (cell, pressures, humidity, samples) = match self.selection.model {
            Reps => {
                let cell = Cell::regional(Grid::Rotated, lat, lon)?;
                let samples = super::super::download::cached(
                    &REPS,
                    (self.selection, cell.index),
                    self.stop,
                    |stop| {
                        let d = Download { stop, ..*self };
                        let data =
                            runtime.block_on(d.samples(Field::Mean, cell, CANADA, Humidity))?;
                        let size = data.capacity() * size_of::<(Variable, Vec<(u8, f32)>)>()
                            + data
                                .values()
                                .map(|v| v.capacity() * size_of::<(u8, f32)>())
                                .sum::<usize>();
                        Ok((data, size))
                    },
                )?;
                (cell, CANADA, Humidity, samples)
            }
            IconD2 => {
                let cell = runtime.block_on(self.mesh_cell(lat, lon))?;
                let data = runtime.block_on(self.samples(field, cell, GERMANY, Dewpoint))?;
                (cell, GERMANY, Dewpoint, Arc::new(data))
            }
            _ => unreachable!(),
        };
        let mut data = HashMap::with_capacity(samples.len());
        for (&var, values) in samples.iter() {
            let mut stats = Accumulator::new(self.selection.model, field, var);
            for &(id, value) in values {
                if !matches!(field, Field::Member(target) if id!=target) {
                    stats.push(cell.grid, id, &[value])?;
                }
            }
            let value = stats
                .finish()
                .map_err(|_| Error::Invalid(format!("Incomplete ensemble data at {var:?}")))?
                .values[0];
            data.insert(var, f64::from(value));
        }
        let wind = |p| {
            let (u, v) = (data[&U(p)], data[&V(p)]);
            if cell.grid == Grid::Rotated {
                let (u, v) =
                    render::earth_relative(cell.longitude, cell.latitude, u as f32, v as f32);
                (u.into(), v.into())
            } else {
                (u, v)
            }
        };
        let surface = Surface {
            height: None,
            pressure: data[&Pressure] * 0.01,
            temperature: data[&Temperature],
            moisture: if humidity == Humidity {
                Moisture::Relative(data[&humidity])
            } else {
                Moisture::Dewpoint(data[&humidity])
            },
            wind: wind(0),
        };
        let levels = pressures
            .iter()
            .map(|&p| Level {
                omega: None,
                pressure: p.into(),
                height: data[&Height(p)],
                temperature: data[&AirTemp(p)],
                moisture: Moisture::Relative(data[&LevelRh(p)]),
                wind: wind(p),
            })
            .collect();
        let point = assemble(cell.latitude, cell.longitude, surface, levels)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(Profile {
            point,
            supplement: None,
            realization: match field {
                Field::Member(id) => Some(id.into()),
                _ => None,
            },
        })
    }
}
