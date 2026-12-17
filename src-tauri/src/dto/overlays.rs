//! Map overlay DTOs: SPC outlooks, place labels, and station availability.
//! Read from the bridge in snake_case, written to the webview in camelCase.

use serde::{Deserialize, Serialize};

use crate::dto::map::colour_ok;
use crate::dto::stations::{
    check_record, Station, StationAvailability as StationAvailabilityState, MAX_ID_CHARS,
};
use crate::python::protocol::BridgeStation;

pub const MAX_AREAS: usize = 256;
pub const MAX_RING_POINTS: usize = 100_000;
pub const MAX_PLACES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct OutlookArea {
    pub label: String,
    pub description: String,
    pub fill: Option<String>,
    pub stroke: String,
    pub rank: i64,
    pub hatch: bool,
    pub hatch_level: u8,
    /// The exterior ring, then holes; `[lon, lat]` points, not repeated at the end.
    pub rings: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct DiscussionSection {
    pub heading: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct OutlookDiscussion {
    pub headline: String,
    pub summary: String,
    pub sections: Vec<DiscussionSection>,
    pub issued: Option<String>,
    pub source_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct Outlook {
    pub title: String,
    pub subtitle: String,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub issued: Option<String>,
    /// False when the nearest outlook found does not cover the requested time.
    pub covers: bool,
    pub source_url: String,
    pub attribution: String,
    /// The highest risk tier's coverage for a latest-issuance request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected_states: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussion: Option<OutlookDiscussion>,
    pub areas: Vec<OutlookArea>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all(serialize = "camelCase", deserialize = "snake_case"),
    deny_unknown_fields
)]
pub struct SpcOutlook {
    pub product: String,
    pub valid_time: Option<String>,
    /// None when SPC published nothing for the time (or it could not be found).
    pub outlook: Option<Outlook>,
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

impl SpcOutlook {
    pub fn validate(&self) -> Result<(), String> {
        let Some(outlook) = &self.outlook else {
            return Ok(());
        };
        text_ok("title", &outlook.title, 0, 300)?;
        if let Some(states) = &outlook.affected_states {
            if states.len() > 49 {
                return Err("too many affected states".into());
            }
            for state in states {
                text_ok("affected state", state, 1, 32)?;
            }
        }
        if let Some(discussion) = &outlook.discussion {
            text_ok("discussion headline", &discussion.headline, 0, 600)?;
            text_ok("discussion summary", &discussion.summary, 0, 1_500)?;
            text_ok("discussion source url", &discussion.source_url, 1, 500)?;
            if discussion.sections.len() > 24 {
                return Err("too many discussion sections".into());
            }
            for section in &discussion.sections {
                text_ok("section heading", &section.heading, 1, 200)?;
                text_ok("section body", &section.body, 1, 12_000)?;
            }
        }
        if outlook.areas.len() > MAX_AREAS {
            return Err("too many outlook areas".into());
        }
        for area in &outlook.areas {
            text_ok("label", &area.label, 0, 120)?;
            let mut points = 0usize;
            let ok = area.fill.as_deref().is_none_or(colour_ok)
                && colour_ok(&area.stroke)
                && area.rings.iter().all(|ring| {
                    points = points.saturating_add(ring.len());
                    points <= MAX_RING_POINTS
                })
                && area.rings.iter().all(|ring| {
                    ring.iter().all(|&[lon, lat]| {
                        (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
                    })
                });
            if !ok {
                return Err(format!("outlook area {:?} is malformed", area.label));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub name: String,
    #[serde(rename(serialize = "latitude", deserialize = "lat"))]
    pub lat: f64,
    #[serde(rename(serialize = "longitude", deserialize = "lon"))]
    pub lon: f64,
    /// 1: a major city; 2: a town.
    pub tier: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceLabels {
    pub places: Vec<Place>,
}

impl PlaceLabels {
    pub fn validate(&self) -> Result<(), String> {
        if self.places.len() > MAX_PLACES {
            return Err("too many places".into());
        }
        for place in &self.places {
            text_ok("name", &place.name, 1, 200)?;
            if !(-90.0..=90.0).contains(&place.lat) {
                return Err("latitude must be within [-90, 90]".into());
            }
            if !(-180.0..=180.0).contains(&place.lon) {
                return Err("longitude must be within [-180, 180]".into());
            }
            if !(1..=2).contains(&place.tier) {
                return Err("tier must be 1 or 2".into());
            }
        }
        Ok(())
    }
}

/// `stations.availability` as the bridge sends it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvailabilityResult {
    pub observation_time: String,
    pub listed_ids: Vec<String>,
    pub extra_stations: Vec<BridgeStation>,
    pub dropped_count: u32,
}

/// The public availability DTO; extra stations are listed by UWyo but not bundled.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityReport {
    pub observation_time: String,
    pub listed_ids: Vec<String>,
    pub extra_stations: Vec<Station>,
    pub dropped_count: u32,
}

impl AvailabilityResult {
    /// Applies the record rule to the ids and the extra stations, as the catalogue does.
    pub fn into_report(self) -> AvailabilityReport {
        let mut dropped = self.dropped_count;
        let mut listed_ids = self.listed_ids;
        listed_ids.retain(|id| {
            let bytes = id.as_bytes();
            if bytes.is_empty() || bytes.len() > MAX_ID_CHARS * 4 {
                return false;
            }
            if bytes.len() <= MAX_ID_CHARS && id.is_ascii() {
                !matches!(bytes[0], b' ' | b'\t'..=b'\r')
                    && !matches!(bytes[bytes.len() - 1], b' ' | b'\t'..=b'\r')
            } else {
                id.trim() == id && (1..=MAX_ID_CHARS).contains(&id.chars().count())
            }
        });
        let mut extra_stations = Vec::with_capacity(self.extra_stations.len());
        for record in self.extra_stations {
            if check_record(
                &record.id,
                &record.name,
                record.lat,
                record.lon,
                &record.src,
            )
            .is_err()
            {
                dropped = dropped.saturating_add(1);
                continue;
            }
            extra_stations.push(Station {
                id: record.id,
                name: record.name,
                latitude: record.lat,
                longitude: record.lon,
                source: record.src,
                availability: StationAvailabilityState::Listed,
            });
        }
        AvailabilityReport {
            observation_time: self.observation_time,
            listed_ids,
            extra_stations,
            dropped_count: dropped,
        }
    }
}

#[cfg(test)]
#[path = "overlays_tests.rs"]
mod tests;
