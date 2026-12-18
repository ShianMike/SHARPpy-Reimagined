mod arcgis;
mod cap;
pub(super) mod geometry;
mod record;

use crate::geojson_stream::skip::{drain_map, drain_seq, enter_depth, ValidatedSkipSeed};
use geometry::Polygons;
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub(super) type Colours = HashMap<Vec<String>, String>;

const MAX_FEATURES: usize = 4_000;

#[derive(Debug, Serialize)]
pub struct Alert {
    pub id: String,
    pub event: String,
    pub kind: &'static str,
    pub office: String,
    pub issued: String,
    pub expires: String,
    pub colour: String,
    pub source_url: String,
    pub polygons: Polygons,
}

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub valid_time: String,
    pub fetched_at: String,
    pub alerts: Vec<Alert>,
}

enum EnvelopeCheck {
    NotObjectOrHasError,
    IncompleteCollection,
    Ok,
}

fn text(value: &str, maximum: usize) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > maximum {
        return Err("NWS supplied invalid alert metadata".into());
    }
    Ok(value.to_owned())
}

fn timestamp(value: &str) -> Result<OffsetDateTime, String> {
    OffsetDateTime::parse(value.trim(), &Rfc3339)
        .map_err(|_| "NWS supplied an invalid alert time".into())
}

pub(super) fn colours(payload: Value, layer: usize) -> Result<Colours, String> {
    let groups = payload
        .pointer("/drawingInfo/renderer/uniqueValueGroups")
        .and_then(Value::as_array)
        .ok_or("NWS alert colours are unavailable")?;
    let mut result = HashMap::new();
    for group in groups {
        for item in group
            .get("classes")
            .and_then(Value::as_array)
            .ok_or("NWS supplied invalid alert colours")?
        {
            let path = if layer == 0 {
                "/symbol/outline/color"
            } else {
                "/symbol/color"
            };
            let rgb = item
                .pointer(path)
                .and_then(Value::as_array)
                .ok_or("NWS supplied an invalid alert colour")?;
            if rgb.len() < 3 {
                return Err("NWS supplied an invalid alert colour".into());
            }
            let mut bytes = [0u8; 3];
            for (to, from) in bytes.iter_mut().zip(rgb) {
                *to = from
                    .as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or("NWS supplied an invalid alert colour")?;
            }
            for values in item
                .get("values")
                .and_then(Value::as_array)
                .ok_or("NWS supplied invalid alert colours")?
            {
                let values: Vec<String> = serde_json::from_value(values.clone())
                    .map_err(|_| "NWS supplied invalid alert colours")?;
                result.insert(
                    values,
                    format!("#{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2]),
                );
            }
        }
    }
    if result.is_empty() {
        return Err("NWS alert colours are unavailable".into());
    }
    Ok(result)
}

#[derive(Default)]
enum StrField {
    #[default]
    Missing,
    Null,
    NonString,
    Str(String),
}

impl StrField {
    fn as_str(&self) -> Option<&str> {
        match self {
            StrField::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn into_required(self) -> Result<String, String> {
        match self {
            StrField::Str(s) => Ok(s),
            _ => Err("NWS supplied invalid alert metadata".into()),
        }
    }

    fn into_optional(self) -> Result<Option<String>, String> {
        match self {
            StrField::Missing | StrField::Null => Ok(None),
            StrField::Str(s) => Ok(Some(s)),
            StrField::NonString => Err("NWS supplied invalid alert metadata".into()),
        }
    }
}

#[derive(Clone, Copy)]
struct StrFieldSeed(u8);

impl<'de> DeserializeSeed<'de> for StrFieldSeed {
    type Value = StrField;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = StrField;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(StrField::Str(v.to_owned()))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(StrField::Str(v))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrField::Null)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrField::Null)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StrField::NonString)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StrField::NonString)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StrField::NonString)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(StrField::NonString)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_seq(&mut seq, child)?;
                Ok(StrField::NonString)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(StrField::NonString)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

#[derive(Clone, Copy)]
struct StrictBoolSeed(u8);

impl<'de> DeserializeSeed<'de> for StrictBoolSeed {
    type Value = Option<bool>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<bool>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("boolean")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(Some(v))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(None)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_seq(&mut seq, child)?;
                Ok(None)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

trait FeatureStreamState {
    fn feature_count(&self) -> usize;
    fn increment_feature_count(&mut self);
    fn mark_collection_invalid(&mut self);
    fn next_feature<'de, A: SeqAccess<'de>>(
        &mut self,
        seq: &mut A,
        elem_depth: u8,
    ) -> Result<Option<()>, A::Error>;
}

struct BoundedFeaturesSeqSeed<'a, S> {
    remaining_depth: u8,
    state: &'a mut S,
}

impl<'de, S: FeatureStreamState> DeserializeSeed<'de> for BoundedFeaturesSeqSeed<'_, S> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, S> {
            remaining_depth: u8,
            state: &'a mut S,
        }
        impl<'de, S: FeatureStreamState> Visitor<'de> for V<'_, S> {
            type Value = bool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("features array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let elem_depth = enter_depth(self.remaining_depth)?;
                loop {
                    if self.state.feature_count() >= MAX_FEATURES {
                        if seq
                            .next_element_seed(ValidatedSkipSeed::new(elem_depth))?
                            .is_some()
                        {
                            self.state.increment_feature_count();
                            self.state.mark_collection_invalid();
                            drain_seq(&mut seq, elem_depth)?;
                        }
                        break;
                    }
                    let Some(()) = self.state.next_feature(&mut seq, elem_depth)? else {
                        break;
                    };
                    self.state.increment_feature_count();
                }
                Ok(true)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(false)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                drain_map(&mut map, child)?;
                Ok(false)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            state: self.state,
        })
    }
}

pub fn snapshot_bytes(
    valid_time: OffsetDateTime,
    now: OffsetDateTime,
    storms: &[u8],
    zones: &[u8],
    storm_colours: &Colours,
    zone_colours: &Colours,
) -> Result<(Snapshot, bool), String> {
    let storms_text = std::str::from_utf8(storms)
        .map_err(|error| format!("NWS alerts could not be read: {error}"))?;
    let zones_text = std::str::from_utf8(zones)
        .map_err(|error| format!("NWS alerts could not be read: {error}"))?;
    arcgis::decode_snapshot_layers(
        valid_time,
        now,
        storms_text,
        zones_text,
        storm_colours,
        zone_colours,
    )
}

pub fn confirm_empty_bytes(payload: &[u8], now: OffsetDateTime) -> Result<(), String> {
    let text = std::str::from_utf8(payload)
        .map_err(|error| format!("NWS alerts could not be read: {error}"))?;
    cap::decode_confirm_empty(text, now)
}

#[cfg(test)]
pub(super) fn snapshot(
    valid_time: OffsetDateTime,
    now: OffsetDateTime,
    storms: Value,
    zones: Value,
    storm_colours: &Colours,
    zone_colours: &Colours,
) -> Result<(Snapshot, bool), String> {
    let storms_bytes = serde_json::to_vec(&storms).expect("test JSON");
    let zones_bytes = serde_json::to_vec(&zones).expect("test JSON");
    snapshot_bytes(
        valid_time,
        now,
        &storms_bytes,
        &zones_bytes,
        storm_colours,
        zone_colours,
    )
}

#[cfg(test)]
pub(super) fn confirm_empty(payload: Value, now: OffsetDateTime) -> Result<(), String> {
    let bytes = serde_json::to_vec(&payload).expect("test JSON");
    confirm_empty_bytes(&bytes, now)
}
