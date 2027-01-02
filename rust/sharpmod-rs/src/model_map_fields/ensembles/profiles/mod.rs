//! Native ensemble soundings. Field identity uses the same member number
//! as the map variant. Never substitute a control for a requested mean.
use super::{
    download::Download, met, parameters::Variable, projection, render, sources::Field, Model,
    Model::*, Selection,
};
use crate::grib::{
    ensemble_grid::Grid,
    ensemble_profile::{assemble, Level, Moisture, Surface},
    DecodedPoint,
};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use sharpmod_weather::model_http::Error;
use std::path::Path;
use time::OffsetDateTime;

mod cell;
mod dwd;
mod global;
mod met_office;
mod regional;
use cell::Cell;
pub(super) fn clear_cache() {
    regional::clear_cache();
    dwd::clear_cache();
}

pub(crate) struct Supplement {
    pub provider: &'static str,
    pub source: &'static str,
    pub latitude: f64,
    pub longitude: f64,
}

pub(crate) struct Profile {
    pub point: DecodedPoint,
    pub realization: Option<i32>,
    pub supplement: Option<Supplement>,
}

impl Model {
    // HGEFS constituents have their own GEFS and AIGEFS sounding sources.
    pub(super) fn sounding_members(self) -> std::ops::Range<u8> {
        if self == Hgefs {
            0..0
        } else {
            self.member_range()
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Request {
    selection: Selection,
    field: Field,
}

impl Request {
    pub(crate) fn new(
        key: &str,
        run: Option<OffsetDateTime>,
        hour: u32,
    ) -> Option<Result<Self, String>> {
        // An unqualified GEFS request already means the control in the CLI.
        // Keep it on that path. The picker always names the statistic or member.
        let key = match key {
            "gefs" => return None,
            "gefs-mean" => "gefs",
            _ => key,
        };
        let (key, member) = key
            .rsplit_once("-member-")
            .map_or((key, None), |(k, id)| (k, Some(id)));
        let model = super::model(key)?;
        let run = run.unwrap_or_else(|| model.suggested_run(OffsetDateTime::now_utc()));
        let Some(selection) = Selection::new(key, run, hour) else {
            return Some(Err("Invalid ensemble cycle or forecast hour".into()));
        };
        if model == MogrepsUk && hour == 0 {
            return Some(Err(
                "MOGREPS-UK pressure-level soundings start at F001".into()
            ));
        }
        let field = if let Some(id) = member {
            let Some(id) = id.parse::<u8>().ok().filter(|n| {
                id.len() == 2
                    && id.bytes().all(|b| b.is_ascii_digit())
                    && model.sounding_members().contains(n)
            }) else {
                return Some(Err(format!("Invalid {} sounding member", model.label())));
            };
            Field::Member(id)
        } else if matches!(model, Gefs | Reps | Naefs | Aigefs | Hgefs) {
            Field::Mean
        } else {
            return Some(Err(format!("Choose a {} sounding member", model.label())));
        };
        Some(Ok(Self { selection, field }))
    }

    pub(crate) fn hour(self) -> u32 {
        self.selection.hour
    }
    pub(crate) fn run(self) -> OffsetDateTime {
        self.selection.run
    }
    pub(crate) fn needs_grib(self) -> bool {
        !self.selection.model.met_office()
    }
    pub(crate) fn label(self) -> String {
        let model = self.selection.model;
        let suffix = match self.field {
            Field::Mean if model == Naefs => "Raw mean".into(),
            Field::Member(id) if model == Naefs && id > 30 => format!("GEPS {:02}", id - 30),
            Field::Member(id) if model == Naefs => format!("GEFS {id:02}"),
            Field::Member(0) => "Control".into(),
            Field::Member(id) if model.met_office() => format!("Run member {id}"),
            Field::Member(id) => format!("Member {id:02}"),
            Field::Mean => "Mean".into(),
            Field::Spread => unreachable!(),
        };
        let source = match model {
            Aigefs | Hgefs => " + GEFS surface",
            Icon => " + ICON aloft",
            IconEu => " + ICON-EU",
            _ => "",
        };
        format!("{} {suffix}{source}", model.label())
    }
    pub(crate) fn fetch(
        self,
        runtime: &tokio::runtime::Runtime,
        lat: f64,
        lon: f64,
        library: &Path,
        stop: &(dyn Fn() -> Result<bool, String> + Sync),
    ) -> Result<Profile, Error> {
        let model = self.selection.model;
        let (_, (w, e, s, n)) = model.domain();
        let (s, n) = if model == Gefs { (-90., 90.) } else { (s, n) };
        if !(s..=n).contains(&lat) || !(w..=e).contains(&lon) {
            return Err(Error::Invalid(format!(
                "Point outside the {} domain",
                model.label()
            )));
        }
        let d = Download {
            selection: self.selection,
            library,
            timeout: 30.,
            stop,
        };
        match (model, self.field) {
            (Mogreps | MogrepsUk, Field::Member(id)) => {
                runtime.block_on(d.met_profile(id, lat, lon))
            }
            (Reps | IconD2, field) => d.regional_profile(runtime, field, lat, lon),
            (Icon | IconEu, Field::Member(id)) => d.dwd_profile(runtime, id, lat, lon),
            (Pearp, Field::Member(id)) => runtime.block_on(d.pearp_profile(id, lat, lon)),
            (Gefs, field) => runtime.block_on(d.gefs_profile(field, lat, lon)),
            (Naefs, field) => runtime.block_on(d.naefs_profile(field, lat, lon)),
            (Aigefs | Hgefs, field) => runtime.block_on(d.ai_profile(field, lat, lon)),
            _ => Err(Error::Invalid("Unsupported ensemble sounding".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;
    #[test]
    #[ignore = "downloads live provider files for SHARPMOD_ENSEMBLE_RUN (Unix seconds) and requires ecCodes"]
    fn live_ensemble_columns() {
        let library =
            std::path::PathBuf::from(std::env::var_os("SHARPMOD_ECCODES_LIBRARY").unwrap());
        let run = OffsetDateTime::from_unix_timestamp(
            std::env::var("SHARPMOD_ENSEMBLE_RUN")
                .unwrap()
                .parse()
                .unwrap(),
        )
        .unwrap();
        pyo3::Python::initialize();
        let runtime = crate::weather::runtime().unwrap();
        let mut failures = Vec::new();
        let mut tested = 0;
        for (key, lat, lon) in [
            ("gefs-mean", 35.2, -97.4),
            ("gefs-member-00", 35.2, -97.4),
            ("gefs-member-30", 35.2, -97.4),
            ("aigefs", 35.2, -97.4),
            ("aigefs-member-00", 35.2, -97.4),
            ("aigefs-member-30", 35.2, -97.4),
            ("hgefs", 35.2, -97.4),
            ("naefs", 35.25, -97.4),
            ("naefs-member-30", 35.25, -97.4),
            ("naefs-member-50", 35.25, -97.4),
            ("pearp-member-00", 48.86, 2.35),
            ("pearp-member-17", 48.86, 2.35),
            ("pearp-member-34", 48.86, 2.35),
            ("icon-eps-member-40", 50.1, 8.6),
            ("icon-eu-eps-member-40", 50.1, 8.6),
            ("icon-d2-eps-member-20", 50., 8.),
            ("mogreps-uk-member-03", 51.5, -0.13),
            ("reps", 45.42, -75.7),
            ("reps-member-00", 45.42, -75.7),
            ("reps-member-20", 45.42, -75.7),
            ("mogreps-g-member-18", 35.2, -97.4),
        ] {
            if std::env::var("SHARPMOD_ENSEMBLE_MODELS").is_ok_and(|names| {
                !names.split(',').any(|name| {
                    key.strip_suffix("-mean")
                        .unwrap_or(key)
                        .split("-member-")
                        .next()
                        == Some(name)
                })
            }) {
                continue;
            }
            tested += 1;
            let req = Request::new(key, Some(run), 6).unwrap().unwrap();
            match req.fetch(runtime, lat, lon, &library, &|| Ok(false)) {
                Ok(profile) => {
                    if let Some(extra) = profile.supplement {
                        eprintln!("{key} {}: {}", extra.provider, extra.source);
                    }
                    let point = profile.point;
                    let n = point.level_count;
                    let p = &point.matrix[..n];
                    eprintln!(
                        "{key} realization {:?} levels {n} p {p:?}",
                        profile.realization
                    );
                    assert!(point.surface_merged && n >= 4 && p.windows(2).all(|w| w[0] > w[1]));
                    assert!(point.matrix[n..2 * n].windows(2).all(|w| w[0] < w[1]));
                    assert!(point.matrix[2 * n..4 * n]
                        .iter()
                        .all(|v| (-180.0..=70.).contains(v)));
                    assert!(point.matrix[4 * n..5 * n]
                        .iter()
                        .all(|v| (0.0..=360.).contains(v)));
                }
                Err(e) => {
                    eprintln!("{key} {e:?}");
                    failures.push(key);
                }
            }
        }
        assert!(tested > 0, "No live ensemble models selected");
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn validates_member_and_cycle_before_download() {
        let run = OffsetDateTime::from_unix_timestamp(1798588800).unwrap();
        let check = |key| Request::new(key, Some(run), 6).unwrap();
        assert!(Request::new("gefs", Some(run), 6).is_none());
        assert_eq!(check("gefs-mean").unwrap().label(), "GEFS Mean");
        assert_eq!(check("gefs-member-00").unwrap().label(), "GEFS Control");
        assert_eq!(check("gefs-member-30").unwrap().field, Field::Member(30));
        assert_eq!(check("reps-member-00").unwrap().label(), "REPS Control");
        assert_eq!(check("reps").unwrap().field, Field::Mean);
        assert_eq!(
            check("mogreps-g-member-18").unwrap().field,
            Field::Member(18)
        );
        for key in [
            "gefs-member-31",
            "gefs-member-0",
            "reps-member-21",
            "reps-member-1",
            "mogreps-g",
            "mogreps-uk",
            "icon-d2-eps",
            "mogreps-g-member-00",
            "icon-d2-eps-member-99",
            "mogreps-uk-member-+1",
            "icon-eps",
            "icon-eu-eps",
            "icon-eu-eps-member-00",
            "icon-eps-member-41",
            "hgefs-member-01",
            "aigefs-member-31",
            "pearp-member-35",
            "pearp",
        ] {
            assert!(check(key).is_err(), "{key}");
        }
        assert!(Request::new("reps", Some(run + Duration::hours(1)), 3)
            .unwrap()
            .is_err());
        assert!(Request::new("mogreps-uk-member-01", Some(run), 0)
            .unwrap()
            .is_err());
        assert!(Request::new("mogreps-uk-member-01", Some(run), 1)
            .unwrap()
            .is_ok());
        assert!(Request::new("mogreps-g-member-01", Some(run), 0)
            .unwrap()
            .is_ok());
        assert!(Request::new("gfs", Some(run), 6).is_none());
    }
}
