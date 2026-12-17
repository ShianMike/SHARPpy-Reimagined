//! Bounded streaming GeoJSON Polygon and MultiPolygon ring decoder for SPC and WPC outlooks.
//!
//! Resolves `"type"` and `"coordinates"` with `serde_json::Value` last-member-wins semantics by
//! capturing `"coordinates"` as `&'de RawValue` (validating any overwritten duplicate via
//! `ValidatedSkipSeed`) and decoding after `visit_map` finishes. Streams every `MultiPolygon`
//! child polygon directly into the caller's callback without a fixed child-count cap, halting
//! vertex allocation as soon as the caller signals point-budget truncation.

use super::skip::{
    deserialize_raw_seed, drain_map, drain_seq, enter_depth, validate_raw_value, MaybeF64Seed,
    MaybeStringSeed, ValidatedSkipSeed,
};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

const MAX_RINGS_PER_SHAPE: usize = 512;
const MAX_POINTS_PER_RING: usize = 100_000;
const MIN_RING_POINTS: usize = 3;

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

/// One element inside a GeoJSON ring: must be a JSON array (otherwise the whole ring is invalid,
/// matching `let pair = item.as_array()?;` in `parse_ring`).
enum RingCoordItem {
    NotArray,
    Pair(Option<[f64; 2]>),
}

#[derive(Clone, Copy)]
struct RingCoordItemSeed(u8);

impl<'de> DeserializeSeed<'de> for RingCoordItemSeed {
    type Value = RingCoordItem;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = RingCoordItem;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("coordinate array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let Some(lon_opt) = seq.next_element_seed(MaybeF64Seed(child))? else {
                    return Ok(RingCoordItem::Pair(None));
                };
                let Some(lat_opt) = seq.next_element_seed(MaybeF64Seed(child))? else {
                    return Ok(RingCoordItem::Pair(None));
                };
                drain_seq(&mut seq, child)?;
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
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(RingCoordItem::NotArray)
                } else {
                    Err(E::custom("number out of range"))
                }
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
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(RingCoordItem::NotArray)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

#[derive(Clone, Copy)]
struct StreamedRingSeed(u8);

impl<'de> DeserializeSeed<'de> for StreamedRingSeed {
    type Value = Option<Vec<[f64; 2]>>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<Vec<[f64; 2]>>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON ring")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let cap = seq.size_hint().unwrap_or(0).min(1024);
                let mut points = Vec::with_capacity(cap);
                let mut raw_count = 0usize;
                let mut invalid = false;
                while let Some(item) = seq.next_element_seed(RingCoordItemSeed(child))? {
                    raw_count += 1;
                    if raw_count > MAX_POINTS_PER_RING {
                        invalid = true;
                        points.clear();
                        drain_seq(&mut seq, child)?;
                        break;
                    }
                    match item {
                        RingCoordItem::NotArray => {
                            invalid = true;
                            points.clear();
                            drain_seq(&mut seq, child)?;
                            break;
                        }
                        RingCoordItem::Pair(Some([lon, lat])) => {
                            push_dedup_coord(&mut points, lon, lat);
                        }
                        RingCoordItem::Pair(None) => {}
                    }
                }
                if invalid {
                    Ok(None)
                } else {
                    Ok(finalize_ring(points))
                }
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
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

#[derive(Clone, Copy)]
struct StreamedPolygonSeed(u8);

impl<'de> DeserializeSeed<'de> for StreamedPolygonSeed {
    type Value = Option<Vec<Vec<[f64; 2]>>>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<Vec<Vec<[f64; 2]>>>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON polygon rings")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let mut rings = Vec::new();
                let mut count = 0usize;
                while count < MAX_RINGS_PER_SHAPE {
                    let Some(ring_opt) = seq.next_element_seed(StreamedRingSeed(child))? else {
                        return Ok(Some(rings));
                    };
                    count += 1;
                    if let Some(ring) = ring_opt {
                        rings.push(ring);
                    }
                }
                drain_seq(&mut seq, child)?;
                Ok(Some(rings))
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
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

struct StreamedMultiPolygonSeed<'a, G> {
    remaining_depth: u8,
    truncated: &'a mut bool,
    on_polygon: &'a mut G,
}

impl<'de, G> DeserializeSeed<'de> for StreamedMultiPolygonSeed<'_, G>
where
    G: FnMut(Vec<Vec<[f64; 2]>>) -> bool,
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, G> {
            remaining_depth: u8,
            truncated: &'a mut bool,
            on_polygon: &'a mut G,
        }
        impl<'de, G> Visitor<'de> for V<'_, G>
        where
            G: FnMut(Vec<Vec<[f64; 2]>>) -> bool,
        {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON multipolygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                while !*self.truncated {
                    let Some(poly_opt) = seq.next_element_seed(StreamedPolygonSeed(child))? else {
                        return Ok(());
                    };
                    if let Some(rings) = poly_opt {
                        if !rings.is_empty() && !(self.on_polygon)(rings) {
                            *self.truncated = true;
                            break;
                        }
                    }
                }
                drain_seq(&mut seq, child)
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
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                drain_map(&mut map, child)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            truncated: self.truncated,
            on_polygon: self.on_polygon,
        })
    }
}

struct StreamedGeometrySeed<'a, G> {
    remaining_depth: u8,
    truncated: &'a mut bool,
    on_polygon: &'a mut G,
}

impl<'de, G> DeserializeSeed<'de> for StreamedGeometrySeed<'_, G>
where
    G: FnMut(Vec<Vec<[f64; 2]>>) -> bool,
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, G> {
            remaining_depth: u8,
            truncated: &'a mut bool,
            on_polygon: &'a mut G,
        }
        impl<'de, G> Visitor<'de> for V<'_, G>
        where
            G: FnMut(Vec<Vec<[f64; 2]>>) -> bool,
        {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON geometry")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                let mut kind: Option<String> = None;
                let mut coords_raw: Option<&'de RawValue> = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" => {
                            kind = map.next_value_seed(MaybeStringSeed(child))?;
                        }
                        "coordinates" => {
                            let raw = map.next_value::<&'de RawValue>()?;
                            if let Some(prev) = coords_raw.replace(raw) {
                                validate_raw_value(prev, child)?;
                            }
                        }
                        _ => {
                            map.next_value_seed(ValidatedSkipSeed::new(child))?;
                        }
                    }
                }
                let Some(raw) = coords_raw else {
                    return Ok(());
                };
                match kind.as_deref() {
                    Some("Polygon") => {
                        if let Some(rings) = deserialize_raw_seed(raw, StreamedPolygonSeed(child))?
                        {
                            if !rings.is_empty() && !(self.on_polygon)(rings) {
                                *self.truncated = true;
                            }
                        }
                        Ok(())
                    }
                    Some("MultiPolygon") => deserialize_raw_seed(
                        raw,
                        StreamedMultiPolygonSeed {
                            remaining_depth: child,
                            truncated: self.truncated,
                            on_polygon: self.on_polygon,
                        },
                    ),
                    _ => validate_raw_value(raw, child),
                }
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
            truncated: self.truncated,
            on_polygon: self.on_polygon,
        })
    }
}

pub(crate) fn stream_geometry_polygons<G>(
    raw: &RawValue,
    remaining_depth: u8,
    truncated: &mut bool,
    on_polygon: &mut G,
) -> Result<(), serde_json::Error>
where
    G: FnMut(Vec<Vec<[f64; 2]>>) -> bool,
{
    let mut de = serde_json::Deserializer::from_str(raw.get());
    StreamedGeometrySeed {
        remaining_depth,
        truncated,
        on_polygon,
    }
    .deserialize(&mut de)?;
    de.end()
}
