//! Non-retaining JSON validation, depth-bounded `RawValue` helpers, and lenient scalar readers.
//!
//! `serde::de::IgnoredAny` in `serde_json` uses `ignore_value()`, which skips lone UTF-16
//! surrogates (`"\uD800"`), out-of-range floats (`1e400`), and recursion depth checks.
//! `ValidatedSkipSeed` visits every token through `deserialize_any` so `serde_json` enforces
//! UTF-16 escape decoding and finite number bounds without allocating a `serde_json::Value` DOM,
//! while explicitly tracking `serde_json`'s 128-container recursion budget across `&RawValue`
//! sub-slices.

use serde::de::{self, Deserialize, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

/// Matches `serde_json::Deserializer`'s initial `remaining_depth` (`128`), which allows up to
/// 127 nested arrays/objects and fails upon entering the 128th nested container.
pub(crate) const ROOT_DEPTH: u8 = 128;

#[inline]
pub(crate) fn enter_depth<E: de::Error>(remaining_depth: u8) -> Result<u8, E> {
    let next = remaining_depth.saturating_sub(1);
    if next == 0 {
        Err(E::custom("recursion limit exceeded"))
    } else {
        Ok(next)
    }
}

/// Depth-tracking, non-retaining JSON value validator.
#[derive(Clone, Copy)]
pub(crate) struct ValidatedSkipSeed {
    pub remaining_depth: u8,
}

impl ValidatedSkipSeed {
    pub const ROOT: Self = Self {
        remaining_depth: ROOT_DEPTH,
    };

    #[inline]
    pub const fn new(remaining_depth: u8) -> Self {
        Self { remaining_depth }
    }
}

impl<'de> DeserializeSeed<'de> for ValidatedSkipSeed {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ValidatedSkipSeed {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any valid JSON value")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<(), E> {
        if v.is_finite() {
            Ok(())
        } else {
            Err(E::custom("number out of range"))
        }
    }

    fn visit_borrowed_str<E: de::Error>(self, _: &'de str) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_string<E: de::Error>(self, _: String) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let child = Self::new(enter_depth(self.remaining_depth)?);
        while seq.next_element_seed(child)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let child = Self::new(enter_depth(self.remaining_depth)?);
        while map.next_key_seed(Self::ROOT)?.is_some() {
            map.next_value_seed(child)?;
        }
        Ok(())
    }
}

#[inline]
pub(crate) fn drain_seq<'de, A: SeqAccess<'de>>(
    seq: &mut A,
    elem_depth: u8,
) -> Result<(), A::Error> {
    let seed = ValidatedSkipSeed::new(elem_depth);
    while seq.next_element_seed(seed)?.is_some() {}
    Ok(())
}

#[inline]
pub(crate) fn drain_map<'de, A: MapAccess<'de>>(
    map: &mut A,
    val_depth: u8,
) -> Result<(), A::Error> {
    let seed = ValidatedSkipSeed::new(val_depth);
    while map.next_key_seed(ValidatedSkipSeed::ROOT)?.is_some() {
        map.next_value_seed(seed)?;
    }
    Ok(())
}

/// Validates and drains any JSON value without retaining it, returning `true` iff it was a JSON
/// object (`{ ... }`). Used for skipped `"geometry"` members past the shape or point budget.
#[derive(Clone, Copy)]
pub(crate) struct IsObjectSkipSeed(pub u8);

impl<'de> DeserializeSeed<'de> for IsObjectSkipSeed {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for IsObjectSkipSeed {
    type Value = bool;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any valid JSON value")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<bool, E> {
        if v.is_finite() {
            Ok(false)
        } else {
            Err(E::custom("number out of range"))
        }
    }

    fn visit_borrowed_str<E: de::Error>(self, _: &'de str) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_string<E: de::Error>(self, _: String) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_unit<E: de::Error>(self) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_none<E: de::Error>(self) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<bool, A::Error> {
        let child = enter_depth(self.0)?;
        drain_seq(&mut seq, child)?;
        Ok(false)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        let child = enter_depth(self.0)?;
        drain_map(&mut map, child)?;
        Ok(true)
    }
}

#[inline]
pub(crate) fn validate_document_str(text: &str) -> Result<(), serde_json::Error> {
    let mut de = serde_json::Deserializer::from_str(text);
    ValidatedSkipSeed::ROOT.deserialize(&mut de)?;
    de.end()
}

#[inline]
pub(crate) fn validate_raw_str(
    raw: &RawValue,
    remaining_depth: u8,
) -> Result<(), serde_json::Error> {
    let mut de = serde_json::Deserializer::from_str(raw.get());
    ValidatedSkipSeed::new(remaining_depth).deserialize(&mut de)?;
    de.end()
}

#[inline]
pub(crate) fn validate_raw_value<E: de::Error>(
    raw: &RawValue,
    remaining_depth: u8,
) -> Result<(), E> {
    validate_raw_str(raw, remaining_depth).map_err(E::custom)
}

#[inline]
pub(crate) fn deserialize_raw_str<'de, S>(
    raw: &'de RawValue,
    seed: S,
) -> Result<S::Value, serde_json::Error>
where
    S: DeserializeSeed<'de>,
{
    let mut de = serde_json::Deserializer::from_str(raw.get());
    let out = seed.deserialize(&mut de)?;
    de.end()?;
    Ok(out)
}

#[inline]
pub(crate) fn deserialize_raw_seed<'de, S, E>(raw: &'de RawValue, seed: S) -> Result<S::Value, E>
where
    S: DeserializeSeed<'de>,
    E: de::Error,
{
    deserialize_raw_str(raw, seed).map_err(E::custom)
}

/// Lenient scalar number parser matching `serde_json::Value::as_f64()`.
#[derive(Clone, Copy)]
pub(crate) struct MaybeF64Seed(pub u8);

impl<'de> DeserializeSeed<'de> for MaybeF64Seed {
    type Value = Option<f64>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<f64>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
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
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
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

/// Lenient string extractor matching `serde_json::Value::as_str()`.
#[derive(Clone, Copy)]
pub(crate) struct MaybeStringSeed(pub u8);

impl<'de> DeserializeSeed<'de> for MaybeStringSeed {
    type Value = Option<String>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<String>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Some(v.to_owned()))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(Some(v))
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
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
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

/// Lenient integer extractor matching `if v.is_boolean() { None } else { v.as_i64() }`.
#[derive(Clone, Copy)]
pub(crate) struct MaybeI64NoBoolSeed(pub u8);

impl<'de> DeserializeSeed<'de> for MaybeI64NoBoolSeed {
    type Value = Option<i64>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = Option<i64>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(Some(v))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(v).ok())
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(None)
                } else {
                    Err(E::custom("number out of range"))
                }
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
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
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

#[derive(Default)]
pub(crate) enum IntOrText {
    Int(i64),
    Text(String),
    #[default]
    Other,
}

#[derive(Clone, Copy)]
pub(crate) struct IntOrTextSeed(pub u8);

impl<'de> DeserializeSeed<'de> for IntOrTextSeed {
    type Value = IntOrText;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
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
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(IntOrText::Other)
                } else {
                    Err(E::custom("number out of range"))
                }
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
                let child = enter_depth(self.0)?;
                drain_seq(&mut seq, child)?;
                Ok(IntOrText::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                drain_map(&mut map, child)?;
                Ok(IntOrText::Other)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

/// Lenient SPC `LABEL` extractor matching `Value`:
/// - `Value::Null => None`
/// - `Value::String(s) => Some(s.trim().to_owned())`
/// - `Value::Number(n) => Some(n.to_string())` (preserving `"0.0"` vs `"0"`)
/// - `other => Some(other.to_string().trim().to_owned())`
pub(crate) fn parse_spc_label_raw<'de, E: de::Error>(
    raw: &'de RawValue,
    remaining_depth: u8,
) -> Result<Option<String>, E> {
    validate_raw_value(raw, remaining_depth)?;
    let slice = raw.get().trim();
    match slice.as_bytes().first().copied() {
        Some(b'n') => Ok(None),
        Some(b'"') => {
            let s: Cow<'de, str> = serde_json::from_str(slice).map_err(E::custom)?;
            Ok(Some(s.trim().to_owned()))
        }
        Some(b't' | b'f') => Ok(Some(slice.to_owned())),
        Some(b'-' | b'0'..=b'9') => {
            let num =
                serde_json::Number::deserialize(&mut serde_json::Deserializer::from_str(slice))
                    .map_err(E::custom)?;
            Ok(Some(num.to_string()))
        }
        _ => {
            let val =
                crate::bridge_cache::deserialize_literal_json_str(slice).map_err(E::custom)?;
            Ok(Some(val.to_string().trim().to_owned()))
        }
    }
}
