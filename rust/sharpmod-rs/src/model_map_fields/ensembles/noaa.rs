//! Address NOAA ensemble data at the requested cycle, lead and level.
//! A and S have provider statistics. The B file only exists per member.
use super::{native::Source, parameters::Variable, sources::Field, Model::*, Selection};
use sharpmod_weather::model_http::Error;

impl Selection {
    pub(super) fn constituent(self, field: Field) -> (Self, Field) {
        match (self.model, field) {
            (Hgefs, Field::Member(0..=30)) => (
                Self {
                    model: Gefs,
                    ..self
                },
                field,
            ),
            (Hgefs, Field::Member(n)) => (
                Self {
                    model: Aigefs,
                    ..self
                },
                Field::Member(n - 31),
            ),
            _ => (self, field),
        }
    }
}

impl Variable {
    pub(super) fn computed_gefs_mean(self, s: Selection) -> bool {
        match s.model {
            Gefs => self.gefs_bundle(s.hour) == "atmos.5b",
            Naefs => matches!(self,Self::Native(f) if f.naefs_gefs_only()),
            _ => false,
        }
    }
    pub(super) fn indexed(self, s: Selection) -> bool {
        match s.model {
            Aigefs | Hgefs => self.pressure_level().is_some(),
            Gefs => self == Self::Precipitation || self.gefs_bundle(s.hour) != "atmos.5",
            Naefs => self.computed_gefs_mean(s),
            _ => false,
        }
    }
    pub(crate) fn gefs_bundle(self, hour: u32) -> &'static str {
        use Variable::*;
        let in_a = match self {
            Height(300) | U(0 | 300 | 400) | V(0 | 300 | 400) | Omega(850) => true,
            Height(p) | U(p) | V(p) | AirTemp(p) | LevelRh(p) => {
                matches!(p, 10 | 50 | 100 | 200 | 250 | 500 | 700 | 850 | 925 | 1000)
            }
            LevelQ(_) | Omega(_) => false,
            Terrain => hour == 0,
            Native(f) => {
                if let Source::Noaa(bundle, tag, level, _) = f.source {
                    return match (bundle, tag, level, hour) {
                        (_, "HGT", "surface", 0) => "atmos.5",
                        ("atmos.25", _, _, 241..) => "atmos.5b",
                        _ => bundle,
                    };
                } else {
                    false
                }
            }
            _ => true,
        };
        if in_a {
            "atmos.5"
        } else {
            "atmos.5b"
        }
    }
}

fn key(variable: Variable) -> Result<(&'static str, String), Error> {
    let tag = match variable {
        Variable::Native(q) => {
            if let Source::Noaa(_, tag, level, _) = q.source {
                return Ok((tag, level.to_owned()));
            } else {
                return Err(Error::Invalid("Expected a NOAA field".into()));
            }
        }
        Variable::Precipitation => return Ok(("APCP", "surface".to_owned())),
        Variable::Terrain => return Ok(("HGT", "surface".to_owned())),
        Variable::Height(_) => "HGT",
        Variable::Omega(_) => "VVEL",
        Variable::U(_) => "UGRD",
        Variable::V(_) => "VGRD",
        Variable::AirTemp(_) => "TMP",
        Variable::LevelRh(_) => "RH",
        Variable::LevelQ(_) => "SPFH",
        _ => return Err(Error::Invalid("Unsupported isobaric field".into())),
    };
    let level = variable
        .pressure_level()
        .ok_or_else(|| Error::Invalid("Expected an isobaric level".into()))?;
    Ok((tag, format!("{level} mb")))
}

fn offsets(index: &[u8], variable: Variable) -> Result<(u64, Option<u64>), Error> {
    let (tag, target) = key(variable)?;
    let text =
        std::str::from_utf8(index).map_err(|_| Error::Invalid("Invalid NOAA index".into()))?;
    let mut rows = text.lines();
    let offset = |s: &str| {
        s.split(':')
            .nth(1)
            .and_then(|n| n.parse::<u64>().ok())
            .ok_or_else(|| Error::Invalid("Invalid NOAA offset".into()))
    };
    while let Some(row) = rows.next() {
        let mut parts = row.split(':').skip(3);
        if parts.next() == Some(tag) && parts.next() == Some(&target) {
            return Ok((offset(row)?, rows.next().map(offset).transpose()?));
        }
    }
    Err(Error::Unavailable(404))
}

fn checked_range(start: u64, next: Option<u64>) -> Result<(u64, u64), Error> {
    next.filter(|&end| end > start && end - start <= 8 << 20)
        .map(|end| (start, end - 1))
        .ok_or_else(|| Error::Invalid("Invalid NOAA record range".into()))
}

pub(super) fn record_range(index: &[u8], variable: Variable) -> Result<(u64, u64), Error> {
    let (start, end) = offsets(index, variable)?;
    checked_range(start, end)
}

impl super::download::Download<'_> {
    pub(super) async fn indexed(&self, url: &str, variable: Variable) -> Result<Vec<u8>, Error> {
        let client = sharpmod_weather::model_http::ModelClient::shared();
        let index = client
            .fetch(
                &format!("{url}.idx"),
                self.timeout,
                256 << 10,
                None,
                self.stop,
            )
            .await?;
        let (start, next) = offsets(&index, variable)?;
        // The last index line has no following offset. Read only its GRIB2
        // section 0 for the bounded message length, never an open-ended tail.
        let next = if next.is_none() {
            let end = start
                .checked_add(15)
                .ok_or_else(|| Error::Invalid("Invalid GRIB offset".into()))?;
            let header = client
                .fetch(url, self.timeout, 16, Some((start, end)), self.stop)
                .await?;
            if header.len() != 16 || &header[..4] != b"GRIB" || header[7] != 2 {
                return Err(Error::Invalid("Invalid GRIB2 header".into()));
            }
            start.checked_add(u64::from_be_bytes(header[8..16].try_into().unwrap()))
        } else {
            next
        };
        let span = checked_range(start, next)?;
        client
            .fetch(url, self.timeout, 8 << 20, Some(span), self.stop)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gefs_surface_and_top_level_are_not_confused() {
        let index = b"31:120:d=2026123012:HGT:1 mb:6 hour fcst\n32:210:d=2026123012:TMP:1 mb:6 hour fcst\n268:570:d=2026123012:VVEL:1000 mb:6 hour fcst\n272:730:d=2026123012:HGT:surface:6 hour fcst\n273:850:d=2026123012:TMP:surface:6 hour fcst";
        assert_eq!(
            record_range(index, Variable::Height(1)).unwrap(),
            (120, 209)
        );
        assert_eq!(record_range(index, Variable::Terrain).unwrap(), (730, 849));
        assert_eq!(
            record_range(index, Variable::Omega(1000)).unwrap(),
            (570, 729)
        );
    }

    #[test]
    fn index_selects_exact_parameter_and_level_and_rejects_truncated_ranges() {
        let index=b"1:0:d=2026123000:HGT:200 mb:6 hour fcst:ens mean\n2:125:d=2026123000:HGT:500 mb:6 hour fcst:ens mean\n3:312:d=2026123000:TMP:500 mb:6 hour fcst:ens mean";
        assert_eq!(
            record_range(index, Variable::Height(500)).unwrap(),
            (125, 311)
        );
        assert!(record_range(index, Variable::AirTemp(500)).is_err());
        assert!(record_range(index, Variable::Height(50)).is_err());
    }
}
