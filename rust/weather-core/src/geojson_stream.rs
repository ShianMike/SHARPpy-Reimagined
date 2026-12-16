//! Streaming, bounded GeoJSON `FeatureCollection` and Polygon/MultiPolygon decoders.
//!
//! Avoids materializing a full `serde_json::Value` DOM for multi-megabyte SPC and WPC
//! GeoJSON payloads while preserving exact UTF-8, JSON syntax, top-level schema, ring
//! deduplication, coordinate bounds, and per-ring / per-shape safety caps.

use serde::de::{
    self, Deserialize, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use std::fmt;

pub(crate) const MAX_RINGS_PER_SHAPE: usize = 512;
pub(crate) const MAX_POINTS_PER_RING: usize = 100_000;
pub(crate) const MIN_RING_POINTS: usize = 3;
const MAX_POLYGONS_PER_MULTIPOLYGON: usize = 4_096;

#[inline]
fn valid_coord(lon: f64, lat: f64) -> bool {
    lon.is_finite()
        && lat.is_finite()
        && (-180.0..=180.0).contains(&lon)
        && (-90.0..=90.0).contains(&lat)
}

#[inline]
fn push_dedup_coord(points: &mut Vec<[f64; 2]>, lon: f64, lat: f64) {
    if valid_coord(lon, lat) && points.last() != Some(&[lon, lat]) {
        points.push([lon, lat]);
    }
}

#[inline]
fn finalize_ring(mut points: Vec<[f64; 2]>) -> Option<Vec<[f64; 2]>> {
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    (points.len() >= MIN_RING_POINTS).then_some(points)
}

/// Lenient scalar number parser matching `serde_json::Value::as_f64()`.
struct MaybeF64(Option<f64>);

impl<'de> Deserialize<'de> for MaybeF64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = MaybeF64;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(MaybeF64(Some(v)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(MaybeF64(Some(v as f64)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(MaybeF64(Some(v as f64)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(MaybeF64(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(MaybeF64(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MaybeF64(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MaybeF64(None))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(MaybeF64(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(MaybeF64(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// Lenient string extractor matching `serde_json::Value::as_str()`.
pub(crate) struct MaybeString(pub Option<String>);

impl<'de> Deserialize<'de> for MaybeString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = MaybeString;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(MaybeString(Some(v.to_owned())))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(MaybeString(Some(v)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(MaybeString(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(MaybeString(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(MaybeString(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(MaybeString(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MaybeString(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MaybeString(None))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(MaybeString(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(MaybeString(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// Lenient SPC `LABEL` extractor matching `Value::Null => None`, `Value::String(s) => s.trim()`,
/// `other => other.to_string().trim()`.
pub(crate) struct SpcLabelValue(pub Option<String>);

impl<'de> Deserialize<'de> for SpcLabelValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = SpcLabelValue;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(Some(v.trim().to_owned())))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                let trimmed = v.trim();
                if trimmed.len() == v.len() {
                    Ok(SpcLabelValue(Some(v)))
                } else {
                    Ok(SpcLabelValue(Some(trimmed.to_owned())))
                }
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(Some(v.to_string())))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(Some(v.to_string())))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(Some(v.to_string())))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(Some(v.to_string())))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(SpcLabelValue(None))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let v = serde_json::Value::deserialize(de::value::SeqAccessDeserializer::new(
                    &mut seq,
                ))?;
                Ok(SpcLabelValue(Some(v.to_string())))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let v = serde_json::Value::deserialize(de::value::MapAccessDeserializer::new(
                    &mut map,
                ))?;
                Ok(SpcLabelValue(Some(v.to_string())))
            }
        }
        deserializer.deserialize_any(V)
    }
}

pub(crate) struct MaybeI64NoBool(pub Option<i64>);

impl<'de> Deserialize<'de> for MaybeI64NoBool {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = MaybeI64NoBool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(Some(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(i64::try_from(v).ok()))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(None))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MaybeI64NoBool(None))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(MaybeI64NoBool(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(MaybeI64NoBool(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

pub(crate) enum IntOrText {
    Int(i64),
    Text(String),
    Other,
}

impl<'de> Deserialize<'de> for IntOrText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = IntOrText;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(IntOrText::Int(v))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(v).map_or(IntOrText::Other, IntOrText::Int))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(IntOrText::Text(v.to_owned()))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(IntOrText::Text(v))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(IntOrText::Other)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(IntOrText::Other)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(IntOrText::Other)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(IntOrText::Other)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(IntOrText::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(IntOrText::Other)
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// One element inside a GeoJSON ring: must be a JSON array (otherwise the whole ring is invalid,
/// matching `let pair = item.as_array()?;` in `parse_ring`).
enum RingCoordItem {
    NotArray,
    Pair(Option<[f64; 2]>),
}

impl<'de> Deserialize<'de> for RingCoordItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = RingCoordItem;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("coordinate array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let Some(MaybeF64(lon_opt)) = seq.next_element::<MaybeF64>()? else {
                    return Ok(RingCoordItem::Pair(None));
                };
                let Some(MaybeF64(lat_opt)) = seq.next_element::<MaybeF64>()? else {
                    return Ok(RingCoordItem::Pair(None));
                };
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(RingCoordItem::Pair(
                    lon_opt.zip(lat_opt).map(|(x, y)| [x, y]),
                ))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RingCoordItem::NotArray)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(RingCoordItem::NotArray)
            }
        }
        deserializer.deserialize_any(V)
    }
}

fn read_ring_from_seq<'de, A: SeqAccess<'de>>(
    mut seq: A,
    mut points: Vec<[f64; 2]>,
    mut raw_count: usize,
) -> Result<Option<Vec<[f64; 2]>>, A::Error> {
    let mut invalid = raw_count > MAX_POINTS_PER_RING;
    while let Some(item) = seq.next_element::<RingCoordItem>()? {
        raw_count += 1;
        if invalid || raw_count > MAX_POINTS_PER_RING {
            invalid = true;
            points.clear();
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            break;
        }
        match item {
            RingCoordItem::NotArray => {
                invalid = true;
                points.clear();
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                break;
            }
            RingCoordItem::Pair(Some([lon, lat])) => push_dedup_coord(&mut points, lon, lat),
            RingCoordItem::Pair(None) => {}
        }
    }
    if invalid {
        Ok(None)
    } else {
        Ok(finalize_ring(points))
    }
}

struct StreamedRing(Option<Vec<[f64; 2]>>);

impl<'de> Deserialize<'de> for StreamedRing {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StreamedRing;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON ring")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                let cap = seq.size_hint().unwrap_or(0).min(1024);
                Ok(StreamedRing(read_ring_from_seq(
                    seq,
                    Vec::with_capacity(cap),
                    0,
                )?))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedRing(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(StreamedRing(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct StreamedPolygon(Option<Vec<Vec<[f64; 2]>>>);

impl<'de> Deserialize<'de> for StreamedPolygon {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StreamedPolygon;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON polygon rings")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut rings = Vec::new();
                let mut count = 0usize;
                while count < MAX_RINGS_PER_SHAPE {
                    let Some(StreamedRing(ring_opt)) = seq.next_element::<StreamedRing>()? else {
                        return Ok(StreamedPolygon(Some(rings)));
                    };
                    count += 1;
                    if let Some(ring) = ring_opt {
                        rings.push(ring);
                    }
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(StreamedPolygon(Some(rings)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedPolygon(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(StreamedPolygon(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct StreamedMultiPolygon(Vec<Vec<Vec<[f64; 2]>>>);

impl<'de> Deserialize<'de> for StreamedMultiPolygon {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StreamedMultiPolygon;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON multipolygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut groups = Vec::new();
                let mut count = 0usize;
                while count < MAX_POLYGONS_PER_MULTIPOLYGON {
                    let Some(StreamedPolygon(poly_opt)) = seq.next_element::<StreamedPolygon>()?
                    else {
                        return Ok(StreamedMultiPolygon(groups));
                    };
                    count += 1;
                    if let Some(rings) = poly_opt {
                        if !rings.is_empty() {
                            groups.push(rings);
                        }
                    }
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(StreamedMultiPolygon(groups))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedMultiPolygon(Vec::new()))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(StreamedMultiPolygon(Vec::new()))
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// Handles the rare key-inverted case `{"coordinates": ..., "type": "Polygon"|"MultiPolygon"}`
/// strictly via bounded streaming without allocating a `serde_json::Value` DOM.
enum FirstInner {
    EmptyArray,
    Pair(Option<[f64; 2]>),
    Ring(Option<Vec<[f64; 2]>>),
    NotArray,
}

impl<'de> Deserialize<'de> for FirstInner {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = FirstInner;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("inner ring or coordinate array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                // Peek first item of `first`: scalar/non-array => `first` is `[lon, lat]`;
                // array => `first` is a ring `[[lon, lat], ...]`.
                enum Head {
                    Scalar(Option<f64>),
                    SubPair(Option<[f64; 2]>),
                }
                impl<'de> Deserialize<'de> for Head {
                    fn deserialize<D2: Deserializer<'de>>(d: D2) -> Result<Self, D2::Error> {
                        struct HV;
                        impl<'de> Visitor<'de> for HV {
                            type Value = Head;
                            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                                f.write_str("coordinate or pair")
                            }
                            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(Some(v)))
                            }
                            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(Some(v as f64)))
                            }
                            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(Some(v as f64)))
                            }
                            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(None))
                            }
                            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(None))
                            }
                            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(None))
                            }
                            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                                Ok(Head::Scalar(None))
                            }
                            fn visit_map<A2: MapAccess<'de>>(
                                self,
                                mut m: A2,
                            ) -> Result<Self::Value, A2::Error> {
                                while m.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                                Ok(Head::Scalar(None))
                            }
                            fn visit_seq<A2: SeqAccess<'de>>(
                                self,
                                mut s: A2,
                            ) -> Result<Self::Value, A2::Error> {
                                let Some(MaybeF64(lon)) = s.next_element::<MaybeF64>()? else {
                                    return Ok(Head::SubPair(None));
                                };
                                let Some(MaybeF64(lat)) = s.next_element::<MaybeF64>()? else {
                                    return Ok(Head::SubPair(None));
                                };
                                while s.next_element::<IgnoredAny>()?.is_some() {}
                                Ok(Head::SubPair(lon.zip(lat).map(|(x, y)| [x, y])))
                            }
                        }
                        d.deserialize_any(HV)
                    }
                }

                let Some(head) = seq.next_element::<Head>()? else {
                    return Ok(FirstInner::EmptyArray);
                };
                match head {
                    Head::Scalar(lon_opt) => {
                        let Some(MaybeF64(lat_opt)) = seq.next_element::<MaybeF64>()? else {
                            return Ok(FirstInner::Pair(None));
                        };
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(FirstInner::Pair(lon_opt.zip(lat_opt).map(|(x, y)| [x, y])))
                    }
                    Head::SubPair(first_pair) => {
                        let mut points = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1024));
                        if let Some([lon, lat]) = first_pair {
                            push_dedup_coord(&mut points, lon, lat);
                        }
                        Ok(FirstInner::Ring(read_ring_from_seq(seq, points, 1)?))
                    }
                }
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(FirstInner::NotArray)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(FirstInner::NotArray)
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum DeferredElem {
    Empty,
    InvalidElem,
    AsRing(Option<Vec<[f64; 2]>>),
    AsPolygon(Vec<Vec<[f64; 2]>>),
}

impl<'de> Deserialize<'de> for DeferredElem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = DeferredElem;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("ring or polygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut empty_prefix = 0usize;
                loop {
                    let Some(first) = seq.next_element::<FirstInner>()? else {
                        return Ok(DeferredElem::Empty);
                    };
                    match first {
                        FirstInner::EmptyArray => {
                            empty_prefix += 1;
                            if empty_prefix > MAX_POINTS_PER_RING {
                                while seq.next_element::<IgnoredAny>()?.is_some() {}
                                return Ok(DeferredElem::InvalidElem);
                            }
                        }
                        FirstInner::NotArray => {
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                            return Ok(DeferredElem::InvalidElem);
                        }
                        FirstInner::Pair(pair_opt) => {
                            let mut points =
                                Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1024));
                            if let Some([lon, lat]) = pair_opt {
                                push_dedup_coord(&mut points, lon, lat);
                            }
                            let ring = read_ring_from_seq(seq, points, empty_prefix + 1)?;
                            return Ok(DeferredElem::AsRing(ring));
                        }
                        FirstInner::Ring(first_ring) => {
                            let mut rings = Vec::new();
                            let mut count = empty_prefix + 1;
                            if count <= MAX_RINGS_PER_SHAPE {
                                if let Some(r) = first_ring {
                                    rings.push(r);
                                }
                            }
                            while count < MAX_RINGS_PER_SHAPE {
                                let Some(StreamedRing(r_opt)) =
                                    seq.next_element::<StreamedRing>()?
                                else {
                                    return Ok(DeferredElem::AsPolygon(rings));
                                };
                                count += 1;
                                if let Some(r) = r_opt {
                                    rings.push(r);
                                }
                            }
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                            return Ok(DeferredElem::AsPolygon(rings));
                        }
                    }
                }
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(DeferredElem::InvalidElem)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(DeferredElem::InvalidElem)
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct DeferredCoords(Option<Vec<DeferredElem>>);

impl DeferredCoords {
    fn resolve(self, kind: &str) -> Vec<Vec<Vec<[f64; 2]>>> {
        let Some(items) = self.0 else {
            return Vec::new();
        };
        match kind {
            "Polygon" => {
                let mut rings = Vec::new();
                for item in items.into_iter().take(MAX_RINGS_PER_SHAPE) {
                    if let DeferredElem::AsRing(Some(ring)) = item {
                        rings.push(ring);
                    }
                }
                if rings.is_empty() {
                    Vec::new()
                } else {
                    vec![rings]
                }
            }
            "MultiPolygon" => {
                let mut groups = Vec::new();
                for item in items.into_iter().take(MAX_POLYGONS_PER_MULTIPOLYGON) {
                    if let DeferredElem::AsPolygon(rings) = item {
                        if !rings.is_empty() {
                            groups.push(rings);
                        }
                    }
                }
                groups
            }
            _ => Vec::new(),
        }
    }
}

impl<'de> Deserialize<'de> for DeferredCoords {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = DeferredCoords;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("coordinates array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let limit = MAX_RINGS_PER_SHAPE.max(MAX_POLYGONS_PER_MULTIPOLYGON);
                let mut items = Vec::new();
                while items.len() < limit {
                    let Some(elem) = seq.next_element::<DeferredElem>()? else {
                        return Ok(DeferredCoords(Some(items)));
                    };
                    items.push(elem);
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(DeferredCoords(Some(items)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(DeferredCoords(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(DeferredCoords(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// Streamed GeoJSON geometry yielding `Vec<Vec<Vec<[f64; 2]>>>` equivalent to `rings_from_geometry`.
pub(crate) struct StreamedGeometry(pub Vec<Vec<Vec<[f64; 2]>>>);

impl<'de> Deserialize<'de> for StreamedGeometry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StreamedGeometry;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON geometry")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut kind: Option<String> = None;
                let mut direct: Option<Vec<Vec<Vec<[f64; 2]>>>> = None;
                let mut deferred: Option<DeferredCoords> = None;
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" => {
                            let MaybeString(k) = map.next_value::<MaybeString>()?;
                            kind = k;
                        }
                        "coordinates" => match kind.as_deref() {
                            Some("Polygon") => {
                                let StreamedPolygon(rings_opt) =
                                    map.next_value::<StreamedPolygon>()?;
                                direct = Some(match rings_opt {
                                    Some(rings) if !rings.is_empty() => vec![rings],
                                    _ => Vec::new(),
                                });
                            }
                            Some("MultiPolygon") => {
                                let StreamedMultiPolygon(groups) =
                                    map.next_value::<StreamedMultiPolygon>()?;
                                direct = Some(groups);
                            }
                            Some(_) => {
                                map.next_value::<IgnoredAny>()?;
                                direct = Some(Vec::new());
                            }
                            None => {
                                deferred = Some(map.next_value::<DeferredCoords>()?);
                            }
                        },
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let groups = if let Some(groups) = direct {
                    groups
                } else if let (Some(def), Some(k)) = (deferred, kind.as_deref()) {
                    def.resolve(k)
                } else {
                    Vec::new()
                };
                Ok(StreamedGeometry(groups))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StreamedGeometry(Vec::new()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(StreamedGeometry(Vec::new()))
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// Trait implemented by per-product lightweight property extractors (`SpcProps`, `WpcEroProps`, `WssiProps`).
pub(crate) trait FeatureProperties<'de>: Default + Deserialize<'de> {
    /// Return `false` if this feature's properties disqualify it so a trailing `"geometry"`
    /// field can be skipped with zero allocations via `IgnoredAny`.
    fn wants_geometry(&self) -> bool {
        true
    }
}

/// One streamed GeoJSON `Feature` (non-object elements in `"features"` become `None`).
pub(crate) struct StreamedFeature<P> {
    pub properties: Option<P>,
    pub geometry: Vec<Vec<Vec<[f64; 2]>>>,
}

struct FeatureSeed<P> {
    active: bool,
    _marker: std::marker::PhantomData<P>,
}

impl<'de, P: FeatureProperties<'de>> DeserializeSeed<'de> for FeatureSeed<P> {
    type Value = Option<StreamedFeature<P>>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        if !self.active {
            IgnoredAny::deserialize(deserializer)?;
            return Ok(None);
        }
        struct V<P>(std::marker::PhantomData<P>);
        impl<'de, P: FeatureProperties<'de>> Visitor<'de> for V<P> {
            type Value = Option<StreamedFeature<P>>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON Feature")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut properties: Option<P> = None;
                let mut skip_geometry = false;
                let mut geometry: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    match key.as_ref() {
                        "properties" => {
                            let parsed = map.next_value::<OptObject<P>>()?.0;
                            skip_geometry = !parsed.as_ref().is_some_and(P::wants_geometry);
                            properties = parsed;
                        }
                        "geometry" => {
                            if skip_geometry {
                                map.next_value::<IgnoredAny>()?;
                            } else {
                                geometry = map.next_value::<StreamedGeometry>()?.0;
                            }
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(Some(StreamedFeature {
                    properties,
                    geometry,
                }))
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(None)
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
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(None)
            }
        }
        deserializer.deserialize_any(V(std::marker::PhantomData))
    }
}

/// Accepts an object `P`, or consumes any non-object (`null`, array, primitive) and yields `None`.
struct OptObject<P>(Option<P>);

impl<'de, P: Default + Deserialize<'de>> Deserialize<'de> for OptObject<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V<P>(std::marker::PhantomData<P>);
        impl<'de, P: Default + Deserialize<'de>> Visitor<'de> for V<P> {
            type Value = OptObject<P>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional properties object")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                P::deserialize(de::value::MapAccessDeserializer::new(map))
                    .map(|p| OptObject(Some(p)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptObject(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptObject(None))
            }
        }
        deserializer.deserialize_any(V(std::marker::PhantomData))
    }
}

enum CollectionStatus {
    NotObject,
    MissingFeatures,
    Features { total_count: usize },
}

struct FeaturesSeqSeed<'a, P, F> {
    max_shapes: Option<usize>,
    on_feature: &'a mut F,
    _marker: std::marker::PhantomData<P>,
}

impl<'de, P, F> DeserializeSeed<'de> for FeaturesSeqSeed<'_, P, F>
where
    P: FeatureProperties<'de>,
    F: FnMut(StreamedFeature<P>) -> bool,
{
    type Value = Option<usize>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, P, F> {
            max_shapes: Option<usize>,
            on_feature: &'a mut F,
            _marker: std::marker::PhantomData<P>,
        }
        impl<'de, P, F> Visitor<'de> for V<'_, P, F>
        where
            P: FeatureProperties<'de>,
            F: FnMut(StreamedFeature<P>) -> bool,
        {
            type Value = Option<usize>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("features array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut raw_index = 0usize;
                let mut keep_going = true;
                loop {
                    let within_cap = self.max_shapes.is_none_or(|cap| raw_index < cap);
                    let active = keep_going && within_cap;
                    let Some(feat_opt) = seq.next_element_seed(FeatureSeed::<P> {
                        active,
                        _marker: std::marker::PhantomData,
                    })?
                    else {
                        break;
                    };
                    raw_index += 1;
                    if let Some(feat) = feat_opt {
                        keep_going = (self.on_feature)(feat);
                    }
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(None)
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
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(None)
            }
        }
        deserializer.deserialize_any(V {
            max_shapes: self.max_shapes,
            on_feature: self.on_feature,
            _marker: std::marker::PhantomData,
        })
    }
}

struct CollectionSeed<'a, P, F> {
    max_shapes: Option<usize>,
    on_feature: &'a mut F,
    _marker: std::marker::PhantomData<P>,
}

impl<'de, P, F> DeserializeSeed<'de> for CollectionSeed<'_, P, F>
where
    P: FeatureProperties<'de>,
    F: FnMut(StreamedFeature<P>) -> bool,
{
    type Value = CollectionStatus;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, P, F> {
            max_shapes: Option<usize>,
            on_feature: &'a mut F,
            _marker: std::marker::PhantomData<P>,
        }
        impl<'de, P, F> Visitor<'de> for V<'_, P, F>
        where
            P: FeatureProperties<'de>,
            F: FnMut(StreamedFeature<P>) -> bool,
        {
            type Value = CollectionStatus;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON FeatureCollection")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut features_count: Option<usize> = None;
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    if key.as_ref() == "features" && features_count.is_none() {
                        features_count = map.next_value_seed(FeaturesSeqSeed::<P, F> {
                            max_shapes: self.max_shapes,
                            on_feature: self.on_feature,
                            _marker: std::marker::PhantomData,
                        })?;
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(match features_count {
                    Some(total_count) => CollectionStatus::Features { total_count },
                    None => CollectionStatus::MissingFeatures,
                })
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CollectionStatus::NotObject)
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
            _marker: std::marker::PhantomData,
        })
    }
}

/// Stream a GeoJSON `FeatureCollection` from `payload`, preserving exact error messages
/// (`"{prefix} is not UTF-8: ..."`, `"{prefix} is not valid JSON: ..."`,
/// `"{prefix} is not a GeoJSON object"`, `"{prefix} has no feature list"`) and returning
/// the raw length of the `"features"` array.
pub(crate) fn stream_feature_collection<P, F>(
    payload: &[u8],
    prefix: &str,
    max_shapes: Option<usize>,
    mut on_feature: F,
) -> Result<usize, String>
where
    P: for<'de> FeatureProperties<'de>,
    F: FnMut(StreamedFeature<P>) -> bool,
{
    let text =
        std::str::from_utf8(payload).map_err(|error| format!("{prefix} is not UTF-8: {error}"))?;
    let mut de = serde_json::Deserializer::from_str(text);
    let status = CollectionSeed::<P, F> {
        max_shapes,
        on_feature: &mut on_feature,
        _marker: std::marker::PhantomData,
    }
    .deserialize(&mut de)
    .and_then(|res| {
        de.end()?;
        Ok(res)
    })
    .map_err(|error| format!("{prefix} is not valid JSON: {error}"))?;

    match status {
        CollectionStatus::NotObject => Err(format!("{prefix} is not a GeoJSON object")),
        CollectionStatus::MissingFeatures => Err(format!("{prefix} has no feature list")),
        CollectionStatus::Features { total_count } => Ok(total_count),
    }
}

#[cfg(test)]
mod tests {
    use crate::spc_outlook::parse_outlook;
    use crate::wpc_outlook::parse_wpc_geojson;
    use crate::wpc_winter_outlook::parse_wssi_geojson;
    use serde_json::json;

    #[test]
    fn streaming_decoders_preserve_inverted_keys_3d_coords_and_skipped_feature_timestamps() {
        // Feature 0: DN=0 (geometry skipped via `wants_geometry() == false`), yet supplies VALID/EXPIRE/ISSUE!
        // Feature 1: `"geometry"` precedes `"properties"`, `"coordinates"` precedes `"type"`,
        //            numeric `LABEL: 0.15`, 3D `[lon, lat, elev]` coordinates, and consecutive duplicates.
        let raw = br#"{
            "type": "FeatureCollection",
            "features": [
                {
                    "properties": {
                        "DN": 0,
                        "VALID": "202605141200",
                        "EXPIRE": "202605151200",
                        "ISSUE": "202605141130"
                    },
                    "geometry": {
                        "type": "Polygon",
                        "coordinates": [[[-98.0, 35.0], [-95.0, 35.0], [-95.0, 37.0], [-98.0, 35.0]]]
                    }
                },
                null,
                {
                    "geometry": {
                        "coordinates": [[[
                            [-99.0, 34.0, 150.0],
                            [-99.0, 34.0, 200.0],
                            [-94.0, 34.0, 150.0],
                            [-94.0, 38.0],
                            [-99.0, 38.0],
                            [-99.0, 34.0]
                        ]]],
                        "type": "MultiPolygon"
                    },
                    "properties": {
                        "DN": 15,
                        "LABEL": 0.15
                    }
                }
            ]
        }"#;
        let layer = parse_outlook(raw, "https://example.com/spc", 1, "Day 1", "torn").unwrap();
        assert_eq!(layer.valid_from.as_deref(), Some("2026-05-14T12:00:00Z"));
        assert_eq!(layer.valid_to.as_deref(), Some("2026-05-15T12:00:00Z"));
        assert_eq!(layer.issued.as_deref(), Some("2026-05-14T11:30:00Z"));
        assert_eq!(layer.areas.len(), 1);
        assert_eq!(layer.areas[0].label, "15%");
        assert_eq!(layer.areas[0].rings.len(), 1);
        assert_eq!(layer.areas[0].rings[0].len(), 4);
    }

    #[test]
    fn streaming_decoders_preserve_exact_top_level_and_ring_bound_errors() {
        assert!(parse_outlook(&[0xff, 0xfe], "u", 1, "d", "cat")
            .unwrap_err()
            .starts_with("outlook payload is not UTF-8:"));
        assert!(parse_outlook(b"[1, 2", "u", 1, "d", "cat")
            .unwrap_err()
            .starts_with("outlook payload is not valid JSON:"));
        assert_eq!(
            parse_outlook(b"[1, 2]", "u", 1, "d", "cat").unwrap_err(),
            "outlook payload is not a GeoJSON object"
        );
        assert_eq!(
            parse_wpc_geojson(br#"{"features":null}"#, 1, "u").unwrap_err(),
            "WPC outlook payload has no feature list"
        );
        assert_eq!(
            parse_wssi_geojson(br#"{"type":"FeatureCollection"}"#, 1, "Overall impact")
                .unwrap_err(),
            "WPC WSSI payload has no feature list"
        );

        // Ring exceeding MAX_POINTS_PER_RING (100,001 points) is cleanly dropped without failing the layer.
        let big_ring: Vec<[f64; 2]> = (0..100_001)
            .map(|i| [-100.0 + (i % 50) as f64 * 0.1, 35.0 + (i % 30) as f64 * 0.1])
            .collect();
        let small_ring = vec![
            [-98.0, 35.0],
            [-95.0, 35.0],
            [-95.0, 37.0],
            [-98.0, 37.0],
            [-98.0, 35.0],
        ];
        let payload = json!({
            "type": "FeatureCollection",
            "features": [{
                "properties": {
                    "DN": 3, "LABEL": "MRGL",
                    "VALID": "202605141200", "EXPIRE": "202605151200", "ISSUE": "202605141130"
                },
                "geometry": {
                    "coordinates": [big_ring, small_ring],
                    "type": "Polygon"
                }
            }]
        })
        .to_string();
        let layer = parse_outlook(payload.as_bytes(), "u", 1, "Day 1", "cat").unwrap();
        assert_eq!(layer.areas.len(), 1);
        assert_eq!(layer.areas[0].rings.len(), 1);
        assert_eq!(layer.areas[0].rings[0].len(), 4);
    }
}
