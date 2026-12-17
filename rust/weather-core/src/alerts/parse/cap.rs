//! Streaming CAP (`api.weather.gov/alerts/active`) empty-status confirmation decoder.

use super::{
    text, timestamp, BoundedFeaturesSeqSeed, EnvelopeCheck, FeatureStreamState, StrField,
    StrFieldSeed, StrictBoolSeed,
};
use crate::geojson_stream::skip::{
    deserialize_raw_seed, drain_seq, enter_depth, validate_document_str, validate_raw_value,
    ValidatedSkipSeed, ROOT_DEPTH,
};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;
use time::OffsetDateTime;

#[derive(Default)]
struct CapProps {
    is_object: bool,
    event: StrField,
    status: StrField,
    message_type: StrField,
    expires: StrField,
}

#[derive(Clone, Copy)]
struct CapPropsSeed(u8);

impl<'de> DeserializeSeed<'de> for CapPropsSeed {
    type Value = CapProps;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = CapProps;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("CAP alert properties")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let mut out = CapProps {
                    is_object: true,
                    ..Default::default()
                };
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "event" => out.event = map.next_value_seed(StrFieldSeed(child))?,
                        "status" => out.status = map.next_value_seed(StrFieldSeed(child))?,
                        "messageType" => {
                            out.message_type = map.next_value_seed(StrFieldSeed(child))?;
                        }
                        "expires" => out.expires = map.next_value_seed(StrFieldSeed(child))?,
                        _ => {
                            map.next_value_seed(ValidatedSkipSeed::new(child))?;
                        }
                    }
                }
                Ok(out)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CapProps::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CapProps::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CapProps::default())
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(CapProps::default())
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CapProps::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CapProps::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CapProps::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_seq(&mut seq, child)?;
                Ok(CapProps::default())
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

#[derive(Clone, Copy)]
struct CapPaginationHasNextSeed(u8);

impl<'de> DeserializeSeed<'de> for CapPaginationHasNextSeed {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = bool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("pagination object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let mut has_next = false;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key.as_ref() == "next" {
                        has_next = match map.next_value_seed(StrFieldSeed(child))? {
                            StrField::Missing | StrField::Null => false,
                            StrField::Str(s) if s.is_empty() => false,
                            _ => true,
                        };
                    } else {
                        map.next_value_seed(ValidatedSkipSeed::new(child))?;
                    }
                }
                Ok(has_next)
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
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_seq(&mut seq, child)?;
                Ok(false)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

struct CapState {
    now: OffsetDateTime,
    feature_count: usize,
    collection_invalid: bool,
    domain_error: Option<String>,
}

struct CapFeatureSeed<'a> {
    remaining_depth: u8,
    state: &'a mut CapState,
}

impl<'de> DeserializeSeed<'de> for CapFeatureSeed<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        if self.state.collection_invalid {
            return ValidatedSkipSeed::new(self.remaining_depth).deserialize(deserializer);
        }
        struct V<'a> {
            remaining_depth: u8,
            state: &'a mut CapState,
        }
        impl<'de> Visitor<'de> for V<'_> {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("CAP Feature")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let field_depth = enter_depth(self.remaining_depth)?;
                let mut props_opt: Option<CapProps> = None;
                let mut saw_props_when_errored = false;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key.as_ref() == "properties" {
                        if self.state.domain_error.is_some() {
                            saw_props_when_errored = true;
                            map.next_value_seed(ValidatedSkipSeed::new(field_depth))?;
                        } else {
                            props_opt = Some(map.next_value_seed(CapPropsSeed(field_depth))?);
                        }
                    } else {
                        map.next_value_seed(ValidatedSkipSeed::new(field_depth))?;
                    }
                }

                if self.state.domain_error.is_some() {
                    if !saw_props_when_errored && props_opt.is_none() {
                        self.state.collection_invalid = true;
                    }
                    return Ok(());
                }

                let Some(props) = props_opt else {
                    self.state.collection_invalid = true;
                    return Ok(());
                };
                if !props.is_object {
                    self.state.domain_error = Some("NWS supplied invalid alert metadata".into());
                    return Ok(());
                }
                let Some(raw_event) = props.event.as_str() else {
                    self.state.domain_error = Some("NWS supplied invalid alert metadata".into());
                    return Ok(());
                };
                let event = match text(raw_event, 120) {
                    Ok(ev) => ev,
                    Err(err) => {
                        self.state.domain_error = Some(err);
                        return Ok(());
                    }
                };
                if (event.ends_with(" Warning") || event.ends_with(" Watch"))
                    && props.status.as_str() == Some("Actual")
                    && props.message_type.as_str() != Some("Cancel")
                {
                    let Some(raw_exp) = props.expires.as_str() else {
                        self.state.domain_error = Some("NWS supplied an invalid alert time".into());
                        return Ok(());
                    };
                    match timestamp(raw_exp) {
                        Ok(exp) if exp > self.state.now => {
                            self.state.domain_error = Some(
                                "NWS map areas are temporarily incomplete; active warnings or watches still exist. Refresh to check again"
                                    .into(),
                            );
                        }
                        Ok(_) => {}
                        Err(err) => {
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

impl FeatureStreamState for CapState {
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
        seq.next_element_seed(CapFeatureSeed {
            remaining_depth: elem_depth,
            state: self,
        })
    }
}

struct CapCollectionSeed<'a>(&'a mut CapState);

impl<'de> DeserializeSeed<'de> for CapCollectionSeed<'_> {
    type Value = EnvelopeCheck;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a>(&'a mut CapState);
        impl<'de> Visitor<'de> for V<'_> {
            type Value = EnvelopeCheck;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("CAP FeatureCollection")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let val_depth = enter_depth(ROOT_DEPTH)?;
                let mut has_error = false;
                let mut has_next_page = false;
                let mut exceeded_limit: Option<Option<bool>> = None;
                let mut features_raw: Option<&'de RawValue> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "error" => {
                            has_error = true;
                            map.next_value_seed(ValidatedSkipSeed::new(val_depth))?;
                        }
                        "pagination" => {
                            has_next_page =
                                map.next_value_seed(CapPaginationHasNextSeed(val_depth))?;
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
                if has_next_page || matches!(exceeded_limit, Some(None) | Some(Some(true))) {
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

pub(super) fn decode_confirm_empty(text: &str, now: OffsetDateTime) -> Result<(), String> {
    let mut state = CapState {
        now,
        feature_count: 0,
        collection_invalid: false,
        domain_error: None,
    };
    let mut de = serde_json::Deserializer::from_str(text);
    let check = CapCollectionSeed(&mut state)
        .deserialize(&mut de)
        .and_then(|res| {
            de.end()?;
            Ok(res)
        })
        .map_err(|stream_err| {
            let error = validate_document_str(text).err().unwrap_or(stream_err);
            format!("NWS alerts could not be read: {error}")
        })?;

    match check {
        EnvelopeCheck::NotObjectOrHasError => {
            return Err("NWS did not return a usable alert collection".into());
        }
        EnvelopeCheck::IncompleteCollection => {
            return Err("NWS did not provide a complete alert status check".into());
        }
        EnvelopeCheck::Ok => {}
    }
    if let Some(err) = state.domain_error {
        return Err(err);
    }
    Ok(())
}
