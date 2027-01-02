use super::native::Source;
use super::{parameters::Variable, *};
use chrono::DateTime;
use oxidize_nwp::Query;
use sharpmod_weather::model_http::Error;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Field {
    Mean,
    Spread,
    Member(u8),
}

impl Field {
    pub(super) fn gefs_name(self) -> String {
        match self {
            Self::Mean => "avg".into(),
            Self::Spread => "spr".into(),
            Self::Member(0) => "c00".into(),
            Self::Member(n) => format!("p{n:02}"),
        }
    }
}

impl Variable {
    pub(super) fn met_parameter(self) -> Result<sharpmod_weather::mogreps::Parameter, Error> {
        use sharpmod_weather::mogreps::Parameter as P;
        use Variable::*;
        Ok(match self {
            Native(native::Field {
                source: Source::Met(q, _),
                ..
            }) => P::Additional(*q),
            LevelRh(_) => P::LevelHumidity,
            Temperature => P::Temperature,
            Dewpoint => P::Dewpoint,
            Humidity => P::Humidity,
            Pressure => P::Pressure,
            Mslp => P::Mslp,
            Gust => P::Gust,
            Precipitation => P::Precipitation,
            ThreeHourRain => P::ThreeHourRain,
            PrecipRate => P::PrecipRate,
            SnowRate => P::SnowRate,
            MixedCape => P::MixedCape,
            MixedCin => P::MixedCin,
            UnstableCape => P::UnstableCape,
            SurfaceCape => P::SurfaceCape,
            SurfaceCin => P::SurfaceCin,
            Reflectivity => P::Reflectivity,
            Height(_) => P::Height,
            AirTemp(_) => P::AirTemp,
            LevelQ(_) => P::SpecificHumidity,
            U(0) | Speed => P::Speed,
            V(0) => P::Direction,
            U(_) => P::LevelSpeed,
            V(_) => P::LevelDirection,
            _ => return Err(Error::Invalid("Unknown MOGREPS parameter".into())),
        })
    }

    pub(super) fn dwd(self) -> Result<&'static str, Error> {
        use Variable::*;
        Ok(match self {
            Native(native::Field {
                source: Source::Dwd(name, ..),
                ..
            }) => name,
            Omega(_) => "OMEGA",
            Temperature => "T_2M",
            Dewpoint => "TD_2M",
            Humidity => "RELHUM_2M",
            LevelRh(_) => "RELHUM",
            U(0) => "U_10M",
            V(0) => "V_10M",
            Gust => "VMAX_10M",
            Pressure => "PS",
            Mslp => "PMSL",
            Precipitation => "TOT_PREC",
            SnowDepth => "H_SNOW",
            Water => "TQV",
            Reflectivity => "DBZ_CMAX",
            Height(_) => "FI",
            AirTemp(_) => "T",
            U(_) => "U",
            V(_) => "V",
            MixedCape => "CAPE_ML",
            MixedCin => "CIN_ML",
            _ => return Err(Error::Invalid("Unknown DWD parameter".into())),
        })
    }

    fn canada(self) -> Result<(&'static str, String), Error> {
        use Variable::*;
        let (key, level) = match self {
            Native(native::Field {
                source: Source::Canada(name, level, _) | Source::Distribution(name, level, ..),
                ..
            }) => (*name, *level),
            Temperature => ("TMP", "AGL-2m"),
            Humidity => ("RH", "AGL-2m"),
            U(0) => ("UGRD", "AGL-10m"),
            V(0) => ("VGRD", "AGL-10m"),
            Speed => ("WIND", "AGL-10m"),
            Pressure => ("PRES", "SFC"),
            Mslp => ("PRMSL", "MSL"),
            Precipitation => ("APCP", "SFC"),
            SnowDepth => ("SNOD", "SFC"),
            LevelRh(_) => ("RH", ""),
            Height(_) => ("HGT", ""),
            U(_) => ("UGRD", ""),
            V(_) => ("VGRD", ""),
            AirTemp(_) => ("TMP", ""),
            _ => return Err(Error::Invalid("Unknown REPS parameter".into())),
        };
        Ok((
            key,
            self.pressure_level()
                .map_or_else(|| level.into(), |p| format!("ISBL-{p:04}")),
        ))
    }
}

impl Selection {
    pub(super) fn url(self, field: Field) -> Result<String, Error> {
        self.variable_url(field, Variable::Temperature)
    }

    pub(super) fn variable_url(self, field: Field, variable: Variable) -> Result<String, Error> {
        let run = DateTime::from_timestamp(self.run.unix_timestamp(), 0)
            .ok_or_else(|| Error::Invalid("Invalid ensemble run".into()))?;
        let hour = self.hour;
        let query = Query::new(self.model.key(), run, hour as u16);
        let stat = if field == Field::Spread { "spr" } else { "avg" };
        let member = match field {
            Field::Member(n) => n,
            _ => self.model.first_member(),
        };
        let kind = if variable.pressure_level().is_some() {
            "pres"
        } else {
            "sfc"
        };
        let query = match self.model {
            Gefs => {
                let bundle = variable.gefs_bundle(hour);
                let id = if bundle == "atmos.5b" && field == Field::Mean {
                    Field::Member(1)
                } else {
                    field
                };
                query.product(bundle).member(id.gefs_name())
            }
            Aigefs => query
                .product(kind)
                .member(if matches!(field, Field::Member(_)) {
                    member.to_string()
                } else {
                    stat.to_string()
                }),
            Hgefs => query.product(format!("{kind}.{stat}")),
            Naefs if matches!(field, Field::Member(_)) => {
                let origin = *crate::nomads::ORIGIN;
                let date = run.format("%Y%m%d");
                let cycle = run.format("%H");
                let base = format!("{origin}/pub/data/nccf/com/naefs/prod");
                return Ok(if member <= 30 {
                    format!("{base}/gefs.{date}/{cycle}/pgrb2ap5_bc/gep{member:02}.t{cycle}z.pgrb2a.0p50_bcf{hour:03}")
                } else {
                    format!("{base}/cmce.{date}/{cycle}/pgrb2ap5_bc/{date}{cycle}_CMC_naefsbc_hr_latlon0p5x0p5_P{hour:03}_{:03}.grib2",member-30)
                });
            }
            Naefs => query.product(stat),
            Icon | IconEu | IconD2 => {
                let q = query
                    .product("grib2")
                    .member(member.to_string())
                    .variable(variable.dwd()?);
                if let Some(p) = variable.pressure_level() {
                    q.level(p.to_string())
                } else {
                    q
                }
            }
            Reps => {
                let (key, level) = variable.canada()?;
                query.product("grib2").variable(key).level(level)
            }
            Pearp => {
                let stamp = run.format("%Y%m%d%H00");
                return Ok(format!(
                    "https://meteofrance-pe.s3.rbx.io.cloud.ovh.net/prod/data/arpege/glob025/{stamp}/arpege_glob025_{stamp}_{hour:02}:00.grib"
                ));
            }
            Mogreps | MogrepsUk => {
                let name = variable.met_parameter()?.file_name();
                let global = self.model == Mogreps;
                let product = if global {
                    "global-ensemble"
                } else {
                    "uk-ensemble"
                };
                // The public S3 archive now extends beyond the pinned catalogue's lead limits.
                if hour > if global { 192 } else { 120 } {
                    let path = run.format("%Y/%m/%d/T%H00Z");
                    let valid = run + chrono::Duration::hours(i64::from(hour));
                    return Ok(format!("https://met-office-{product}-model-data.s3.eu-west-2.amazonaws.com/{product}/{path}/{}-PT{hour:04}H00M-{name}.nc",valid.format("%Y%m%dT%H00Z")));
                }
                query.product(product).variable(name)
            }
        };
        let url = resolve(query)?;
        if let Variable::Native(native::Field {
            source: Source::Dwd(_, path, _),
            ..
        }) = variable
        {
            if !path.is_empty() {
                return Ok(url.replacen("/r/", &format!("/{path}r/"), 1));
            }
        }
        Ok(url)
    }

    pub(super) fn coordinate_url(self, parameter: &str) -> Result<String, Error> {
        let run = DateTime::from_timestamp(self.run.unix_timestamp(), 0)
            .ok_or_else(|| Error::Invalid("Invalid ICON run".into()))?;
        resolve(
            Query::new(self.model.key(), run, 0)
                .product("grib2")
                .variable(parameter)
                .member("1"),
        )
    }
}

pub(super) fn resolve(query: Query) -> Result<String, Error> {
    let mut source = query
        .resolve()
        .map_err(|e| Error::Invalid(e.to_string()))?
        .into_iter()
        .next()
        .ok_or_else(|| Error::Invalid("No source for this ensemble".into()))?;
    if source.name == "nomads" {
        crate::nomads::route_catalog_url(&mut source.url, &crate::nomads::ORIGIN);
    }
    Ok(source.url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertised_hours_resolve_to_real_products() {
        for model in ALL {
            for cycle in 0..24 {
                let run = OffsetDateTime::from_unix_timestamp(1798588800 + 3600 * i64::from(cycle))
                    .unwrap();
                for hour in model.hours(cycle) {
                    let s = Selection { model, run, hour };
                    for field in [Field::Mean, Field::Spread] {
                        assert!(s
                            .url(field)
                            .unwrap_or_else(|e| panic!("{s:?} {e:?}"))
                            .starts_with("https://"));
                    }
                }
            }
        }
    }

    #[test]
    fn products_are_addressed_by_valid_time_and_member() {
        let run = OffsetDateTime::from_unix_timestamp(1798588800).unwrap();
        for (model,field,expected) in [
            (IconEu,Field::Member(40),"/icon-eu-eps/p/T_2M/r/2026-12-30T00%3A00/e/40/s/PT006H00M.grib2"),
            (Gefs,Field::Member(0),"/gec00.t00z.pgrb2a.0p50.f006"),
            (Gefs,Field::Member(30),"/gep30.t00z.pgrb2a.0p50.f006"),
            (Gefs,Field::Mean,"/geavg.t00z.pgrb2a.0p50.f006"),
            (Gefs,Field::Spread,"/gespr.t00z.pgrb2a.0p50.f006"),
            (Aigefs,Field::Member(0),"/mem000/model/atmos/grib2/aigefs.t00z.sfc.f006.grib2"),
            (Aigefs,Field::Mean,"/ensstat/products/atmos/grib2/aigefs.t00z.sfc.avg.f006.grib2"),
            (Hgefs,Field::Spread,"/hgefs.t00z.sfc.spr.f006.grib2"),
            (Naefs,Field::Spread,"/naefs_gespr.t00z.pgrb2a.0p50_bcf006"),
            (Reps,Field::Mean,"/20261230T00Z_MSC_REPS_TMP_AGL-2m_RLatLon0.09x0.09_PT006H.grib2"),
            (MogrepsUk,Field::Mean,"/uk-ensemble/2026/12/30/T0000Z/20261230T0600Z-PT0006H00M-temperature_at_screen_level.nc"),
            (Pearp,Field::Member(34),"/prod/data/arpege/glob025/202612300000/arpege_glob025_202612300000_06:00.grib"),
        ] {
            let url=Selection{model,run,hour:6}.url(field).unwrap();
            assert!(url.ends_with(expected),"{url}");
        }
        assert!(parameters::Product::lookup(Hgefs, "tmp-2m-member-01").is_ok());
        assert!(parameters::Product::lookup(IconD2, "tmp-2m-member-21").is_err());
        assert!(parameters::Product::lookup(Reps, "tmp-2m-member-00").is_ok());
    }
}
