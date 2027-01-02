use super::{contains_ignore_ascii_case, StationRecord};
use serde::de::{Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use serde_json::Number;
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;

fn clean_name_str(text: &str) -> String {
    if contains_ignore_ascii_case(text, b"dtype:") || contains_ignore_ascii_case(text, b"stationid")
    {
        return String::new();
    }
    let mut iter = text.split_whitespace();
    let Some(first) = iter.next() else {
        return String::new();
    };
    let mut collapsed = String::with_capacity(text.len());
    collapsed.push_str(first);
    for word in iter {
        collapsed.push(' ');
        collapsed.push_str(word);
    }
    collapsed
}

struct ValidatedJsonSkip;

impl<'de> Deserialize<'de> for ValidatedJsonSkip {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = ValidatedJsonSkip;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any valid JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(ValidatedJsonSkip)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(ValidatedJsonSkip)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(ValidatedJsonSkip)
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum IdField {
    Present(String),
    Other,
}

impl<'de> Deserialize<'de> for IdField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = IdField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(IdField::Other)
            }
            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(IdField::Present(Number::from(v).to_string()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(IdField::Present(Number::from(v).to_string()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(match Number::from_f64(v) {
                    Some(n) => IdField::Present(n.to_string()),
                    None => IdField::Other,
                })
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(IdField::Present(v.trim().to_owned()))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(IdField::Other)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(IdField::Other)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(IdField::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(IdField::Other)
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct FloatField(f64);

impl<'de> Deserialize<'de> for FloatField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = FloatField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(FloatField(f64::NAN))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(FloatField(v as f64))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(FloatField(v as f64))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(FloatField(v))
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(FloatField(v.trim().parse::<f64>().unwrap_or(f64::NAN)))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(FloatField(f64::NAN))
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(FloatField(f64::NAN))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(FloatField(f64::NAN))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(FloatField(f64::NAN))
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum TextOrOther {
    Text(String),
    Other,
}

impl<'de> Deserialize<'de> for TextOrOther {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = TextOrOther;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(TextOrOther::Other)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(TextOrOther::Other)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(TextOrOther::Other)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(TextOrOther::Other)
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(TextOrOther::Text(v.to_owned()))
            }
            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(TextOrOther::Text(v))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(TextOrOther::Other)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(TextOrOther::Other)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(TextOrOther::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(TextOrOther::Other)
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct CleanNameField(String);

impl<'de> Deserialize<'de> for CleanNameField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CleanNameField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CleanNameField(String::new()))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CleanNameField(String::new()))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CleanNameField(String::new()))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CleanNameField(String::new()))
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(CleanNameField(clean_name_str(v)))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(CleanNameField(String::new()))
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(CleanNameField(String::new()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(CleanNameField(String::new()))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(CleanNameField(String::new()))
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum StationElement {
    Candidate(StationRecord),
    Skip,
}

impl<'de> Deserialize<'de> for StationElement {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StationElement;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(StationElement::Skip)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(StationElement::Skip)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut stationid = None;
                let mut id = None;
                let mut lat = f64::NAN;
                let mut lon = f64::NAN;
                let mut name = String::new();
                let mut src: Option<TextOrOther> = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "stationid" => stationid = Some(map.next_value::<IdField>()?),
                        "id" => id = Some(map.next_value::<IdField>()?),
                        "lat" => lat = map.next_value::<FloatField>()?.0,
                        "lon" => lon = map.next_value::<FloatField>()?.0,
                        "name" => name = map.next_value::<CleanNameField>()?.0,
                        "src" => src = Some(map.next_value::<TextOrOther>()?),
                        _ => {
                            let _: ValidatedJsonSkip = map.next_value()?;
                        }
                    }
                }
                let sid = match stationid.or(id) {
                    Some(IdField::Present(s)) if !s.is_empty() => s,
                    _ => return Ok(StationElement::Skip),
                };
                let src = match src {
                    Some(TextOrOther::Text(s)) if !s.trim().is_empty() => s.trim().to_owned(),
                    _ => "UNKNOWN".to_owned(),
                };
                Ok(StationElement::Candidate(StationRecord {
                    id: sid,
                    name,
                    lat,
                    lon,
                    src,
                }))
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum StationsMember {
    Array(Vec<StationRecord>),
    NonArray,
}

impl<'de> Deserialize<'de> for StationsMember {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StationsMember;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(StationsMember::NonArray)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let cap = seq.size_hint().unwrap_or(0).min(4_096);
                let mut out = Vec::with_capacity(cap);
                let mut seen = HashSet::with_capacity(cap);
                while let Some(elem) = seq.next_element::<StationElement>()? {
                    if let StationElement::Candidate(record) = elem {
                        if seen.insert(record.id.clone()) {
                            out.push(record);
                        }
                    }
                }
                Ok(StationsMember::Array(out))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(StationsMember::NonArray)
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum UwyoRoot {
    Stations(Vec<StationRecord>, Option<String>),
    MissingOrNonArray,
}

impl<'de> Deserialize<'de> for UwyoRoot {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = UwyoRoot;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(UwyoRoot::MissingOrNonArray)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut stations = None;
                let mut datetime = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key.as_ref() == "stations" {
                        stations = Some(map.next_value::<StationsMember>()?);
                    } else if key.as_ref() == "datetime" {
                        datetime = map.next_value()?;
                    } else {
                        let _: ValidatedJsonSkip = map.next_value()?;
                    }
                }
                Ok(match stations {
                    Some(StationsMember::Array(rows)) => UwyoRoot::Stations(rows, datetime),
                    _ => UwyoRoot::MissingOrNonArray,
                })
            }
        }
        deserializer.deserialize_any(V)
    }
}

pub fn parse_station_list(raw: &[u8]) -> Result<Vec<StationRecord>, String> {
    parse_launch_list(raw, None)
}

pub(super) fn parse_launch_list(
    raw: &[u8],
    expected: Option<&str>,
) -> Result<Vec<StationRecord>, String> {
    let text = String::from_utf8_lossy(raw);
    let root: UwyoRoot = serde_json::from_str(&text)
        .map_err(|e| format!("UWyo station list was not valid JSON: {e}"))?;
    let UwyoRoot::Stations(mut out, returned) = root else {
        return Err("UWyo station list response did not contain a 'stations' array".to_owned());
    };
    if out.is_empty() {
        return Err("UWyo reported no stations for the requested time".into());
    }
    if expected.is_some() && returned.as_deref() != expected {
        return Err("UWyo station list did not match the requested UTC launch".into());
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}
