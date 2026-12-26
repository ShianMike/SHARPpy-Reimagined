//! Strictly bounded GeoJSON Polygon and MultiPolygon decoder for NWS alerts.
//!
//! Resolves `"type"` and `"coordinates"` with `Value`-map last-member-wins semantics via
//! `&'de RawValue`, accepts RFC 7946 extra members such as `"bbox"`, and validates all
//! skipped or overwritten JSON values via `ValidatedSkipSeed`.

use super::{StrField, StrFieldSeed};
use crate::geojson_stream::skip::{
    deserialize_raw_seed, drain_map, drain_seq, enter_depth, validate_raw_value, ValidatedSkipSeed,
};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

pub(super) type Ring = Vec<[f64; 2]>;
pub(super) type Polygon = Vec<Ring>;
pub(super) type Polygons = Vec<Polygon>;

// A nationwide watch/warning snapshot can exceed 250k vertices in the zone
// layer alone. Preserve the provider's boundaries within a bounded budget.
pub const MAX_ALERT_POINTS: usize = 400_000;

pub(in crate::alerts) enum BoundedGeomOutcome {
    Valid(Polygons),
    Invalid,
}

#[derive(Clone, Copy)]
struct StrictNumSeed(u8);

impl<'de> DeserializeSeed<'de> for StrictNumSeed {
    type Value = Option<f64>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<f64>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("number")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(Some(v))
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(Some(v as f64))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(Some(v as f64))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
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

enum StrictPair {
    Ok([f64; 2]),
    Invalid,
}

#[derive(Clone, Copy)]
struct StrictPairSeed(u8);

impl<'de> DeserializeSeed<'de> for StrictPairSeed {
    type Value = StrictPair;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = StrictPair;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("2-element coordinate pair")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let Some(Some(lon)) = seq.next_element_seed(StrictNumSeed(child))? else {
                    drain_seq(&mut seq, child)?;
                    return Ok(StrictPair::Invalid);
                };
                let Some(Some(lat)) = seq.next_element_seed(StrictNumSeed(child))? else {
                    drain_seq(&mut seq, child)?;
                    return Ok(StrictPair::Invalid);
                };
                if seq
                    .next_element_seed(ValidatedSkipSeed::new(child))?
                    .is_some()
                {
                    drain_seq(&mut seq, child)?;
                    return Ok(StrictPair::Invalid);
                }
                Ok(StrictPair::Ok([lon, lat]))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(StrictPair::Invalid)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(StrictPair::Invalid)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

struct AlertRingSeed {
    remaining_depth: u8,
    max_store: usize,
}

impl<'de> DeserializeSeed<'de> for AlertRingSeed {
    type Value = Option<Ring>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V {
            remaining_depth: u8,
            max_store: usize,
        }
        impl<'de> Visitor<'de> for V {
            type Value = Option<Ring>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert coordinate ring")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                let cap = seq.size_hint().unwrap_or(0).min(1024).min(self.max_store);
                let mut ring = Vec::with_capacity(cap);
                while let Some(pair_opt) = seq.next_element_seed(StrictPairSeed(child))? {
                    match pair_opt {
                        StrictPair::Ok(pt) => {
                            if ring.len() < self.max_store {
                                ring.push(pt);
                            }
                        }
                        StrictPair::Invalid => {
                            ring.clear();
                            drain_seq(&mut seq, child)?;
                            return Ok(None);
                        }
                    }
                }
                Ok(Some(ring))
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
            max_store: self.max_store,
        })
    }
}

struct AlertPolygonSeed<'a> {
    remaining_depth: u8,
    store_cap: &'a mut usize,
    halted: &'a mut bool,
}

impl<'de> DeserializeSeed<'de> for AlertPolygonSeed<'_> {
    type Value = Option<Polygon>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a> {
            remaining_depth: u8,
            store_cap: &'a mut usize,
            halted: &'a mut bool,
        }
        impl<'de> Visitor<'de> for V<'_> {
            type Value = Option<Polygon>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert polygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                let mut polygon = Vec::new();
                loop {
                    let max_store = if *self.halted { 0 } else { *self.store_cap };
                    let Some(ring_opt) = seq.next_element_seed(AlertRingSeed {
                        remaining_depth: child,
                        max_store,
                    })?
                    else {
                        break;
                    };
                    let Some(ring) = ring_opt else {
                        drain_seq(&mut seq, child)?;
                        return Ok(None);
                    };
                    if !*self.halted {
                        let is_empty = ring.is_empty();
                        *self.store_cap = self.store_cap.saturating_sub(ring.len());
                        polygon.push(ring);
                        if is_empty || *self.store_cap == 0 {
                            *self.halted = true;
                        }
                    }
                }
                Ok(Some(polygon))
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
            store_cap: self.store_cap,
            halted: self.halted,
        })
    }
}

struct AlertMultiPolygonSeed {
    remaining_depth: u8,
    max_store: usize,
}

impl<'de> DeserializeSeed<'de> for AlertMultiPolygonSeed {
    type Value = BoundedGeomOutcome;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V {
            remaining_depth: u8,
            max_store: usize,
        }
        impl<'de> Visitor<'de> for V {
            type Value = BoundedGeomOutcome;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert multipolygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                let mut polygons = Vec::new();
                let mut cap = self.max_store;
                let mut halted = false;
                loop {
                    let was_halted = halted;
                    let Some(poly_opt) = seq.next_element_seed(AlertPolygonSeed {
                        remaining_depth: child,
                        store_cap: &mut cap,
                        halted: &mut halted,
                    })?
                    else {
                        break;
                    };
                    let Some(poly) = poly_opt else {
                        drain_seq(&mut seq, child)?;
                        return Ok(BoundedGeomOutcome::Invalid);
                    };
                    if !was_halted {
                        if poly.is_empty() {
                            halted = true;
                        }
                        polygons.push(poly);
                    }
                }
                Ok(BoundedGeomOutcome::Valid(polygons))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(BoundedGeomOutcome::Invalid)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                drain_map(&mut map, child)?;
                Ok(BoundedGeomOutcome::Invalid)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            max_store: self.max_store,
        })
    }
}

pub(in crate::alerts) struct AlertGeometrySeed {
    pub remaining_depth: u8,
    pub max_store: usize,
}

impl<'de> DeserializeSeed<'de> for AlertGeometrySeed {
    type Value = BoundedGeomOutcome;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V {
            remaining_depth: u8,
            max_store: usize,
        }
        impl<'de> Visitor<'de> for V {
            type Value = BoundedGeomOutcome;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON Polygon or MultiPolygon")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                let mut kind: Option<StrField> = None;
                let mut coords_raw: Option<&'de RawValue> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" => {
                            kind = Some(map.next_value_seed(StrFieldSeed(child))?);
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
                    return Ok(BoundedGeomOutcome::Invalid);
                };
                match kind.as_ref().and_then(StrField::as_str) {
                    Some("Polygon") => {
                        let mut cap = self.max_store;
                        let mut halted = false;
                        let poly = deserialize_raw_seed(
                            raw,
                            AlertPolygonSeed {
                                remaining_depth: child,
                                store_cap: &mut cap,
                                halted: &mut halted,
                            },
                        )?;
                        Ok(match poly {
                            Some(out) => BoundedGeomOutcome::Valid(vec![out]),
                            None => BoundedGeomOutcome::Invalid,
                        })
                    }
                    Some("MultiPolygon") => deserialize_raw_seed(
                        raw,
                        AlertMultiPolygonSeed {
                            remaining_depth: child,
                            max_store: self.max_store,
                        },
                    ),
                    _ => {
                        validate_raw_value(raw, child)?;
                        Ok(BoundedGeomOutcome::Invalid)
                    }
                }
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(BoundedGeomOutcome::Invalid)
                } else {
                    Err(E::custom("number out of range"))
                }
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.remaining_depth)?;
                drain_seq(&mut seq, child)?;
                Ok(BoundedGeomOutcome::Invalid)
            }
        }
        deserializer.deserialize_any(V {
            remaining_depth: self.remaining_depth,
            max_store: self.max_store,
        })
    }
}
