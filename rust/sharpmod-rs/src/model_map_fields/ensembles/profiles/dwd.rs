//! DWD publishes surface members globally and selected pressure fields in
//! Europe. Keep the member observations separate from the shared ICON data.
use super::*;
use crate::model_field_cache::Cache;
use pyo3::{prelude::*, types::PyDict};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};
use Variable::*;

mod direct;
mod single_run;

type Values = HashMap<Variable, f64>;
struct Column {
    provider: &'static str,
    cell: Cell,
    values: Values,
    latitude: f64,
    longitude: f64,
}

// Only the deterministic column is shared. Never cache a member as a
// substitute for another member at this point.
type ColumnCache = Cache<(Selection, u64, u64, String), Column>;
static COLUMNS: LazyLock<Arc<ColumnCache>> = LazyLock::new(|| Cache::new(1 << 20, 32));

pub(super) fn clear_cache() {
    COLUMNS.clear();
}

impl Selection {
    fn member_fields(self) -> Vec<Variable> {
        let mut fields = vec![Pressure, Temperature, U(0), V(0)];
        if self.model == Icon {
            fields.push(Dewpoint);
        } else if self.run.hour().is_multiple_of(12) {
            for p in [850, 500, 300] {
                fields.extend([AirTemp(p), Height(p), U(p), V(p)]);
            }
        } else if self.hour != 0 && self.hour.is_multiple_of(6) {
            for p in [850, 500] {
                fields.extend([AirTemp(p), U(p), V(p)]);
            }
        }
        fields
    }

    fn complement(self) -> &'static str {
        if self.model == Icon {
            "Deterministic ICON at all pressure levels. Only the surface is member-specific."
        } else if self.run.hour().is_multiple_of(12) {
            "Deterministic ICON-EU for humidity and levels other than 850, 500 and 300 hPa. Member temperature, height and wind at those levels."
        } else if self.hour != 0 && self.hour.is_multiple_of(6) {
            "Deterministic ICON-EU for humidity, height and levels other than 850 and 500 hPa. Member temperature and wind at those levels."
        } else {
            "Deterministic ICON-EU for humidity and all pressure levels. Only surface pressure, temperature and wind are member-specific."
        }
    }
}

impl Download<'_> {
    async fn member_column(&self, id: u8, cell: Cell) -> Result<Values, Error> {
        let field = Field::Member(id);
        let mut files = stream::iter(self.selection.member_fields())
            .map(|var| async move { self.file(field, var).await.map(|bytes| (var, bytes)) })
            .buffer_unordered(4);
        let mut values = Values::new();
        while let Some((var, file)) = files.try_next().await? {
            let records = self.sample(&file, var, field, cell)?;
            let [(member, value)] = records.as_slice() else {
                return Err(Error::Invalid(format!(
                    "Expected one DWD member at {var:?}"
                )));
            };
            if *member != id || !var.valid(*value) {
                return Err(Error::Invalid(format!(
                    "Invalid DWD member value at {var:?}"
                )));
            }
            values.insert(var, f64::from(*value));
        }
        Ok(values)
    }

    pub(super) fn dwd_profile(
        &self,
        runtime: &tokio::runtime::Runtime,
        id: u8,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        let s = self.selection;
        let (access, scope) = Python::attach(|py| -> PyResult<_> {
            let module = PyModule::import(py, "sharpmod.providers.openmeteo_access")?;
            let access = module.call_method0("resolve_access")?;
            access.call_method0("require_ready")?;
            let scope = access
                .call_method0("credential_scope")?
                .extract::<String>()?;
            Ok((access.unbind(), scope))
        })
        .map_err(single_run::failure)?;
        let column = super::super::download::cached(
            &COLUMNS,
            (s, lat.to_bits(), lon.to_bits(), scope),
            self.stop,
            |stop| {
                let d = Download { stop, ..*self };
                let cell = runtime.block_on(d.mesh_cell(lat, lon))?;
                if stop().map_err(Error::Invalid)? {
                    return Err(Error::Cancelled);
                }
                let column =
                    match Python::attach(|py| single_run::read(py, access.bind(py), s, cell)) {
                        Ok(column) => column,
                        // The public index can lag DWD by several hours. Do not
                        // silently exchange a failed run for a different cycle.
                        Err(e)
                            if e.to_string()
                                .contains("The requested model run is not available") =>
                        {
                            runtime.block_on(d.direct_column(cell))?
                        }
                        Err(e) => return Err(single_run::failure(e)),
                    };
                let bytes =
                    size_of::<Column>() + column.values.capacity() * size_of::<(Variable, f64)>();
                Ok((column, bytes))
            },
        )?;
        let mut values = column.values.clone();
        values.extend(runtime.block_on(self.member_column(id, column.cell))?);
        let mut result = global::profile(column.cell, values, single_run::LEVELS, Some(id.into()))?;
        result.supplement = Some(Supplement {
            provider: column.provider,
            source: s.complement(),
            latitude: column.latitude,
            longitude: column.longitude,
        });
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_levels_follow_dwd_cycle_and_step_inventory() {
        let s = |model, cycle, hour| Selection {
            model,
            run: OffsetDateTime::UNIX_EPOCH + time::Duration::hours(cycle),
            hour,
        };
        assert_eq!(
            s(Icon, 0, 6).member_fields(),
            [Pressure, Temperature, U(0), V(0), Dewpoint]
        );
        for cycle in [0, 12] {
            let fields = s(IconEu, cycle, 1).member_fields();
            assert!(fields.contains(&Height(300)) && fields.contains(&AirTemp(500)));
            assert_eq!(fields.len(), 16);
        }
        for cycle in [6, 18] {
            let fields = s(IconEu, cycle, 12).member_fields();
            assert!(fields.contains(&U(850)) && !fields.contains(&Height(850)));
            assert_eq!(fields.len(), 10);
            for hour in [0, 1, 75] {
                assert_eq!(s(IconEu, cycle, hour).member_fields().len(), 4);
            }
        }
    }
}
