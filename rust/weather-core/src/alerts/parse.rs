use crate::format_rfc3339_utc;
use serde::de::{
    self, Deserialize, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use serde::Serialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub(super) type Colours = HashMap<Vec<String>, String>;
type Ring = Vec<[f64; 2]>;
type Polygon = Vec<Ring>;
type Polygons = Vec<Polygon>;

const MAX_FEATURES: usize = 4_000;
const MAX_ALERT_POINTS: usize = 250_000;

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

impl<'de> Deserialize<'de> for StrField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StrField::NonString)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(StrField::NonString)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(StrField::NonString)
            }
        }
        deserializer.deserialize_any(V)
    }
}

#[derive(Default)]
struct RawAlertProps {
    is_object: bool,
    cap_id: StrField,
    sig: StrField,
    phenom: StrField,
    prod_type: StrField,
    issuance: StrField,
    expiration: StrField,
    ends: StrField,
    wfo: StrField,
    url: StrField,
}

impl<'de> Deserialize<'de> for RawAlertProps {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = RawAlertProps;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert properties")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = RawAlertProps {
                    is_object: true,
                    ..Default::default()
                };
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "cap_id" => out.cap_id = map.next_value()?,
                        "sig" => out.sig = map.next_value()?,
                        "phenom" => out.phenom = map.next_value()?,
                        "prod_type" => out.prod_type = map.next_value()?,
                        "issuance" => out.issuance = map.next_value()?,
                        "expiration" => out.expiration = map.next_value()?,
                        "ends" => out.ends = map.next_value()?,
                        "wfo" => out.wfo = map.next_value()?,
                        "url" => out.url = map.next_value()?,
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(out)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RawAlertProps::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(RawAlertProps::default())
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct ActiveProps {
    id: String,
    sig: String,
    phenom: String,
    prod_type: String,
    issued: OffsetDateTime,
    expires: OffsetDateTime,
    wfo: String,
    url: String,
}

enum PropsDecision {
    Skip,
    Active(ActiveProps),
}

fn evaluate_props(
    raw: RawAlertProps,
    layer: usize,
    now: OffsetDateTime,
    preferred: &HashSet<String>,
) -> Result<PropsDecision, String> {
    if !raw.is_object || !matches!(raw.sig.as_str(), Some("W" | "A")) {
        return Ok(PropsDecision::Skip);
    }
    let cap_id = raw.cap_id.into_required()?;
    let sig = raw.sig.into_required()?;
    let phenom = raw.phenom.into_required()?;
    let prod_type = raw.prod_type.into_required()?;
    let issuance = raw.issuance.into_required()?;
    let expiration = raw.expiration.into_required()?;
    let ends = raw.ends.into_optional()?;
    let wfo = raw.wfo.into_required()?;
    let url = raw.url.into_required()?;

    let issued = timestamp(&issuance)?;
    let mut expires = timestamp(&expiration)?;
    if let Some(ends) = ends.as_deref().filter(|ends| !ends.trim().is_empty()) {
        expires = expires.min(timestamp(ends)?);
    }
    if !(issued <= now && now < expires) {
        return Ok(PropsDecision::Skip);
    }
    let id = text(&cap_id, 500)?;
    if layer == 1 && preferred.contains(&id) {
        return Ok(PropsDecision::Skip);
    }
    Ok(PropsDecision::Active(ActiveProps {
        id,
        sig,
        phenom,
        prod_type,
        issued,
        expires,
        wfo,
        url,
    }))
}

/// Strictly bounded alert ring reader: validates `[f64; 2]` structure on every coordinate
/// while capping stored coordinates at `MAX_ALERT_POINTS + 1` total so hostile payloads cannot
/// over-allocate and per-ring error precedence matches `origin/main` ring-for-ring.
enum BoundedGeomOutcome {
    Valid(Polygons),
    Invalid,
}

struct AlertRingSeed {
    max_store: usize,
}

impl<'de> DeserializeSeed<'de> for AlertRingSeed {
    type Value = Option<Ring>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(usize);
        impl<'de> Visitor<'de> for V {
            type Value = Option<Ring>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert coordinate ring")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let cap = seq.size_hint().unwrap_or(0).min(1024).min(self.0);
                let mut ring = Vec::with_capacity(cap);
                let mut invalid = false;
                while let Some(pair_opt) = seq.next_element::<StrictPair>()? {
                    match pair_opt {
                        StrictPair::Ok(pt) => {
                            if ring.len() < self.0 {
                                ring.push(pt);
                            }
                        }
                        StrictPair::Invalid => {
                            invalid = true;
                            ring.clear();
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                            break;
                        }
                    }
                }
                if invalid {
                    Ok(None)
                } else {
                    Ok(Some(ring))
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
        deserializer.deserialize_any(V(self.max_store))
    }
}

enum StrictPair {
    Ok([f64; 2]),
    Invalid,
}

impl<'de> Deserialize<'de> for StrictPair {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrictNum(Option<f64>);
        impl<'de> Deserialize<'de> for StrictNum {
            fn deserialize<D2: Deserializer<'de>>(d: D2) -> Result<Self, D2::Error> {
                struct NV;
                impl<'de> Visitor<'de> for NV {
                    type Value = StrictNum;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("number")
                    }
                    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                        Ok(StrictNum(Some(v)))
                    }
                    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                        Ok(StrictNum(Some(v as f64)))
                    }
                    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                        Ok(StrictNum(Some(v as f64)))
                    }
                    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                        Ok(StrictNum(None))
                    }
                    fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                        Ok(StrictNum(None))
                    }
                    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                        Ok(StrictNum(None))
                    }
                    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                        Ok(StrictNum(None))
                    }
                    fn visit_seq<A: SeqAccess<'de>>(
                        self,
                        mut seq: A,
                    ) -> Result<Self::Value, A::Error> {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(StrictNum(None))
                    }
                    fn visit_map<A: MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> Result<Self::Value, A::Error> {
                        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                        Ok(StrictNum(None))
                    }
                }
                d.deserialize_any(NV)
            }
        }

        struct PV;
        impl<'de> Visitor<'de> for PV {
            type Value = StrictPair;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("2-element coordinate pair")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let Some(StrictNum(Some(lon))) = seq.next_element::<StrictNum>()? else {
                    while seq.next_element::<IgnoredAny>()?.is_some() {}
                    return Ok(StrictPair::Invalid);
                };
                let Some(StrictNum(Some(lat))) = seq.next_element::<StrictNum>()? else {
                    while seq.next_element::<IgnoredAny>()?.is_some() {}
                    return Ok(StrictPair::Invalid);
                };
                if seq.next_element::<IgnoredAny>()?.is_some() {
                    while seq.next_element::<IgnoredAny>()?.is_some() {}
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StrictPair::Invalid)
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
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(StrictPair::Invalid)
            }
        }
        deserializer.deserialize_any(PV)
    }
}

struct AlertPolygonSeed<'a> {
    store_cap: &'a mut usize,
}

impl<'de> DeserializeSeed<'de> for AlertPolygonSeed<'_> {
    type Value = Option<Polygon>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a>(&'a mut usize);
        impl<'de> Visitor<'de> for V<'_> {
            type Value = Option<Polygon>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert polygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut polygon = Vec::new();
                loop {
                    let Some(ring_opt) =
                        seq.next_element_seed(AlertRingSeed { max_store: *self.0 })?
                    else {
                        break;
                    };
                    let Some(ring) = ring_opt else {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        return Ok(None);
                    };
                    *self.0 = self.0.saturating_sub(ring.len());
                    if *self.0 > 0 || polygon.is_empty() || !ring.is_empty() {
                        polygon.push(ring);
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
        deserializer.deserialize_any(V(self.store_cap))
    }
}

struct AlertMultiPolygonSeed {
    max_store: usize,
}

impl<'de> DeserializeSeed<'de> for AlertMultiPolygonSeed {
    type Value = BoundedGeomOutcome;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(usize);
        impl<'de> Visitor<'de> for V {
            type Value = BoundedGeomOutcome;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert multipolygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut polygons = Vec::new();
                let mut cap = self.0;
                loop {
                    let Some(poly_opt) = seq.next_element_seed(AlertPolygonSeed {
                        store_cap: &mut cap,
                    })?
                    else {
                        break;
                    };
                    let Some(poly) = poly_opt else {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        return Ok(BoundedGeomOutcome::Invalid);
                    };
                    if cap > 0
                        || poly.is_empty()
                        || polygons.is_empty()
                        || !poly.iter().all(Vec::is_empty)
                    {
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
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
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(BoundedGeomOutcome::Invalid)
            }
        }
        deserializer.deserialize_any(V(self.max_store))
    }
}

/// Bounded streaming parser when `"coordinates"` precedes `"type"` inside an alert geometry,
/// ensuring `MAX_ALERT_POINTS + 1` is enforced without ever falling back to `serde_json::Value`.
enum AlertDeferredElem {
    Empty,
    Ring(Ring),
    Polygon(Polygon),
    Invalid,
}

struct AlertDeferredElemSeed<'a>(&'a mut usize);

impl<'de> DeserializeSeed<'de> for AlertDeferredElemSeed<'_> {
    type Value = AlertDeferredElem;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a>(&'a mut usize);
        impl<'de> Visitor<'de> for V<'_> {
            type Value = AlertDeferredElem;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert ring or polygon")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                enum InnerHead {
                    Empty,
                    Pair([f64; 2]),
                    Ring(Ring),
                    Invalid,
                }
                struct InnerHeadSeed<'a>(&'a mut usize);
                impl<'de> DeserializeSeed<'de> for InnerHeadSeed<'_> {
                    type Value = InnerHead;
                    fn deserialize<D2: Deserializer<'de>>(
                        self,
                        d: D2,
                    ) -> Result<Self::Value, D2::Error> {
                        struct IV<'a>(&'a mut usize);
                        impl<'de> Visitor<'de> for IV<'_> {
                            type Value = InnerHead;
                            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                                f.write_str("pair or ring")
                            }
                            fn visit_seq<A2: SeqAccess<'de>>(
                                self,
                                mut s: A2,
                            ) -> Result<Self::Value, A2::Error> {
                                enum ScalarOrPair {
                                    Scalar(f64),
                                    Pair([f64; 2]),
                                    Invalid,
                                }
                                impl<'de> Deserialize<'de> for ScalarOrPair {
                                    fn deserialize<D3: Deserializer<'de>>(
                                        d3: D3,
                                    ) -> Result<Self, D3::Error>
                                    {
                                        struct SV;
                                        impl<'de> Visitor<'de> for SV {
                                            type Value = ScalarOrPair;
                                            fn expecting(
                                                &self,
                                                f: &mut fmt::Formatter<'_>,
                                            ) -> fmt::Result
                                            {
                                                f.write_str("number or pair")
                                            }
                                            fn visit_f64<E: de::Error>(
                                                self,
                                                v: f64,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Scalar(v))
                                            }
                                            fn visit_i64<E: de::Error>(
                                                self,
                                                v: i64,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Scalar(v as f64))
                                            }
                                            fn visit_u64<E: de::Error>(
                                                self,
                                                v: u64,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Scalar(v as f64))
                                            }
                                            fn visit_seq<A3: SeqAccess<'de>>(
                                                self,
                                                mut sp: A3,
                                            ) -> Result<Self::Value, A3::Error>
                                            {
                                                let Some(StrictPair::Ok([x, y])) =
                                                    StrictPair::deserialize(
                                                        de::value::SeqAccessDeserializer::new(
                                                            &mut sp,
                                                        ),
                                                    )
                                                    .map(Some)?
                                                else {
                                                    return Ok(ScalarOrPair::Invalid);
                                                };
                                                Ok(ScalarOrPair::Pair([x, y]))
                                            }
                                            fn visit_bool<E: de::Error>(
                                                self,
                                                _: bool,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Invalid)
                                            }
                                            fn visit_str<E: de::Error>(
                                                self,
                                                _: &str,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Invalid)
                                            }
                                            fn visit_unit<E: de::Error>(
                                                self,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Invalid)
                                            }
                                            fn visit_none<E: de::Error>(
                                                self,
                                            ) -> Result<Self::Value, E>
                                            {
                                                Ok(ScalarOrPair::Invalid)
                                            }
                                            fn visit_map<A3: MapAccess<'de>>(
                                                self,
                                                mut m: A3,
                                            ) -> Result<Self::Value, A3::Error>
                                            {
                                                while m
                                                    .next_entry::<IgnoredAny, IgnoredAny>()?
                                                    .is_some()
                                                {
                                                }
                                                Ok(ScalarOrPair::Invalid)
                                            }
                                        }
                                        d3.deserialize_any(SV)
                                    }
                                }

                                let Some(first) = s.next_element::<ScalarOrPair>()? else {
                                    return Ok(InnerHead::Empty);
                                };
                                match first {
                                    ScalarOrPair::Scalar(lon) => {
                                        let Some(ScalarOrPair::Scalar(lat)) =
                                            s.next_element::<ScalarOrPair>()?
                                        else {
                                            while s.next_element::<IgnoredAny>()?.is_some() {}
                                            return Ok(InnerHead::Invalid);
                                        };
                                        if s.next_element::<IgnoredAny>()?.is_some() {
                                            while s.next_element::<IgnoredAny>()?.is_some() {}
                                            return Ok(InnerHead::Invalid);
                                        }
                                        Ok(InnerHead::Pair([lon, lat]))
                                    }
                                    ScalarOrPair::Pair(pt) => {
                                        let mut ring = Vec::with_capacity(
                                            s.size_hint().unwrap_or(0).min(1024).min(*self.0),
                                        );
                                        if ring.len() < *self.0 {
                                            ring.push(pt);
                                        }
                                        while let Some(item) = s.next_element::<StrictPair>()? {
                                            match item {
                                                StrictPair::Ok(p) => {
                                                    if ring.len() < *self.0 {
                                                        ring.push(p);
                                                    }
                                                }
                                                StrictPair::Invalid => {
                                                    while s.next_element::<IgnoredAny>()?.is_some()
                                                    {
                                                    }
                                                    return Ok(InnerHead::Invalid);
                                                }
                                            }
                                        }
                                        *self.0 = self.0.saturating_sub(ring.len());
                                        Ok(InnerHead::Ring(ring))
                                    }
                                    ScalarOrPair::Invalid => {
                                        while s.next_element::<IgnoredAny>()?.is_some() {}
                                        Ok(InnerHead::Invalid)
                                    }
                                }
                            }
                            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                                Ok(InnerHead::Invalid)
                            }
                            fn visit_map<A2: MapAccess<'de>>(
                                self,
                                mut m: A2,
                            ) -> Result<Self::Value, A2::Error> {
                                while m.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                                Ok(InnerHead::Invalid)
                            }
                        }
                        d.deserialize_any(IV(self.0))
                    }
                }

                let mut empty_rings = 0usize;
                loop {
                    let Some(head) = seq.next_element_seed(InnerHeadSeed(self.0))? else {
                        return Ok(if empty_rings == 0 {
                            AlertDeferredElem::Empty
                        } else {
                            AlertDeferredElem::Polygon(vec![Vec::new(); empty_rings])
                        });
                    };
                    match head {
                        InnerHead::Empty => {
                            empty_rings += 1;
                            if empty_rings > MAX_ALERT_POINTS {
                                while seq.next_element::<IgnoredAny>()?.is_some() {}
                                return Ok(AlertDeferredElem::Invalid);
                            }
                        }
                        InnerHead::Invalid => {
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                            return Ok(AlertDeferredElem::Invalid);
                        }
                        InnerHead::Pair(first_pt) => {
                            if empty_rings > 0 {
                                while seq.next_element::<IgnoredAny>()?.is_some() {}
                                return Ok(AlertDeferredElem::Invalid);
                            }
                            let mut ring = Vec::with_capacity(
                                seq.size_hint().unwrap_or(0).min(1024).min(*self.0),
                            );
                            if ring.len() < *self.0 {
                                ring.push(first_pt);
                            }
                            while let Some(item) = seq.next_element::<StrictPair>()? {
                                match item {
                                    StrictPair::Ok(p) => {
                                        if ring.len() < *self.0 {
                                            ring.push(p);
                                        }
                                    }
                                    StrictPair::Invalid => {
                                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                                        return Ok(AlertDeferredElem::Invalid);
                                    }
                                }
                            }
                            *self.0 = self.0.saturating_sub(ring.len());
                            return Ok(AlertDeferredElem::Ring(ring));
                        }
                        InnerHead::Ring(first_ring) => {
                            let mut polygon = vec![Vec::new(); empty_rings];
                            polygon.push(first_ring);
                            while let Some(ring_opt) =
                                seq.next_element_seed(AlertRingSeed { max_store: *self.0 })?
                            {
                                let Some(r) = ring_opt else {
                                    while seq.next_element::<IgnoredAny>()?.is_some() {}
                                    return Ok(AlertDeferredElem::Invalid);
                                };
                                *self.0 = self.0.saturating_sub(r.len());
                                if *self.0 > 0 || !r.is_empty() {
                                    polygon.push(r);
                                }
                            }
                            return Ok(AlertDeferredElem::Polygon(polygon));
                        }
                    }
                }
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(AlertDeferredElem::Invalid)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(AlertDeferredElem::Invalid)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

struct AlertDeferredCoords(Option<Vec<AlertDeferredElem>>);

impl AlertDeferredCoords {
    fn resolve(self, kind: &str) -> BoundedGeomOutcome {
        let Some(items) = self.0 else {
            return BoundedGeomOutcome::Invalid;
        };
        match kind {
            "Polygon" => {
                let mut rings = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        AlertDeferredElem::Empty => rings.push(Vec::new()),
                        AlertDeferredElem::Ring(r) => rings.push(r),
                        _ => return BoundedGeomOutcome::Invalid,
                    }
                }
                BoundedGeomOutcome::Valid(vec![rings])
            }
            "MultiPolygon" => {
                let mut polygons = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        AlertDeferredElem::Empty => polygons.push(Vec::new()),
                        AlertDeferredElem::Polygon(p) => polygons.push(p),
                        _ => return BoundedGeomOutcome::Invalid,
                    }
                }
                BoundedGeomOutcome::Valid(polygons)
            }
            _ => BoundedGeomOutcome::Invalid,
        }
    }
}

struct AlertDeferredCoordsSeed(usize);

impl<'de> DeserializeSeed<'de> for AlertDeferredCoordsSeed {
    type Value = AlertDeferredCoords;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(usize);
        impl<'de> Visitor<'de> for V {
            type Value = AlertDeferredCoords;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert coordinates")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut cap = self.0;
                let mut items = Vec::new();
                while let Some(elem) = seq.next_element_seed(AlertDeferredElemSeed(&mut cap))? {
                    if matches!(elem, AlertDeferredElem::Invalid) {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        return Ok(AlertDeferredCoords(None));
                    }
                    if items.len() <= MAX_ALERT_POINTS {
                        items.push(elem);
                    }
                }
                Ok(AlertDeferredCoords(Some(items)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(AlertDeferredCoords(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(AlertDeferredCoords(None))
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

struct AlertGeometrySeed {
    max_store: usize,
}

impl<'de> DeserializeSeed<'de> for AlertGeometrySeed {
    type Value = BoundedGeomOutcome;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(usize);
        impl<'de> Visitor<'de> for V {
            type Value = BoundedGeomOutcome;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON Polygon or MultiPolygon")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut kind: Option<String> = None;
                let mut saw_type = false;
                let mut saw_coords = false;
                let mut unknown_field = false;
                let mut direct: Option<BoundedGeomOutcome> = None;
                let mut deferred: Option<AlertDeferredCoords> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" if !saw_type => {
                            saw_type = true;
                            if let StrField::Str(s) = map.next_value::<StrField>()? {
                                kind = Some(s);
                            } else {
                                unknown_field = true;
                            }
                        }
                        "coordinates" if !saw_coords => {
                            saw_coords = true;
                            match kind.as_deref() {
                                Some("Polygon") => {
                                    let mut cap = self.0;
                                    let poly = map.next_value_seed(AlertPolygonSeed {
                                        store_cap: &mut cap,
                                    })?;
                                    direct = Some(match poly {
                                        Some(out) => BoundedGeomOutcome::Valid(vec![out]),
                                        None => BoundedGeomOutcome::Invalid,
                                    });
                                }
                                Some("MultiPolygon") => {
                                    direct = Some(map.next_value_seed(AlertMultiPolygonSeed {
                                        max_store: self.0,
                                    })?);
                                }
                                Some(_) => {
                                    map.next_value::<IgnoredAny>()?;
                                    direct = Some(BoundedGeomOutcome::Invalid);
                                }
                                None => {
                                    deferred =
                                        Some(map.next_value_seed(AlertDeferredCoordsSeed(self.0))?);
                                }
                            }
                        }
                        _ => {
                            unknown_field = true;
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                if unknown_field || !saw_type || !saw_coords {
                    return Ok(BoundedGeomOutcome::Invalid);
                }
                if let Some(outcome) = direct {
                    return Ok(outcome);
                }
                let (Some(def), Some(k)) = (deferred, kind.as_deref()) else {
                    return Ok(BoundedGeomOutcome::Invalid);
                };
                Ok(def.resolve(k))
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(BoundedGeomOutcome::Invalid)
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
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(BoundedGeomOutcome::Invalid)
            }
        }
        deserializer.deserialize_any(V(self.max_store))
    }
}

impl SnapshotState<'_> {
    fn validate_and_record_alert(
        &mut self,
        props: ActiveProps,
        geom: BoundedGeomOutcome,
    ) -> Result<(), String> {
        let BoundedGeomOutcome::Valid(polygons) = geom else {
            return Err("NWS supplied an invalid alert geometry".into());
        };
        if polygons.is_empty() {
            return Err("NWS supplied an empty alert geometry".into());
        }
        for polygon in &polygons {
            if polygon.is_empty() {
                return Err("NWS supplied an empty alert polygon".into());
            }
            for ring in polygon {
                *self.points = self.points.saturating_add(ring.len());
                if ring.len() < 4 || *self.points > MAX_ALERT_POINTS {
                    return Err("NWS alert geometry exceeds the supported limits".into());
                }
                if ring.first() != ring.last() {
                    return Err("NWS supplied an unclosed alert boundary".into());
                }
                if ring.iter().any(|[lon, lat]| {
                    !lon.is_finite()
                        || !lat.is_finite()
                        || !(-180.0..=180.0).contains(lon)
                        || !(-90.0..=90.0).contains(lat)
                }) {
                    return Err("NWS supplied an invalid alert coordinate".into());
                }
            }
        }

        if self.layer == 0 {
            self.preferred.insert(props.id.clone());
        }
        let key = if self.layer == 0 {
            vec![props.phenom, props.sig.clone()]
        } else {
            vec![props.prod_type.clone()]
        };
        let colour = self
            .colours
            .get(&key)
            .ok_or("NWS did not identify this alert's display colour")?
            .clone();
        let source_url = text(&props.url, 1000)?;
        let url = reqwest::Url::parse(&source_url)
            .map_err(|_| "NWS supplied an unsupported alert link")?;
        if url.scheme() != "https"
            || url.host_str() != Some("api.weather.gov")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port_or_known_default() != Some(443)
        {
            return Err("NWS supplied an unsupported alert link".into());
        }
        let event = text(&props.prod_type, 120)?;
        let office = text(&props.wfo, 20)?;
        if let Some(&index) = self.identities.get(&props.id) {
            self.alerts[index].polygons.extend(polygons);
        } else {
            self.identities.insert(props.id.clone(), self.alerts.len());
            self.alerts.push(Alert {
                id: props.id,
                event,
                kind: if props.sig == "W" { "warning" } else { "watch" },
                office,
                issued: format_rfc3339_utc(props.issued),
                expires: format_rfc3339_utc(props.expires),
                colour,
                source_url,
                polygons,
            });
        }
        Ok(())
    }
}

struct SnapshotState<'a> {
    layer: usize,
    now: OffsetDateTime,
    colours: &'a Colours,
    alerts: &'a mut Vec<Alert>,
    identities: &'a mut HashMap<String, usize>,
    preferred: &'a mut HashSet<String>,
    points: &'a mut usize,
    feature_count: usize,
    collection_invalid: bool,
    domain_error: Option<String>,
}

struct AlertFeatureSeed<'a, 'b>(&'b mut SnapshotState<'a>);

impl<'de> DeserializeSeed<'de> for AlertFeatureSeed<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        let state = self.0;
        if state.collection_invalid || state.domain_error.is_some() {
            IgnoredAny::deserialize(deserializer)?;
            return Ok(());
        }
        struct V<'a, 'b>(&'b mut SnapshotState<'a>);
        impl<'de> Visitor<'de> for V<'_, '_> {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("GeoJSON alert Feature")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut saw_properties = false;
                let mut decision: Option<PropsDecision> = None;
                let mut geom: Option<BoundedGeomOutcome> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "properties" if !saw_properties => {
                            saw_properties = true;
                            let raw = map.next_value::<RawAlertProps>()?;
                            match evaluate_props(raw, self.0.layer, self.0.now, self.0.preferred) {
                                Ok(d) => decision = Some(d),
                                Err(err) => {
                                    if self.0.domain_error.is_none() {
                                        self.0.domain_error = Some(err);
                                    }
                                    decision = Some(PropsDecision::Skip);
                                }
                            }
                        }
                        "geometry" if geom.is_none() => {
                            if matches!(decision, Some(PropsDecision::Skip))
                                || self.0.domain_error.is_some()
                            {
                                map.next_value::<IgnoredAny>()?;
                                geom = Some(BoundedGeomOutcome::Invalid);
                            } else {
                                let max_store = MAX_ALERT_POINTS
                                    .saturating_sub(*self.0.points)
                                    .saturating_add(1);
                                geom = Some(map.next_value_seed(AlertGeometrySeed { max_store })?);
                            }
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                if !saw_properties {
                    self.0.collection_invalid = true;
                    return Ok(());
                }
                if self.0.domain_error.is_some() {
                    return Ok(());
                }
                if let Some(PropsDecision::Active(active)) = decision {
                    let g = geom.unwrap_or(BoundedGeomOutcome::Invalid);
                    if let Err(err) = self.0.validate_and_record_alert(active, g) {
                        self.0.domain_error = Some(err);
                    }
                }
                Ok(())
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                self.0.collection_invalid = true;
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(())
            }
        }
        deserializer.deserialize_any(V(state))
    }
}

struct StrictBool(Option<bool>);

impl<'de> Deserialize<'de> for StrictBool {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = StrictBool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("boolean")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(StrictBool(Some(v)))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(StrictBool(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(StrictBool(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(StrictBool(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(StrictBool(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictBool(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictBool(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(StrictBool(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(StrictBool(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct AlertFeaturesSeqSeed<'a, 'b>(&'b mut SnapshotState<'a>);

impl<'de> DeserializeSeed<'de> for AlertFeaturesSeqSeed<'_, '_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a, 'b>(&'b mut SnapshotState<'a>);
        impl<'de> Visitor<'de> for V<'_, '_> {
            type Value = bool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("features array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                loop {
                    if self.0.feature_count >= MAX_FEATURES {
                        if seq.next_element::<IgnoredAny>()?.is_some() {
                            self.0.feature_count += 1;
                            self.0.collection_invalid = true;
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                        }
                        break;
                    }
                    let Some(()) = seq.next_element_seed(AlertFeatureSeed(self.0))? else {
                        break;
                    };
                    self.0.feature_count += 1;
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(false)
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
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(false)
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

enum EnvelopeCheck {
    NotObjectOrHasError,
    IncompleteCollection,
    Ok,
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
                let mut has_error = false;
                let mut saw_features_array = false;
                let mut incomplete = false;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "error" => {
                            has_error = true;
                            map.next_value::<IgnoredAny>()?;
                        }
                        "exceededTransferLimit" => match map.next_value::<StrictBool>()?.0 {
                            Some(flag) => incomplete |= flag,
                            None => self.0.collection_invalid = true,
                        },
                        "features" if !saw_features_array && !has_error => {
                            if map.next_value_seed(AlertFeaturesSeqSeed(self.0))? {
                                saw_features_array = true;
                            } else {
                                self.0.collection_invalid = true;
                            }
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                if has_error {
                    Ok(EnvelopeCheck::NotObjectOrHasError)
                } else if !saw_features_array || incomplete || self.0.collection_invalid {
                    Ok(EnvelopeCheck::IncompleteCollection)
                } else {
                    Ok(EnvelopeCheck::Ok)
                }
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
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

pub fn snapshot_bytes(
    valid_time: OffsetDateTime,
    now: OffsetDateTime,
    storms: &[u8],
    zones: &[u8],
    storm_colours: &Colours,
    zone_colours: &Colours,
) -> Result<(Snapshot, bool), String> {
    let mut alerts: Vec<Alert> = Vec::new();
    let mut identities = HashMap::new();
    let mut preferred = HashSet::new();
    let mut points = 0usize;
    let mut empty_zones = false;

    for (layer, payload, colours) in [(0, storms, storm_colours), (1, zones, zone_colours)] {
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
        let mut de = serde_json::Deserializer::from_slice(payload);
        let check = AlertCollectionSeed(&mut state)
            .deserialize(&mut de)
            .and_then(|res| {
                de.end()?;
                Ok(res)
            })
            .map_err(|error| format!("NWS alerts could not be read: {error}"))?;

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

#[derive(Default)]
struct CapProps {
    is_object: bool,
    event: StrField,
    status: StrField,
    message_type: StrField,
    expires: StrField,
}

impl<'de> Deserialize<'de> for CapProps {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CapProps;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("CAP alert properties")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = CapProps {
                    is_object: true,
                    ..Default::default()
                };
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "event" => out.event = map.next_value()?,
                        "status" => out.status = map.next_value()?,
                        "messageType" => out.message_type = map.next_value()?,
                        "expires" => out.expires = map.next_value()?,
                        _ => {
                            map.next_value::<IgnoredAny>()?;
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CapProps::default())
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
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(CapProps::default())
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct CapPagination {
    has_next: bool,
}

impl<'de> Deserialize<'de> for CapPagination {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CapPagination;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("pagination object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut has_next = false;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key.as_ref() == "next" {
                        match map.next_value::<StrField>()? {
                            StrField::Missing | StrField::Null => {}
                            StrField::Str(s) if s.is_empty() => {}
                            _ => has_next = true,
                        }
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(CapPagination { has_next })
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CapPagination { has_next: false })
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(CapPagination { has_next: false })
            }
        }
        deserializer.deserialize_any(V)
    }
}

struct CapState {
    now: OffsetDateTime,
    feature_count: usize,
    collection_invalid: bool,
    has_next_page: bool,
    domain_error: Option<String>,
}

struct CapFeatureSeed<'a>(&'a mut CapState);

impl<'de> DeserializeSeed<'de> for CapFeatureSeed<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        if self.0.collection_invalid || self.0.has_next_page || self.0.domain_error.is_some() {
            IgnoredAny::deserialize(deserializer)?;
            return Ok(());
        }
        struct V<'a>(&'a mut CapState);
        impl<'de> Visitor<'de> for V<'_> {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("CAP Feature")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut props_opt: Option<CapProps> = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key.as_ref() == "properties" && props_opt.is_none() {
                        props_opt = Some(map.next_value::<CapProps>()?);
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                let Some(props) = props_opt else {
                    self.0.collection_invalid = true;
                    return Ok(());
                };
                if !props.is_object {
                    self.0.domain_error = Some("NWS supplied invalid alert metadata".into());
                    return Ok(());
                }
                let Some(raw_event) = props.event.as_str() else {
                    self.0.domain_error = Some("NWS supplied invalid alert metadata".into());
                    return Ok(());
                };
                let event = match text(raw_event, 120) {
                    Ok(ev) => ev,
                    Err(err) => {
                        self.0.domain_error = Some(err);
                        return Ok(());
                    }
                };
                if (event.ends_with(" Warning") || event.ends_with(" Watch"))
                    && props.status.as_str() == Some("Actual")
                    && props.message_type.as_str() != Some("Cancel")
                {
                    let Some(raw_exp) = props.expires.as_str() else {
                        self.0.domain_error = Some("NWS supplied an invalid alert time".into());
                        return Ok(());
                    };
                    match timestamp(raw_exp) {
                        Ok(exp) if exp > self.0.now => {
                            self.0.domain_error = Some("NWS map areas are temporarily incomplete; active warnings or watches still exist. Refresh to check again".into());
                        }
                        Ok(_) => {}
                        Err(err) => {
                            self.0.domain_error = Some(err);
                        }
                    }
                }
                Ok(())
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                self.0.collection_invalid = true;
                Ok(())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                self.0.collection_invalid = true;
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(())
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

struct CapFeaturesSeqSeed<'a>(&'a mut CapState);

impl<'de> DeserializeSeed<'de> for CapFeaturesSeqSeed<'_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V<'a>(&'a mut CapState);
        impl<'de> Visitor<'de> for V<'_> {
            type Value = bool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("CAP features")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                loop {
                    if self.0.feature_count >= MAX_FEATURES {
                        if seq.next_element::<IgnoredAny>()?.is_some() {
                            self.0.feature_count += 1;
                            self.0.collection_invalid = true;
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                        }
                        break;
                    }
                    let Some(()) = seq.next_element_seed(CapFeatureSeed(self.0))? else {
                        break;
                    };
                    self.0.feature_count += 1;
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(false)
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
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(false)
            }
        }
        deserializer.deserialize_any(V(self.0))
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
                let mut has_error = false;
                let mut saw_features = false;
                let mut incomplete = false;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "error" => {
                            has_error = true;
                            map.next_value::<IgnoredAny>()?;
                        }
                        "pagination" => {
                            let p = map.next_value::<CapPagination>()?;
                            self.0.has_next_page |= p.has_next;
                        }
                        "exceededTransferLimit" => match map.next_value::<StrictBool>()?.0 {
                            Some(flag) => incomplete |= flag,
                            None => self.0.collection_invalid = true,
                        },
                        "features" if !saw_features && !has_error => {
                            if map.next_value_seed(CapFeaturesSeqSeed(self.0))? {
                                saw_features = true;
                            } else {
                                self.0.collection_invalid = true;
                            }
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                if has_error {
                    Ok(EnvelopeCheck::NotObjectOrHasError)
                } else if self.0.has_next_page
                    || !saw_features
                    || incomplete
                    || self.0.collection_invalid
                {
                    Ok(EnvelopeCheck::IncompleteCollection)
                } else {
                    Ok(EnvelopeCheck::Ok)
                }
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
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
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(EnvelopeCheck::NotObjectOrHasError)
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

pub fn confirm_empty_bytes(payload: &[u8], now: OffsetDateTime) -> Result<(), String> {
    let mut state = CapState {
        now,
        feature_count: 0,
        collection_invalid: false,
        has_next_page: false,
        domain_error: None,
    };
    let mut de = serde_json::Deserializer::from_slice(payload);
    let check = CapCollectionSeed(&mut state)
        .deserialize(&mut de)
        .and_then(|res| {
            de.end()?;
            Ok(res)
        })
        .map_err(|error| format!("NWS alerts could not be read: {error}"))?;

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

#[cfg(test)]
pub(super) fn confirm_empty(payload: Value, now: OffsetDateTime) -> Result<(), String> {
    let bytes = serde_json::to_vec(&payload).expect("test JSON");
    confirm_empty_bytes(&bytes, now)
}
