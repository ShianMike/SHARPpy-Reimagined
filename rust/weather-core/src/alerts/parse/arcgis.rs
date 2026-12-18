//! Streaming ArcGIS MapServer GeoJSON `FeatureCollection` decoder for NWS warning/watch layers.

use super::geometry::{AlertGeometrySeed, BoundedGeomOutcome, MAX_ALERT_POINTS};
use super::record::{
    evaluate_props, PropsDecision, RawAlertProps, RawAlertPropsSeed, SnapshotState,
};
use super::{
    Alert, BoundedFeaturesSeqSeed, Colours, EnvelopeCheck, FeatureStreamState, Snapshot,
    StrictBoolSeed, MAX_FEATURES,
};
use crate::format_rfc3339_utc;
use crate::geojson_stream::skip::{
    deserialize_raw_seed, drain_seq, enter_depth, validate_document_str, validate_raw_value,
    ValidatedSkipSeed, ROOT_DEPTH,
};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use time::OffsetDateTime;

struct AlertFeatureSeed<'a, 'b> {
    remaining_depth: u8,
    state: &'b mut SnapshotState<'a>,
}

impl<'de> DeserializeSeed<'de> for AlertFeatureSeed<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        if self.state.collection_invalid {
            return ValidatedSkipSeed::new(self.remaining_depth).deserialize(deserializer);
        }
        struct V<'a, 'b> {
            remaining_depth: u8,
            state: &'b mut SnapshotState<'a>,
        }
        impl<'de> Visitor<'de> for V<'_, '_> {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON alert Feature")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let field_depth = enter_depth(self.remaining_depth)?;
                let mut raw_props: Option<RawAlertProps> = None;
                let mut saw_props_when_errored = false;
                let mut geometry_raw: Option<&'de RawValue> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "properties" => {
                            if self.state.domain_error.is_some() {
                                saw_props_when_errored = true;
                                map.next_value_seed(ValidatedSkipSeed::new(field_depth))?;
                            } else {
                                raw_props =
                                    Some(map.next_value_seed(RawAlertPropsSeed(field_depth))?);
                            }
                        }
                        "geometry" if self.state.domain_error.is_none() => {
                            let raw = map.next_value::<&'de RawValue>()?;
                            if let Some(prev) = geometry_raw.replace(raw) {
                                validate_raw_value(prev, field_depth)?;
                            }
                        }
                        _ => {
                            map.next_value_seed(ValidatedSkipSeed::new(field_depth))?;
                        }
                    }
                }

                if self.state.domain_error.is_some() {
                    if !saw_props_when_errored && raw_props.is_none() {
                        self.state.collection_invalid = true;
                    }
                    if let Some(raw) = geometry_raw {
                        validate_raw_value(raw, field_depth)?;
                    }
                    return Ok(());
                }

                let Some(props) = raw_props else {
                    if let Some(raw) = geometry_raw {
                        validate_raw_value(raw, field_depth)?;
                    }
                    self.state.collection_invalid = true;
                    return Ok(());
                };

                match evaluate_props(
                    props,
                    self.state.layer,
                    self.state.now,
                    self.state.preferred,
                ) {
                    Ok(PropsDecision::Skip) => {
                        if let Some(raw) = geometry_raw {
                            validate_raw_value(raw, field_depth)?;
                        }
                    }
                    Err(err) => {
                        if let Some(raw) = geometry_raw {
                            validate_raw_value(raw, field_depth)?;
                        }
                        self.state.domain_error = Some(err);
                    }
                    Ok(PropsDecision::Active(active)) => {
                        let geom = match geometry_raw {
                            Some(raw) => {
                                let max_store = MAX_ALERT_POINTS
                                    .saturating_sub(*self.state.points)
                                    .saturating_add(1);
                                deserialize_raw_seed(
                                    raw,
                                    AlertGeometrySeed {
                                        remaining_depth: field_depth,
                                        max_store,
                                    },
                                )?
                            }
                            None => BoundedGeomOutcome::Invalid,
                        };
                        if let Err(err) = self.state.validate_and_record_alert(active, geom) {
                            self.state.domain_error = Some(err);
                        }
                    }
                }
                Ok(())
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                self.state.collection_invalid = true;
                Ok(())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                self.state.collection_invalid = true;
                Ok(())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                self.state.collection_invalid = true;
                Ok(())
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    self.state.collection_invalid = true;
                    Ok(())
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                self.state.collection_invalid = true;
                Ok(())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                self.state.collection_invalid = true;
                Ok(())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                self.state.collection_invalid = true;
                Ok(())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                self.state.collection_invalid = true;
                let child = enter_depth(self.remaining_depth)?;
                drain_seq(&mut seq, child)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            state: self.state,
        })
    }
}

impl FeatureStreamState for SnapshotState<'_> {
    fn feature_count(&self) -> usize {
        self.feature_count
    }

    fn increment_feature_count(&mut self) {
        self.feature_count += 1;
    }

    fn mark_collection_invalid(&mut self) {
        self.collection_invalid = true;
    }

    fn next_feature<'de, A: SeqAccess<'de>>(
        &mut self,
        seq: &mut A,
        elem_depth: u8,
    ) -> Result<Option<()>, A::Error> {
        seq.next_element_seed(AlertFeatureSeed {
            remaining_depth: elem_depth,
            state: self,
        })
    }
}

struct AlertCollectionSeed<'a, 'b>(&'b mut SnapshotState<'a>);

impl<'de> DeserializeSeed<'de> for AlertCollectionSeed<'_, '_> {
    type Value = EnvelopeCheck;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, 'b>(&'b mut SnapshotState<'a>);
        impl<'de> Visitor<'de> for V<'_, '_> {
            type Value = EnvelopeCheck;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON alert FeatureCollection")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let val_depth = enter_depth(ROOT_DEPTH)?;
                let mut has_error = false;
                let mut exceeded_limit: Option<Option<bool>> = None;
                let mut features_raw: Option<&'de RawValue> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "error" => {
                            has_error = true;
                            map.next_value_seed(ValidatedSkipSeed::new(val_depth))?;
                        }
                        "exceededTransferLimit" => {
                            exceeded_limit = Some(map.next_value_seed(StrictBoolSeed(val_depth))?);
                        }
                        "features" => {
                            let raw = map.next_value::<&'de RawValue>()?;
                            if let Some(prev) = features_raw.replace(raw) {
                                validate_raw_value(prev, val_depth)?;
                            }
                        }
                        _ => {
                            map.next_value_seed(ValidatedSkipSeed::new(val_depth))?;
                        }
                    }
                }

                if has_error {
                    if let Some(raw) = features_raw {
                        validate_raw_value(raw, val_depth)?;
                    }
                    return Ok(EnvelopeCheck::NotObjectOrHasError);
                }
                if matches!(exceeded_limit, Some(None) | Some(Some(true))) {
                    if let Some(raw) = features_raw {
                        validate_raw_value(raw, val_depth)?;
                    }
                    return Ok(EnvelopeCheck::IncompleteCollection);
                }
                let Some(raw) = features_raw else {
                    return Ok(EnvelopeCheck::IncompleteCollection);
                };
                let is_array = deserialize_raw_seed(
                    raw,
                    BoundedFeaturesSeqSeed {
                        remaining_depth: val_depth,
                        state: self.0,
                    },
                )?;
                if !is_array || self.0.collection_invalid {
                    Ok(EnvelopeCheck::IncompleteCollection)
                } else {
                    Ok(EnvelopeCheck::Ok)
                }
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(ROOT_DEPTH)?;
                drain_seq(&mut seq, child)?;
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(EnvelopeCheck::NotObjectOrHasError)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

pub(super) fn decode_snapshot_layers(
    valid_time: OffsetDateTime,
    now: OffsetDateTime,
    storms_text: &str,
    zones_text: &str,
    storm_colours: &Colours,
    zone_colours: &Colours,
) -> Result<(Snapshot, bool), String> {
    let mut alerts: Vec<Alert> = Vec::new();
    let mut identities = HashMap::new();
    let mut preferred = HashSet::new();
    let mut points = 0usize;
    let mut empty_zones = false;

    for (layer, payload_text, colours) in [
        (0, storms_text, storm_colours),
        (1, zones_text, zone_colours),
    ] {
        let mut state = SnapshotState {
            layer,
            now,
            colours,
            alerts: &mut alerts,
            identities: &mut identities,
            preferred: &mut preferred,
            points: &mut points,
            feature_count: 0,
            collection_invalid: false,
            domain_error: None,
        };
        let mut de = serde_json::Deserializer::from_str(payload_text);
        let check = AlertCollectionSeed(&mut state)
            .deserialize(&mut de)
            .and_then(|res| {
                de.end()?;
                Ok(res)
            })
            .map_err(|stream_err| {
                let error = validate_document_str(payload_text)
                    .err()
                    .unwrap_or(stream_err);
                format!("NWS alerts could not be read: {error}")
            })?;

        match check {
            EnvelopeCheck::NotObjectOrHasError => {
                return Err("NWS did not return a usable alert collection".into());
            }
            EnvelopeCheck::IncompleteCollection => {
                return Err("NWS returned an incomplete alert collection".into());
            }
            EnvelopeCheck::Ok => {}
        }
        if let Some(err) = state.domain_error {
            return Err(err);
        }
        if layer == 1 {
            empty_zones = state.feature_count == 0;
        }
    }
    if alerts.len() > MAX_FEATURES {
        return Err("NWS returned too many active alerts".into());
    }
    let confirm = empty_zones || alerts.is_empty();
    Ok((
        Snapshot {
            valid_time: format_rfc3339_utc(valid_time),
            fetched_at: format_rfc3339_utc(now),
            alerts,
        },
        confirm,
    ))
}
