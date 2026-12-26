//! Surface station-plot DTOs: typed point records plus the display slots the
//! frontend draws the station models from. Read from the bridge in snake_case,
//! written to the webview in camelCase, like `overlays::Place` (one struct per
//! direction pair).

use serde::{Deserialize, Serialize};
pub use sharpmod_weather::surface::MAX_LATEST_PLOTS;
use sharpmod_weather::surface::{SurfacePlotsSnapshot, MAX_LATEST_OFFSET_MIN};

use std::collections::HashSet;

pub const MAX_PLOTS: usize = 64;

/// The wind staff as the paint path's screen spec: the direction in screen
/// degrees and the pennant, barb, and half-barb counts along it. The counts
/// are the provider's own speed convention; laying them out is the frontend's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct StaffSpec {
    pub angle_deg: f64,
    pub pennants: u32,
    pub barbs: u32,
    pub halves: u32,
}

/// One station model: where it is, what was measured, and the display slots
/// the plot draws. `upper_text` and `lower_text` are the plot's own reading
/// pair at its whole-degree precision. The popup can also show the original bulletin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct SurfacePlot {
    pub id: String,
    pub longitude: f64,
    pub latitude: f64,
    pub valid: Option<String>,
    pub offset_min: Option<f64>,
    pub stale: bool,
    pub availability: String,
    pub wind_state: String,
    pub staff: Option<StaffSpec>,
    pub temperature_c: Option<f64>,
    pub dewpoint_c: Option<f64>,
    pub upper_text: String,
    pub lower_text: String,
    pub label: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_metar: Option<String>,
}

/// What the fetch checked and found, before any drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct SurfacePlotCounts {
    pub matched: u32,
    pub stale: u32,
    pub no_observation: u32,
    pub failed: u32,
    pub nearby: u32,
    pub queried: u32,
    pub unqueried: u32,
}

/// `surface.plots` as the bridge sends it and the webview reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct SurfacePlots {
    pub valid_time: String,
    pub counts: SurfacePlotCounts,
    pub plots: Vec<SurfacePlot>,
}

impl From<SurfacePlotsSnapshot> for SurfacePlots {
    fn from(snapshot: SurfacePlotsSnapshot) -> Self {
        Self {
            valid_time: snapshot.valid_time,
            counts: SurfacePlotCounts {
                matched: snapshot.counts.matched,
                stale: snapshot.counts.stale,
                no_observation: snapshot.counts.no_observation,
                failed: snapshot.counts.failed,
                nearby: snapshot.counts.nearby,
                queried: snapshot.counts.queried,
                unqueried: snapshot.counts.unqueried,
            },
            plots: snapshot
                .plots
                .into_iter()
                .map(|plot| SurfacePlot {
                    id: plot.id,
                    longitude: plot.longitude,
                    latitude: plot.latitude,
                    valid: plot.valid,
                    offset_min: plot.offset_min,
                    stale: plot.stale,
                    availability: plot.availability,
                    wind_state: plot.wind_state,
                    staff: plot.staff.map(|s| StaffSpec {
                        angle_deg: s.angle_deg,
                        pennants: s.pennants,
                        barbs: s.barbs,
                        halves: s.halves,
                    }),
                    temperature_c: plot.temperature_c,
                    dewpoint_c: plot.dewpoint_c,
                    upper_text: plot.upper_text,
                    lower_text: plot.lower_text,
                    label: plot.label,
                    description: plot.description,
                    raw_metar: plot.raw_metar,
                })
                .collect(),
        }
    }
}

fn text_ok(field: &str, value: &str, low: usize, high: usize) -> Result<(), String> {
    let bytes = value.len();
    let ok = if bytes < low {
        false
    } else if bytes <= high && value.is_ascii() {
        true
    } else if bytes > high.saturating_mul(4) {
        false
    } else {
        (low..=high).contains(&value.chars().count())
    };
    if ok {
        Ok(())
    } else {
        Err(format!("{field} must be {low} to {high} characters"))
    }
}

fn time_ok(value: Option<&str>) -> Result<(), String> {
    match value {
        None => Ok(()),
        Some(text) if (10..=40).contains(&text.len()) && text.is_ascii() => Ok(()),
        Some(_) => Err("a plot time must be an RFC 3339 time".into()),
    }
}

impl StaffSpec {
    fn validate(&self) -> Result<(), String> {
        if !(0.0..360.0).contains(&self.angle_deg) {
            return Err("a staff angle must be within [0, 360)".into());
        }
        if self.pennants > 5 || self.barbs > 4 || self.halves > 1 {
            return Err("a staff carries at most 5 pennants, 4 barbs, and 1 half".into());
        }
        Ok(())
    }
}

impl SurfacePlot {
    fn validate(&self, offset_ok: fn(f64) -> bool) -> Result<(), String> {
        if !self.temperature_c.is_none_or(f64::is_finite)
            || !self.dewpoint_c.is_none_or(f64::is_finite)
        {
            return Err("surface temperatures must be finite or null".into());
        }
        text_ok("id", &self.id, 1, 16)?;
        if !(-90.0..=90.0).contains(&self.latitude) {
            return Err("latitude must be within [-90, 90]".into());
        }
        if !(-180.0..=180.0).contains(&self.longitude) {
            return Err("longitude must be within [-180, 180]".into());
        }
        time_ok(self.valid.as_deref())?;
        text_ok("label", &self.label, 1, 120)?;
        text_ok("description", &self.description, 1, 600)?;
        if let Some(raw) = &self.raw_metar {
            text_ok("rawMetar", raw, 1, 2048)?;
        }
        text_ok("upperText", &self.upper_text, 1, 4)?;
        text_ok("lowerText", &self.lower_text, 1, 4)?;
        if !matches!(
            self.availability.as_str(),
            "available" | "unavailable" | "unknown"
        ) {
            return Err("an availability must be available, unavailable, or unknown".into());
        }
        if !matches!(
            self.wind_state.as_str(),
            "available" | "calm" | "missing" | "direction-missing"
        ) {
            return Err(
                "a wind state must be available, calm, missing, or direction-missing".into(),
            );
        }
        match self.offset_min {
            Some(offset) if self.valid.is_some() && offset_ok(offset) => {}
            Some(_) => return Err("a plot offset must belong to a plot with a time".into()),
            None if self.valid.is_none() => {}
            None => return Err("a plot with a time carries its offset".into()),
        }
        if self.staff.is_some() != (self.wind_state == "available") {
            return Err("a wind staff belongs to an available wind only".into());
        }
        match &self.staff {
            Some(staff) => staff.validate(),
            None => Ok(()),
        }
    }
}

impl SurfacePlots {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_with(MAX_PLOTS, |offset| (-60.0..=60.0).contains(&offset))
    }

    pub fn validate_latest(&self) -> Result<(), String> {
        self.validate_with(MAX_LATEST_PLOTS, |offset| {
            (-MAX_LATEST_OFFSET_MIN..=MAX_LATEST_OFFSET_MIN).contains(&offset)
        })
    }

    fn validate_with(&self, max_plots: usize, offset_ok: fn(f64) -> bool) -> Result<(), String> {
        text_ok("validTime", &self.valid_time, 10, 40)?;
        if self.plots.len() > max_plots {
            return Err("too many station plots".into());
        }
        let mut seen = HashSet::with_capacity(self.plots.len());
        let (mut matched, mut stale, mut no_observation, mut failed) = (0u32, 0u32, 0u32, 0u32);
        for plot in &self.plots {
            if !seen.insert(plot.id.as_str()) {
                return Err("a station appears twice in the plots".into());
            }
            if plot.stale {
                stale += 1;
            }
            match plot.availability.as_str() {
                "available" => matched += 1,
                "unavailable" => no_observation += 1,
                "unknown" => failed += 1,
                _ => {}
            }
        }
        if self.counts.unqueried.checked_add(self.counts.queried) != Some(self.counts.nearby) {
            return Err("the station counts do not add up".into());
        }
        for (name, count, observed) in [
            ("matched", self.counts.matched, matched),
            ("stale", self.counts.stale, stale),
            ("noObservation", self.counts.no_observation, no_observation),
            ("failed", self.counts.failed, failed),
        ] {
            if count != observed {
                return Err(format!("the {name} count disagrees with the records"));
            }
        }
        self.plots
            .iter()
            .try_for_each(|plot| plot.validate(offset_ok))
    }
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
