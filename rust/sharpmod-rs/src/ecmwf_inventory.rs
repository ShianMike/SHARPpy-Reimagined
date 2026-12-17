//! ECMWF JSON-lines addresses translated to the shared forecast field names.

use crate::igra::is_standard_ascii_lines;
use crate::parsing::{python_float_literal, python_splitlines};
use serde::de::{Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use std::borrow::Cow;
use std::fmt;

pub struct InventoryRow {
    pub index: usize,
    pub offset: u64,
    pub length: u64,
    pub variable: &'static str,
    pub level: String,
    pub forecast: String,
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
            fn visit_borrowed_str<E>(self, _: &'de str) -> Result<Self::Value, E> {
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

enum ParamField<'a> {
    Str(Cow<'a, str>),
    Container,
    OtherScalar,
}

impl<'de> Deserialize<'de> for ParamField<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = ParamField<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(ParamField::OtherScalar)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(ParamField::OtherScalar)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(ParamField::OtherScalar)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(ParamField::OtherScalar)
            }
            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(ParamField::Str(Cow::Borrowed(v)))
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(ParamField::Str(Cow::Owned(v.to_owned())))
            }
            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(ParamField::Str(Cow::Owned(v)))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(ParamField::OtherScalar)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(ParamField::OtherScalar)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(ParamField::Container)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(ParamField::Container)
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum LevTypeField<'a> {
    Str(Cow<'a, str>),
    Other,
}

impl<'de> Deserialize<'de> for LevTypeField<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = LevTypeField<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(LevTypeField::Other)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(LevTypeField::Other)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(LevTypeField::Other)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(LevTypeField::Other)
            }
            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(LevTypeField::Str(Cow::Borrowed(v)))
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(LevTypeField::Str(Cow::Owned(v.to_owned())))
            }
            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(LevTypeField::Str(Cow::Owned(v)))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(LevTypeField::Other)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(LevTypeField::Other)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(LevTypeField::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(LevTypeField::Other)
            }
        }
        deserializer.deserialize_any(V)
    }
}

enum IntField<'a> {
    Int(i128),
    Float(f64),
    Str(Cow<'a, str>),
    Invalid,
}

impl IntField<'_> {
    #[inline]
    fn to_i128(&self) -> Result<i128, ()> {
        match self {
            Self::Int(v) => Ok(*v),
            Self::Float(v) => {
                if v.is_finite() && *v >= i128::MIN as f64 && *v < i128::MAX as f64 {
                    Ok(v.trunc() as i128)
                } else {
                    Err(())
                }
            }
            Self::Str(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty()
                    && trimmed.is_ascii()
                    && trimmed
                        .as_bytes()
                        .iter()
                        .enumerate()
                        .all(|(i, b)| b.is_ascii_digit() || (i == 0 && matches!(*b, b'+' | b'-')))
                {
                    return trimmed.parse::<i128>().map_err(|_| ());
                }
                python_float_literal(s)?.trim().parse().map_err(|_| ())
            }
            Self::Invalid => Err(()),
        }
    }
}

impl<'de> Deserialize<'de> for IntField<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = IntField<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(IntField::Int(i128::from(v)))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(IntField::Int(i128::from(v)))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(IntField::Int(i128::from(v)))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(IntField::Float(v))
            }
            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(IntField::Str(Cow::Borrowed(v)))
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(IntField::Str(Cow::Owned(v.to_owned())))
            }
            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(IntField::Str(Cow::Owned(v)))
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(IntField::Invalid)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(IntField::Invalid)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<ValidatedJsonSkip>()?.is_some() {}
                Ok(IntField::Invalid)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map
                    .next_entry::<ValidatedJsonSkip, ValidatedJsonSkip>()?
                    .is_some()
                {}
                Ok(IntField::Invalid)
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct RawInventoryRecord<'a> {
    param: Option<ParamField<'a>>,
    levtype: Option<LevTypeField<'a>>,
    levelist: Option<IntField<'a>>,
    offset: Option<IntField<'a>>,
    length: Option<IntField<'a>>,
    step: Option<IntField<'a>>,
}

impl<'de> Deserialize<'de> for RawInventoryRecord<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = RawInventoryRecord<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an ECMWF JSON inventory object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut param = None;
                let mut levtype = None;
                let mut levelist = None;
                let mut offset = None;
                let mut length = None;
                let mut step = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "param" => param = Some(map.next_value::<ParamField<'de>>()?),
                        "levtype" => levtype = Some(map.next_value::<LevTypeField<'de>>()?),
                        "levelist" => levelist = Some(map.next_value::<IntField<'de>>()?),
                        "_offset" => offset = Some(map.next_value::<IntField<'de>>()?),
                        "_length" => length = Some(map.next_value::<IntField<'de>>()?),
                        "step" => step = Some(map.next_value::<IntField<'de>>()?),
                        _ => {
                            let _: ValidatedJsonSkip = map.next_value()?;
                        }
                    }
                }
                Ok(RawInventoryRecord {
                    param,
                    levtype,
                    levelist,
                    offset,
                    length,
                    step,
                })
            }
        }
        deserializer.deserialize_map(V)
    }
}

fn process_line(index: usize, line: &str, rows: &mut Vec<InventoryRow>) -> Result<(), ()> {
    if line.trim().is_empty() {
        return Ok(());
    }
    let item: RawInventoryRecord<'_> = serde_json::from_str(line).map_err(|_| ())?;
    let param = item.param.ok_or(())?;
    let level_type = item.levtype.ok_or(())?;
    let LevTypeField::Str(lt) = level_type else {
        return Ok(());
    };
    if !matches!(lt.as_ref(), "sfc" | "pl") {
        return Ok(());
    }
    if matches!(param, ParamField::Container) {
        return Err(());
    }
    let ParamField::Str(param_str) = param else {
        return Ok(());
    };
    let (variable, level) = match (lt.as_ref(), param_str.as_ref()) {
        ("sfc", p) => {
            let value = match p {
                "2t" => ("TMP", "2 m above ground"),
                "2d" => ("DPT", "2 m above ground"),
                "sp" => ("PRES", "surface"),
                "msl" => ("PRMSL", "mean sea level"),
                "10u" => ("UGRD", "10 m above ground"),
                "10v" => ("VGRD", "10 m above ground"),
                "10fg" => ("GUST", "surface"),
                "tp" => ("APCP", "surface"),
                "tprate" => ("PRATE", "surface"),
                "tcwv" => ("PWAT", "entire atmosphere (considered as a single layer)"),
                "mucape" => ("CAPE", "255-0 mb above ground"),
                "sd" => ("sd", "surface"),
                "rsn" => ("rsn", "surface"),
                "ptype" => ("ptype", "surface"),
                _ => return Ok(()),
            };
            (value.0, value.1.to_string())
        }
        ("pl", p) => {
            let variable = match p {
                "gh" => "HGT",
                "t" => "TMP",
                "u" => "UGRD",
                "v" => "VGRD",
                _ => return Ok(()),
            };
            let lvl = item.levelist.as_ref().ok_or(())?.to_i128()?;
            (variable, format!("{lvl} mb"))
        }
        _ => return Ok(()),
    };
    let offset = item
        .offset
        .as_ref()
        .ok_or(())?
        .to_i128()?
        .try_into()
        .map_err(|_| ())?;
    let length: u64 = item
        .length
        .as_ref()
        .ok_or(())?
        .to_i128()?
        .try_into()
        .map_err(|_| ())?;
    if length == 0 {
        return Err(());
    }
    let forecast = if param_str.as_ref() == "tp" {
        let step = item.step.as_ref().ok_or(())?.to_i128()?;
        format!("0-{step} hour acc fcst")
    } else {
        String::new()
    };
    rows.push(InventoryRow {
        index: index + 1,
        offset,
        length,
        variable,
        level,
        forecast,
    });
    Ok(())
}

pub fn parse_inventory(text: &str) -> Result<Vec<InventoryRow>, ()> {
    let mut rows = Vec::new();
    if is_standard_ascii_lines(text.as_bytes()) {
        for (index, line) in text.lines().enumerate() {
            process_line(index, line, &mut rows)?;
        }
    } else {
        for (index, line) in python_splitlines(text).into_iter().enumerate() {
            process_line(index, line, &mut rows)?;
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_record_lines_ranges_pressure_and_accumulation() {
        let text = concat!("\n{\"param\":\"tp\",\"levtype\":\"sfc\",\"step\":\"12\",\"_offset\":100,\"_length\":50}\r\n",
            "{\"param\":\"u\",\"levtype\":\"pl\",\"levelist\":\"٥٠٠\",\"_offset\":\"1_50\",\"_length\":80.9}\u{2028}",
            "{\"param\":\"unknown\",\"levtype\":\"sfc\"}");
        let rows = parse_inventory(text).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].index, rows[0].offset, rows[0].length),
            (2, 100, 50)
        );
        assert_eq!(
            (
                rows[0].variable,
                rows[0].level.as_str(),
                rows[0].forecast.as_str()
            ),
            ("APCP", "surface", "0-12 hour acc fcst")
        );
        assert_eq!(
            (rows[1].index, rows[1].offset, rows[1].length),
            (3, 150, 80)
        );
        assert_eq!(
            (rows[1].variable, rows[1].level.as_str()),
            ("UGRD", "500 mb")
        );
        let cape = parse_inventory(r#"{"param":"mucape","levtype":"sfc","_offset":0,"_length":1}"#)
            .unwrap();
        assert_eq!(
            (cape[0].variable, cape[0].level.as_str()),
            ("CAPE", "255-0 mb above ground")
        );
    }

    #[test]
    fn rejects_invalid_supported_records_without_requiring_unused_fields() {
        for text in [
            "{",
            "[]",
            "{}",
            r#"{"levtype":"other"}"#,
            r#"{"param":"2t"}"#,
            r#"{"param":[],"levtype":"sfc"}"#,
            r#"{"param":"2t","levtype":"sfc","_offset":-1,"_length":1}"#,
            r#"{"param":"2t","levtype":"sfc","_offset":0,"_length":0}"#,
            r#"{"param":"t","levtype":"pl","levelist":"500.0","_offset":0,"_length":1}"#,
            r#"{"param":"tp","levtype":"sfc","_offset":0,"_length":1}"#,
            r#"{"param":"2t","levtype":"sfc","_offset":"1__2","_length":1}"#,
            r#"{"param":"unknown","levtype":"sfc","bad":"\uD800"}"#,
            r#"{"param":"unknown","levtype":"sfc","bad":1e400}"#,
        ] {
            assert!(parse_inventory(text).is_err(), "{text}");
        }
        assert!(parse_inventory(r#"{"param":"unknown","levtype":"sfc"}"#)
            .unwrap()
            .is_empty());
        assert!(parse_inventory(r#"{"param":[],"levtype":"other"}"#)
            .unwrap()
            .is_empty());
        assert!(parse_inventory(r#"{"param":null,"levtype":"sfc"}"#)
            .unwrap()
            .is_empty());
        assert!(
            parse_inventory(r#"{"param":"unknown","levtype":"sfc","levelist":1e40}"#)
                .unwrap()
                .is_empty()
        );
        let dup = parse_inventory(
            r#"{"param":"unknown","param":"2t","levtype":"other","levtype":"sfc","_offset":10,"_length":20}"#,
        )
        .unwrap();
        assert_eq!(dup.len(), 1);
        assert_eq!(
            (dup[0].variable, dup[0].offset, dup[0].length),
            ("TMP", 10, 20)
        );
        let deep = format!(
            r#"{{"param":"unknown","levtype":"sfc","deep":{}{}{}}}"#,
            "[".repeat(130),
            "0",
            "]".repeat(130)
        );
        assert!(parse_inventory(&deep).is_err());
    }

    #[test]
    fn mean_sea_level_pressure_keeps_its_distinct_record_address() {
        let rows = parse_inventory(concat!(
            "{\"param\":\"sp\",\"levtype\":\"sfc\",\"_offset\":0,\"_length\":100}\n",
            "{\"param\":\"msl\",\"levtype\":\"sfc\",\"_offset\":100,\"_length\":200}"
        ))
        .unwrap();
        assert_eq!(
            (rows[0].variable, rows[0].level.as_str()),
            ("PRES", "surface")
        );
        assert_eq!(
            (rows[1].variable, rows[1].level.as_str()),
            ("PRMSL", "mean sea level")
        );
        assert_eq!((rows[1].offset, rows[1].length), (100, 200));
    }
}
