//! NOAA's AI products lack a surface row. Use same-run GEFS for that row.
//! The NAEFS bias-corrected files lack upper-air humidity. Read the complete
//! uncorrected distributions from the centres instead, including surface rows.
use super::*;
use crate::grib::{
    ensemble_grid::{decode_fields, Source},
    PyEccodesGuard,
};
use chrono::DateTime;
use oxidize_nwp::Query;
use sharpmod_weather::model_http::ModelClient;
use std::collections::HashMap;
use Variable::*;

mod pearp;

const NAEFS_LEVELS: &[u16] = &[1000, 925, 850, 700, 500, 250, 200, 100, 50, 10];
const GEFS_LEVELS: &[u16] = &[
    1000, 975, 950, 925, 900, 850, 800, 750, 700, 650, 600, 550, 500, 450, 400, 350, 300, 250, 200,
    150, 100, 70, 50, 30, 20, 10, 7, 5, 3, 2, 1,
];
const AI_LEVELS: &[u16] = &[
    1000, 925, 850, 700, 600, 500, 400, 300, 250, 200, 150, 100, 50,
];
const SURFACE: &[Variable] = &[Pressure, Temperature, Humidity, U(0), V(0)];
type Values = HashMap<Variable, f64>;

fn native_cell(source: Source, lat: f64, lon: f64) -> Cell {
    let spacing = if matches!(source, Source::Ai | Source::Pearp) {
        0.25
    } else {
        0.5
    };
    let south_first = source == Source::Geps;
    let grid = Grid::Global {
        width: (360. / spacing) as usize,
        height: (180. / spacing) as usize + 1,
        lon: 0.,
        lat: if south_first { -90. } else { 90. },
        dx: spacing,
        dy: if south_first { spacing } else { -spacing },
    };
    Cell::regular(grid, lat, lon)
}

fn rh_column(levels: &[u16]) -> Vec<Variable> {
    let mut vars = SURFACE.to_vec();
    for &p in levels {
        vars.extend([Height(p), AirTemp(p), LevelRh(p), U(p), V(p)]);
    }
    vars
}

// The GEFS companion contains specific humidity at 1–7 hPa. Below
// these levels the pressure files provide RH, spread across both files.
fn gefs_b_fields(a: &[Variable], analysis: bool) -> Vec<Variable> {
    let mut fields = Vec::new();
    if !analysis {
        fields.push(Terrain);
    }
    for &p in GEFS_LEVELS {
        let moisture = if p < 10 { LevelQ(p) } else { LevelRh(p) };
        fields.extend(
            [Height(p), AirTemp(p), moisture, U(p), V(p), Omega(p)]
                .into_iter()
                .filter(|v| !a.contains(v)),
        );
    }
    fields
}

impl Selection {
    fn contributor_url(self, source: Source, field: Field) -> Result<String, Error> {
        let run = DateTime::from_timestamp(self.run.unix_timestamp(), 0)
            .ok_or_else(|| Error::Invalid("Invalid ensemble cycle".into()))?;
        if field == Field::Spread {
            return Err(Error::Invalid("Invalid sounding statistic".into()));
        }
        let member = field.gefs_name();
        if source == Source::Gefs {
            let product = if matches!(self.model, Aigefs | Hgefs) && self.hour <= 240 {
                "atmos.25"
            } else {
                "atmos.5"
            };
            return super::super::sources::resolve(
                Query::new("gefs", run, self.hour as u16)
                    .product(product)
                    .member(member),
            );
        }
        let origin = *crate::nomads::ORIGIN;
        let date = run.format("%Y%m%d");
        let cycle = run.format("%H");
        Ok(format!("{origin}/pub/data/nccf/com/naefs/prod/cmce.{date}/{cycle}/pgrb2ap5/cmc_ge{member}.t{cycle}z.pgrb2a.0p50.f{:03}", self.hour))
    }
}

impl Download<'_> {
    fn read_fields(
        &self,
        bytes: &[u8],
        source: Source,
        field: Field,
        cell: Cell,
        vars: &[Variable],
    ) -> Result<Values, Error> {
        let _guard = PyEccodesGuard::try_acquire_cancellable(&|| (self.stop)().unwrap_or(true))
            .map_err(|e| e.map_or(Error::Cancelled, |err| Error::Invalid(err.to_string())))?;
        let data = decode_fields(
            self.library,
            bytes,
            self.selection,
            source,
            field,
            (cell.grid, cell.index),
            vars,
        )
        .map_err(|e| Error::Invalid(e.to_string()))?;
        for (&var, &v) in &data {
            if !var.valid(v as f32) {
                return Err(Error::Invalid(format!("Invalid {source:?} {var:?} value")));
            }
        }
        Ok(data)
    }

    async fn contributor(&self, source: Source, field: Field, cell: Cell) -> Result<Values, Error> {
        let url = self.selection.contributor_url(source, field)?;
        let bytes = ModelClient::shared()
            .fetch(&url, self.timeout, 32 << 20, None, self.stop)
            .await?;
        self.read_fields(&bytes, source, field, cell, &rh_column(NAEFS_LEVELS))
    }

    pub(super) async fn gefs_profile(
        &self,
        field: Field,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        let cell = native_cell(Source::Gefs, lat, lon);
        let analysis = self.selection.hour == 0;
        let mut vars_a = rh_column(NAEFS_LEVELS);
        vars_a.push(Omega(850));
        if analysis {
            vars_a.push(Terrain);
        }
        let Field::Member(id) = field else {
            let a = self.file(field, Temperature).await?;
            let values = self.read_fields(&a, Source::Gefs, field, cell, &vars_a)?;
            return profile(cell, values, NAEFS_LEVELS, None);
        };
        // Only individual members have a companion B file.
        let (a, b) =
            tokio::try_join!(self.file(field, Temperature), self.gefs_extra_levels(field))?;
        vars_a.extend([Height(300), U(300), V(300), U(400), V(400)]);
        let vars_b = gefs_b_fields(&vars_a, analysis);
        let mut values = self.read_fields(&a, Source::Gefs, field, cell, &vars_a)?;
        values.extend(self.read_fields(&b, Source::Gefs, field, cell, &vars_b)?);
        profile(cell, values, GEFS_LEVELS, Some(id.into()))
    }

    async fn gefs_extra_levels(&self, field: Field) -> Result<Vec<u8>, Error> {
        let s = self.selection;
        let run = DateTime::from_timestamp(s.run.unix_timestamp(), 0)
            .ok_or_else(|| Error::Invalid("Invalid ensemble cycle".into()))?;
        let url = super::super::sources::resolve(
            Query::new("gefs", run, s.hour as u16)
                .product("atmos.5b")
                .member(field.gefs_name()),
        )?;
        let client = ModelClient::shared();
        let idx = client
            .fetch(
                &format!("{url}.idx"),
                self.timeout,
                256 << 10,
                None,
                self.stop,
            )
            .await?;
        // Both offsets are inclusive. Terrain moves from A at F000 to B
        // on subsequent forecasts, immediately after the pressure records.
        let last = if s.hour == 0 { Omega(1000) } else { Terrain };
        let (start, _) = super::super::noaa::record_range(&idx, Height(1))?;
        let (_, end) = super::super::noaa::record_range(&idx, last)?;
        if start >= end {
            return Err(Error::Invalid("Invalid GEFS pressure range".into()));
        }
        client
            .fetch(&url, self.timeout, 64 << 20, Some((start, end)), self.stop)
            .await
    }

    pub(super) async fn ai_profile(
        &self,
        field: Field,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        let s = self.selection;
        // GEFS quarter-degree output ends at F240. Beyond that lead, snap
        // to a node present on both grids before indexing the AI fields.
        let ground = native_cell(
            if s.hour <= 240 {
                Source::Ai
            } else {
                Source::Gefs
            },
            lat,
            lon,
        );
        let air = native_cell(Source::Ai, ground.latitude, ground.longitude);
        let pressure_url = s.variable_url(field, Height(500))?;
        let surface_url = s.contributor_url(Source::Gefs, field)?;
        let client = ModelClient::shared();
        let (pressure, surface) = tokio::try_join!(
            client.fetch(&pressure_url, self.timeout, 128 << 20, None, self.stop),
            client.fetch(&surface_url, self.timeout, 32 << 20, None, self.stop)
        )?;
        let vars: Vec<_> = AI_LEVELS
            .iter()
            .flat_map(|&p| [Height(p), AirTemp(p), LevelQ(p), U(p), V(p)])
            .collect();
        let mut values = self.read_fields(&pressure, Source::Ai, field, air, &vars)?;
        values.extend(self.read_fields(&surface, Source::Gefs, field, ground, SURFACE)?);
        let realization = match field {
            Field::Member(n) => Some(i32::from(n)),
            _ => None,
        };
        let mut result = profile(air, values, AI_LEVELS, realization)?;
        result.supplement = Some(Supplement {
            provider: "NOAA GEFS",
            source: match field {
                Field::Member(_) => "GEFS surface from the matching member number (pressure, temperature, humidity and wind)",
                _ => "GEFS mean surface (pressure, temperature, humidity and wind)",
            },
            latitude: ground.latitude,
            longitude: ground.longitude,
        });
        Ok(result)
    }

    pub(super) async fn naefs_profile(
        &self,
        field: Field,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        // Round once. At a half-cell boundary opposite scan directions otherwise
        // choose different latitudes.
        let us = native_cell(Source::Gefs, lat, lon);
        let ca = native_cell(Source::Geps, us.latitude, us.longitude);
        let (values, realization) = match field {
            Field::Member(id @ 1..=30) => (
                self.contributor(Source::Gefs, field, us).await?,
                Some(id.into()),
            ),
            Field::Member(id @ 31..=50) => (
                self.contributor(Source::Geps, Field::Member(id - 30), ca)
                    .await?,
                Some((id - 30).into()),
            ),
            Field::Mean => {
                let (a, b) = tokio::try_join!(
                    self.contributor(Source::Gefs, field, us),
                    self.contributor(Source::Geps, field, ca)
                )?;
                (raw_mean(a, &b), None)
            }
            _ => return Err(Error::Invalid("Invalid NAEFS sounding member".into())),
        };
        profile(us, values, NAEFS_LEVELS, realization)
    }
}

pub(super) fn profile(
    cell: Cell,
    values: Values,
    pressures: &[u16],
    realization: Option<i32>,
) -> Result<Profile, Error> {
    let surface = Surface {
        height: values.get(&Terrain).copied(),
        pressure: values[&Pressure] / 100.,
        temperature: values[&Temperature],
        moisture: match values.get(&Dewpoint) {
            Some(&td) => Moisture::Dewpoint(td),
            None => Moisture::Relative(values[&Humidity]),
        },
        wind: (values[&U(0)], values[&V(0)]),
    };
    let levels = pressures
        .iter()
        .map(|&p| Level {
            pressure: p.into(),
            height: values[&Height(p)],
            omega: values.get(&Omega(p)).copied(),
            temperature: values[&AirTemp(p)],
            moisture: match values.get(&LevelQ(p)) {
                Some(&v) => Moisture::Specific(v),
                None => Moisture::Relative(values[&LevelRh(p)]),
            },
            wind: (values[&U(p)], values[&V(p)]),
        })
        .collect();
    let point = assemble(cell.latitude, cell.longitude, surface, levels)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(Profile {
        point,
        realization,
        supplement: None,
    })
}

// Both published means exclude their controls. Average the original state
// variables (including vector components) before deriving winds and dewpoints.
fn raw_mean(mut us: Values, ca: &Values) -> Values {
    for (var, value) in &mut us {
        *value = (*value * 30. + ca[var] * 20.) / 50.;
    }
    us
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gefs_companion_completes_the_members_without_duplicate_fields() {
        let mut a = rh_column(NAEFS_LEVELS);
        a.extend([Height(300), U(300), V(300), U(400), V(400), Omega(850)]);
        let b = gefs_b_fields(&a, false);
        assert!(b.contains(&LevelQ(1)) && b.contains(&LevelQ(7)) && b.contains(&LevelRh(300)));
        assert!(!b.contains(&LevelRh(7)) && !b.contains(&LevelQ(10)));
        assert!(b.contains(&Terrain) && !gefs_b_fields(&a, true).contains(&Terrain));
        assert!(b.contains(&Omega(1000)) && !b.contains(&Omega(850)));
        assert!(a.iter().all(|v| !b.contains(v)));
        assert_eq!(a.len() + b.len(), 6 * 31 + SURFACE.len() + 1);
    }
    #[test]
    fn weights_member_means_and_preserves_the_native_cell() {
        let us = native_cell(Source::Gefs, 35.25, -97.4);
        let ca = native_cell(Source::Geps, us.latitude, us.longitude);
        assert_eq!((us.latitude, us.longitude), (35., -97.5));
        assert_eq!(us.longitude, ca.longitude);
        assert_eq!(us.latitude, ca.latitude);
        assert_eq!((us.index / 720, ca.index / 720), (110, 250));
        let values = raw_mean(
            Values::from([(Pressure, 100000.), (U(850), 10.)]),
            &Values::from([(Pressure, 99500.), (U(850), -15.)]),
        );
        assert_eq!(values[&Pressure], 99800.);
        assert_eq!(values[&U(850)], 0.);
    }
    #[test]
    fn native_ids_match_their_centres_and_keep_map_keys_separate() {
        let time = OffsetDateTime::from_unix_timestamp(1798588800).unwrap();
        let req = |key| Request::new(key, Some(time), 6).unwrap();
        assert!(req("naefs-member-00").is_err());
        assert!(req("naefs-member-51").is_err());
        assert_eq!(req("naefs-member-30").unwrap().label(), "NAEFS GEFS 30");
        assert_eq!(req("naefs-member-31").unwrap().label(), "NAEFS GEPS 01");
        let s = req("naefs").unwrap().selection;
        assert!(s
            .contributor_url(Source::Geps, Field::Member(20))
            .unwrap()
            .ends_with("/cmce.20261230/00/pgrb2ap5/cmc_gep20.t00z.pgrb2a.0p50.f006"));
        assert!(s
            .contributor_url(Source::Gefs, Field::Member(30))
            .unwrap()
            .ends_with("/gefs.20261230/00/atmos/pgrb2ap5/gep30.t00z.pgrb2a.0p50.f006"));
        assert_eq!(s.model.member_range(), 1..51);
        assert!(s.url(Field::Member(31)).unwrap().ends_with(
            "/cmce.20261230/00/pgrb2ap5_bc/2026123000_CMC_naefsbc_hr_latlon0p5x0p5_P006_001.grib2"
        ));
        assert!(s
            .url(Field::Mean)
            .unwrap()
            .ends_with("naefs_geavg.t00z.pgrb2a.0p50_bcf006"));
    }
}
