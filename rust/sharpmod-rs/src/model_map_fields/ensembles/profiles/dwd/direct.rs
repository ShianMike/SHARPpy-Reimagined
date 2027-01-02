//! Read only fields absent from the EPS distribution when the point
//! service has not yet indexed this cycle. Bound in-flight GRIB buffers.
use super::*;
use crate::grib::{
    ensemble_grid::{decode_icon, Record},
    PyEccodesGuard,
};
use chrono::DateTime;
use oxidize_nwp::Query;
use sharpmod_weather::model_http::ModelClient;

impl Selection {
    fn deterministic_url(self, record: Record) -> Result<String, Error> {
        let model = if self.model == Icon {
            "icon"
        } else {
            "icon-eu"
        };
        let run = DateTime::from_timestamp(self.run.unix_timestamp(), 0)
            .ok_or_else(|| Error::Invalid("Invalid ICON cycle".into()))?;
        let (hour, name, pressure) = match record {
            Record::Latitude => (0, "CLAT", None),
            Record::Longitude => (0, "CLON", None),
            Record::Data(v, _) => (self.hour as u16, v.dwd()?, v.pressure_level()),
        };
        let query = Query::new(model, run, hour).product("grib2").variable(name);
        super::super::super::sources::resolve(match pressure {
            Some(p) => query.level(p.to_string()),
            None => query,
        })
    }
}

impl Download<'_> {
    async fn deterministic_values(
        &self,
        record: Record,
        index: Option<usize>,
    ) -> Result<Vec<f32>, Error> {
        let url = self.selection.deterministic_url(record)?;
        let bytes = ModelClient::shared()
            .fetch(&url, self.timeout, 12 << 20, None, self.stop)
            .await?;
        let _guard = PyEccodesGuard::try_acquire_cancellable(&|| (self.stop)().unwrap_or(true))
            .map_err(|e| e.map_or(Error::Cancelled, |err| Error::Invalid(err.to_string())))?;
        decode_icon(self.library, &bytes, self.selection, record, index)
            .map_err(|e| Error::Invalid(format!("{record:?}: {e}")))
    }

    pub(super) async fn direct_column(&self, cell: Cell) -> Result<Column, Error> {
        let (lat, lon) = tokio::try_join!(
            self.deterministic_values(Record::Latitude, None),
            self.deterministic_values(Record::Longitude, None)
        )?;
        let s = self.selection;
        let target = Cell::nearest(
            &lat,
            &lon,
            cell.latitude,
            cell.longitude,
            if s.model == Icon { 20. } else { 10. },
        )?;
        drop((lat, lon));
        let native = s.member_fields();
        let extra = single_run::LEVELS
            .iter()
            .flat_map(|&p| [AirTemp(p), Height(p), LevelRh(p), U(p), V(p)])
            .filter(|v| !native.contains(v))
            .chain((s.model == IconEu).then_some(Humidity));
        let values = stream::iter(extra)
            .map(|v| async move {
                let data = self
                    .deterministic_values(Record::Data(v, Field::Mean), Some(target.index))
                    .await?;
                if !v.valid(data[0]) {
                    return Err(Error::Invalid(format!("Invalid deterministic ICON {v:?}")));
                }
                Ok((v, f64::from(data[0])))
            })
            .buffer_unordered(5)
            .try_collect()
            .await?;
        Ok(Column {
            provider: "DWD Open Data",
            cell,
            values,
            latitude: target.latitude,
            longitude: target.longitude,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_grid_and_valid_time_are_independent_of_the_member() {
        let s = Selection {
            model: IconEu,
            run: OffsetDateTime::from_unix_timestamp(1798632000).unwrap(),
            hour: 6,
        };
        let field = |v| s.deterministic_url(Record::Data(v, Field::Mean)).unwrap();
        assert!(field(LevelRh(500)).ends_with(
            "/icon-eu/p/RELHUM/lvt1/100/lv1/50000/r/2026-12-30T12%3A00/s/PT006H00M.grib2"
        ));
        assert!(field(Humidity)
            .ends_with("/icon-eu/p/RELHUM_2M/r/2026-12-30T12%3A00/s/PT006H00M.grib2"));
        assert!(Selection { model: Icon, ..s }
            .deterministic_url(Record::Latitude)
            .unwrap()
            .ends_with("/icon/p/CLAT/r/2026-12-30T12%3A00/s/PT000H00M.grib2"));
    }
}
