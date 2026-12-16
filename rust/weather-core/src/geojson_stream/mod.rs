//! Streaming, bounded GeoJSON `FeatureCollection` and Polygon/MultiPolygon decoders.
//!
//! Avoids materializing a full `serde_json::Value` DOM for multi-megabyte SPC and WPC
//! GeoJSON payloads while preserving exact UTF-8, JSON syntax, UTF-16 escape validation,
//! finite float checks, 128-container recursion limits, `Value`-map last-member-wins
//! semantics, ring deduplication, coordinate bounds, and post-truncation timestamp scanning.

pub(crate) mod geometry;
pub(crate) mod skip;

#[cfg(test)]
mod tests;

use geometry::stream_geometry_polygons;
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use skip::{
    deserialize_raw_seed, drain_map, drain_seq, enter_depth, validate_document_str,
    validate_raw_str, validate_raw_value, ValidatedSkipSeed, ROOT_DEPTH,
};
use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

/// Per-product lightweight property extractor using a custom `MapAccess` loop so repeated
/// keys obey `serde_json::Value` last-member-wins semantics and unknown fields are validated
/// without retention via `ValidatedSkipSeed`.
pub(crate) trait FeatureProperties<'de>: Sized {
    fn deserialize_from_map<A: MapAccess<'de>>(map: A, field_depth: u8) -> Result<Self, A::Error>;

    /// Return `false` if this feature's properties disqualify its geometry so `"geometry"`
    /// is validated via `ValidatedSkipSeed` without allocating polygon rings.
    fn wants_geometry(&self) -> bool {
        true
    }
}

/// On-demand streaming handle for the final `"geometry"` member of an admitted feature.
pub(crate) struct FeatureGeometry<'a, 'de> {
    raw: Option<&'de RawValue>,
    remaining_depth: u8,
    truncated: &'a mut bool,
}

impl<'de> FeatureGeometry<'_, 'de> {
    #[inline]
    pub(crate) fn is_admitted(&self) -> bool {
        !*self.truncated
            && self
                .raw
                .is_some_and(|raw| raw.get().trim_start().starts_with('{'))
    }

    pub(crate) fn for_each_polygon<G>(&mut self, mut on_polygon: G) -> Result<(), serde_json::Error>
    where
        G: FnMut(Vec<Vec<[f64; 2]>>) -> bool,
    {
        let Some(raw) = self.raw.take() else {
            return Ok(());
        };
        if *self.truncated {
            return validate_raw_str(raw, self.remaining_depth);
        }
        stream_geometry_polygons(raw, self.remaining_depth, self.truncated, &mut on_polygon)
    }
}

struct OptObjectSeed<P> {
    remaining_depth: u8,
    _marker: PhantomData<P>,
}

impl<P> OptObjectSeed<P> {
    #[inline]
    const fn new(remaining_depth: u8) -> Self {
        Self {
            remaining_depth,
            _marker: PhantomData,
        }
    }
}

impl<'de, P: FeatureProperties<'de>> DeserializeSeed<'de> for OptObjectSeed<P> {
    type Value = Option<P>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<P>(u8, PhantomData<P>);
        impl<'de, P: FeatureProperties<'de>> Visitor<'de> for V<P> {
            type Value = Option<P>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional properties object")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                P::deserialize_from_map(map, child).map(Some)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(None)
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
        }
        deserializer.deserialize_any(V(self.remaining_depth, PhantomData))
    }
}

struct FeatureSeed<'a, P, F> {
    remaining_depth: u8,
    admit_geometry: bool,
    geometry_truncated: &'a mut bool,
    on_feature: &'a mut F,
    _marker: PhantomData<P>,
}

impl<'de, P, F> DeserializeSeed<'de> for FeatureSeed<'_, P, F>
where
    P: FeatureProperties<'de>,
    F: for<'g> FnMut(Option<P>, &mut FeatureGeometry<'g, 'de>) -> Result<(), serde_json::Error>,
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, P, F> {
            remaining_depth: u8,
            admit_geometry: bool,
            geometry_truncated: &'a mut bool,
            on_feature: &'a mut F,
            _marker: PhantomData<P>,
        }
        impl<'de, P, F> Visitor<'de> for V<'_, P, F>
        where
            P: FeatureProperties<'de>,
            F: for<'g> FnMut(
                Option<P>,
                &mut FeatureGeometry<'g, 'de>,
            ) -> Result<(), serde_json::Error>,
        {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON Feature")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let field_depth = enter_depth(self.remaining_depth)?;
                let mut properties: Option<P> = None;
                let mut geometry_raw: Option<&'de RawValue> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "properties" => {
                            properties =
                                map.next_value_seed(OptObjectSeed::<P>::new(field_depth))?;
                        }
                        "geometry" if self.admit_geometry => {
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

                let wants_geom =
                    self.admit_geometry && properties.as_ref().is_some_and(P::wants_geometry);
                let active_raw = if wants_geom {
                    geometry_raw
                } else {
                    if let Some(raw) = geometry_raw {
                        validate_raw_value(raw, field_depth)?;
                    }
                    None
                };

                let mut geom = FeatureGeometry {
                    raw: active_raw,
                    remaining_depth: field_depth,
                    truncated: self.geometry_truncated,
                };
                (self.on_feature)(properties, &mut geom).map_err(de::Error::custom)?;
                if let Some(unconsumed) = geom.raw.take() {
                    validate_raw_value(unconsumed, field_depth)?;
                }
                Ok(())
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(())
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(())
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                drain_seq(&mut seq, child)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            admit_geometry: self.admit_geometry,
            geometry_truncated: self.geometry_truncated,
            on_feature: self.on_feature,
            _marker: PhantomData,
        })
    }
}

enum CollectionStatus {
    NotObject,
    MissingFeatures,
    Features { total_count: usize },
}

struct FeaturesSeqSeed<'a, P, F> {
    remaining_depth: u8,
    max_shapes: Option<usize>,
    on_feature: &'a mut F,
    _marker: PhantomData<P>,
}

impl<'de, P, F> DeserializeSeed<'de> for FeaturesSeqSeed<'_, P, F>
where
    P: FeatureProperties<'de>,
    F: for<'g> FnMut(Option<P>, &mut FeatureGeometry<'g, 'de>) -> Result<(), serde_json::Error>,
{
    type Value = Option<usize>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, P, F> {
            remaining_depth: u8,
            max_shapes: Option<usize>,
            on_feature: &'a mut F,
            _marker: PhantomData<P>,
        }
        impl<'de, P, F> Visitor<'de> for V<'_, P, F>
        where
            P: FeatureProperties<'de>,
            F: for<'g> FnMut(
                Option<P>,
                &mut FeatureGeometry<'g, 'de>,
            ) -> Result<(), serde_json::Error>,
        {
            type Value = Option<usize>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("features array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let elem_depth = enter_depth(self.remaining_depth)?;
                let mut raw_index = 0usize;
                let mut geometry_truncated = false;
                loop {
                    let within_cap = self.max_shapes.is_none_or(|cap| raw_index < cap);
                    let admit_geometry = within_cap && !geometry_truncated;
                    let Some(()) = seq.next_element_seed(FeatureSeed::<P, F> {
                        remaining_depth: elem_depth,
                        admit_geometry,
                        geometry_truncated: &mut geometry_truncated,
                        on_feature: self.on_feature,
                        _marker: PhantomData,
                    })?
                    else {
                        break;
                    };
                    raw_index += 1;
                }
                Ok(Some(raw_index))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(None)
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
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                drain_map(&mut map, child)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            max_shapes: self.max_shapes,
            on_feature: self.on_feature,
            _marker: PhantomData,
        })
    }
}

struct CollectionSeed<'a, P, F> {
    max_shapes: Option<usize>,
    on_feature: &'a mut F,
    _marker: PhantomData<P>,
}

impl<'de, P, F> DeserializeSeed<'de> for CollectionSeed<'_, P, F>
where
    P: FeatureProperties<'de>,
    F: for<'g> FnMut(Option<P>, &mut FeatureGeometry<'g, 'de>) -> Result<(), serde_json::Error>,
{
    type Value = CollectionStatus;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, P, F> {
            max_shapes: Option<usize>,
            on_feature: &'a mut F,
            _marker: PhantomData<P>,
        }
        impl<'de, P, F> Visitor<'de> for V<'_, P, F>
        where
            P: FeatureProperties<'de>,
            F: for<'g> FnMut(
                Option<P>,
                &mut FeatureGeometry<'g, 'de>,
            ) -> Result<(), serde_json::Error>,
        {
            type Value = CollectionStatus;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON FeatureCollection")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let val_depth = enter_depth(ROOT_DEPTH)?;
                let mut features_raw: Option<&'de RawValue> = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key.as_ref() == "features" {
                        let raw = map.next_value::<&'de RawValue>()?;
                        if let Some(prev) = features_raw.replace(raw) {
                            validate_raw_value(prev, val_depth)?;
                        }
                    } else {
                        map.next_value_seed(ValidatedSkipSeed::new(val_depth))?;
                    }
                }
                let Some(raw) = features_raw else {
                    return Ok(CollectionStatus::MissingFeatures);
                };
                let count_opt = deserialize_raw_seed(
                    raw,
                    FeaturesSeqSeed::<P, F> {
                        remaining_depth: val_depth,
                        max_shapes: self.max_shapes,
                        on_feature: self.on_feature,
                        _marker: PhantomData,
                    },
                )?;
                Ok(match count_opt {
                    Some(total_count) => CollectionStatus::Features { total_count },
                    None => CollectionStatus::MissingFeatures,
                })
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(ROOT_DEPTH)?;
                drain_seq(&mut seq, child)?;
                Ok(CollectionStatus::NotObject)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(CollectionStatus::NotObject)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
            }
        }
        deserializer.deserialize_any(V {
            max_shapes: self.max_shapes,
            on_feature: self.on_feature,
            _marker: PhantomData,
        })
    }
}

/// Stream a GeoJSON `FeatureCollection` from `payload`, preserving exact error messages
/// (`"{prefix} is not UTF-8: ..."`, `"{prefix} is not valid JSON: ..."`,
/// `"{prefix} is not a GeoJSON object"`, `"{prefix} has no feature list"`) and returning
/// the raw length of the final `"features"` array.
pub(crate) fn stream_feature_collection<P, F>(
    payload: &[u8],
    prefix: &str,
    max_shapes: Option<usize>,
    mut on_feature: F,
) -> Result<usize, String>
where
    P: for<'de> FeatureProperties<'de>,
    F: for<'g, 'de> FnMut(
        Option<P>,
        &mut FeatureGeometry<'g, 'de>,
    ) -> Result<(), serde_json::Error>,
{
    let text =
        std::str::from_utf8(payload).map_err(|error| format!("{prefix} is not UTF-8: {error}"))?;
    let mut de = serde_json::Deserializer::from_str(text);
    let status = CollectionSeed::<P, F> {
        max_shapes,
        on_feature: &mut on_feature,
        _marker: PhantomData,
    }
    .deserialize(&mut de)
    .and_then(|res| {
        de.end()?;
        Ok(res)
    })
    .map_err(|stream_err| {
        let error = validate_document_str(text).err().unwrap_or(stream_err);
        format!("{prefix} is not valid JSON: {error}")
    })?;

    match status {
        CollectionStatus::NotObject => Err(format!("{prefix} is not a GeoJSON object")),
        CollectionStatus::MissingFeatures => Err(format!("{prefix} has no feature list")),
        CollectionStatus::Features { total_count } => Ok(total_count),
    }
}
