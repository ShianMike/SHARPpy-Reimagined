//! Native map fields and point soundings for public ensemble products.

mod catalogue;
mod download;
mod intervals;
mod met;
pub(crate) mod native;
mod noaa;
pub(crate) mod parameters;
mod pearp;
mod pressure;
pub(crate) mod profiles;
mod projection;
mod render;
pub(crate) mod sources;
mod statistics;
pub(super) use download::clear_cache;
#[cfg(test)]
mod samples;

use pyo3::prelude::*;
use time::OffsetDateTime;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Model {
    Gefs,
    Aigefs,
    Icon,
    Mogreps,
    Pearp,
    Reps,
    IconEu,
    IconD2,
    MogrepsUk,
    Hgefs,
    Naefs,
}

use Model::*;

const ALL: [Model; 11] = [
    Gefs, Aigefs, Icon, Mogreps, Pearp, Reps, IconEu, IconD2, MogrepsUk, Hgefs, Naefs,
];

pub(crate) fn model(key: &str) -> Option<Model> {
    ALL.into_iter().find(|m| m.key() == key)
}

pub(crate) type Bounds = (f64, f64, f64, f64);

impl Model {
    fn key(self) -> &'static str {
        match self {
            Gefs => "gefs",
            Aigefs => "aigefs",
            Icon => "icon-eps",
            Mogreps => "mogreps-g",
            Pearp => "pearp",
            Reps => "reps",
            IconEu => "icon-eu-eps",
            IconD2 => "icon-d2-eps",
            MogrepsUk => "mogreps-uk",
            Hgefs => "hgefs",
            Naefs => "naefs",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Gefs => "GEFS",
            Aigefs => "AIGEFS",
            Icon => "ICON-EPS",
            Mogreps => "MOGREPS-G",
            Pearp => "ARPEGE/PEARP",
            Reps => "REPS",
            IconEu => "ICON-EU-EPS",
            IconD2 => "ICON-D2-EPS",
            MogrepsUk => "MOGREPS-UK",
            Hgefs => "HGEFS",
            Naefs => "NAEFS",
        }
    }

    fn provider(self) -> &'static str {
        match self {
            Gefs => "NOAA/NCEP via AWS Open Data",
            Aigefs | Hgefs => "NOAA/NCEP via NOMADS",
            Naefs => "NOAA/NCEP and ECCC via NOMADS",
            Icon | IconEu | IconD2 => "Deutscher Wetterdienst (DWD)",
            Mogreps | MogrepsUk => "Met Office via AWS Open Data",
            Pearp => "Météo-France, Licence Ouverte 2.0",
            Reps => "Environment and Climate Change Canada via MSC Datamart",
        }
    }

    fn domain(self) -> (&'static str, Bounds) {
        match self {
            Reps => ("North America", (-180., -10., 5., 85.05112878)),
            IconEu => ("Europe", (-26., 65., 24., 72.)),
            IconD2 => ("Central Europe", (-4.5, 21., 43., 58.5)),
            MogrepsUk => ("United Kingdom", (-26., 17., 43., 64.)),
            _ => ("Global", (-180., 180., -85.05112878, 85.05112878)),
        }
    }

    fn interval(self) -> u8 {
        match self {
            MogrepsUk => 1,
            IconD2 => 3,
            Naefs => 12,
            _ => 6,
        }
    }

    fn limit(self, cycle: u8) -> u32 {
        if cycle >= 24 || !cycle.is_multiple_of(self.interval()) {
            return 0;
        }
        match self {
            Gefs | Aigefs | Naefs => 384,
            Hgefs | Mogreps => 240,
            Icon if cycle.is_multiple_of(12) => 180,
            Icon | IconEu => 120,
            IconD2 => 48,
            Reps => 72,
            MogrepsUk => 126,
            Pearp => 102,
        }
    }

    fn accepts(self, cycle: u8, hour: u32) -> bool {
        let last = self.limit(cycle);
        if last == 0 || hour > last {
            return false;
        }
        match self {
            Gefs => hour.is_multiple_of(if hour <= 240 { 3 } else { 6 }),
            Aigefs | Hgefs => hour.is_multiple_of(6),
            Naefs => hour != 0 && hour.is_multiple_of(if hour <= 192 { 3 } else { 6 }),
            Icon if !cycle.is_multiple_of(12) => hour.is_multiple_of(6),
            Icon | IconEu => hour <= 75 || hour.is_multiple_of(3),
            Reps | Pearp => hour.is_multiple_of(3),
            Mogreps => hour <= 132 || hour.is_multiple_of(3),
            MogrepsUk | IconD2 => true,
        }
    }

    fn hours(self, cycle: u8) -> Vec<u32> {
        (0..=self.limit(cycle))
            .filter(|&h| self.accepts(cycle, h))
            .collect()
    }

    pub(crate) const fn members(self) -> usize {
        match self {
            Gefs | Aigefs => 31,
            Hgefs => 62,
            Naefs => 50,
            Icon | IconEu => 40,
            IconD2 => 20,
            Reps => 21,
            Pearp => 35,
            Mogreps => 18,
            MogrepsUk => 3,
        }
    }

    fn lag(self) -> i64 {
        match self {
            MogrepsUk | IconD2 => 3,
            Gefs => 5,
            Naefs | Hgefs => 8,
            _ => 6,
        }
    }

    fn suggested_run(self, now: OffsetDateTime) -> OffsetDateTime {
        let ready = now.to_offset(time::UtcOffset::UTC) - time::Duration::hours(self.lag());
        ready.replace_time(
            time::Time::from_hms(ready.hour() / self.interval() * self.interval(), 0, 0).unwrap(),
        )
    }

    pub(crate) fn published_stats(self) -> bool {
        matches!(self, Gefs | Aigefs | Hgefs | Naefs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Selection {
    pub model: Model,
    pub run: OffsetDateTime,
    pub hour: u32,
}

impl Selection {
    fn new(key: &str, run: OffsetDateTime, hour: u32) -> Option<Self> {
        let model = model(key)?;
        let run = run.to_offset(time::UtcOffset::UTC);
        (run.minute() == 0
            && run.second() == 0
            && run.nanosecond() == 0
            && model.accepts(run.hour(), hour))
        .then_some(Self { model, run, hour })
    }
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    catalogue::register(module)?;
    download::register(module)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedules_exclude_missing_cycles_and_sparse_leads() {
        for m in ALL {
            assert_eq!(model(m.key()), Some(m));
            assert!(m.accepts(0, 6));
            for cycle in 0..24 {
                let hours = m.hours(cycle);
                assert_eq!(hours.last().copied().unwrap_or(0), m.limit(cycle));
                assert!(!m.accepts(cycle, m.limit(cycle) + 1));
            }
        }
        assert_eq!(Gefs.hours(0).len(), 105);
        assert!(Gefs.accepts(6, 237) && Gefs.accepts(18, 384));
        assert!(!Gefs.accepts(0, 243));
        assert_eq!(Icon.hours(0).len(), 111);
        assert!(!Icon.accepts(0, 76));
        assert!(Icon.accepts(12, 177));
        assert_eq!(Icon.hours(6).len(), 21);
        assert!(!Icon.accepts(6, 3));
        assert!(IconD2.accepts(3, 48));
        assert_eq!(IconEu.hours(18).len(), 91);
        assert!(!Naefs.accepts(0, 0));
        assert!(!Naefs.accepts(6, 3));
        assert!(!Naefs.accepts(12, 195));
        assert_eq!(Naefs.hours(12).len(), 96);
        assert_eq!(Hgefs.hours(0).len(), 41);
        assert_eq!(Aigefs.hours(18).len(), 65);
        assert!(MogrepsUk.accepts(1, 126));
        assert!(!Mogreps.accepts(0, 133));
    }
}
