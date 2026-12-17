//! Alert metadata extraction, validity filtering, and boundary/link validation.

use super::geometry::{BoundedGeomOutcome, MAX_ALERT_POINTS};
use super::{text, timestamp, Alert, Colours, StrField, StrFieldSeed};
use crate::format_rfc3339_utc;
use crate::geojson_stream::skip::{drain_seq, enter_depth, ValidatedSkipSeed};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use time::OffsetDateTime;

#[derive(Default)]
pub(super) struct RawAlertProps {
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

#[derive(Clone, Copy)]
pub(super) struct RawAlertPropsSeed(pub u8);

impl<'de> DeserializeSeed<'de> for RawAlertPropsSeed {
    type Value = RawAlertProps;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        struct V(u8);
        impl<'de> Visitor<'de> for V {
            type Value = RawAlertProps;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("alert properties")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let child = enter_depth(self.0)?;
                let mut out = RawAlertProps {
                    is_object: true,
                    ..Default::default()
                };
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "cap_id" => out.cap_id = map.next_value_seed(StrFieldSeed(child))?,
                        "sig" => out.sig = map.next_value_seed(StrFieldSeed(child))?,
                        "phenom" => out.phenom = map.next_value_seed(StrFieldSeed(child))?,
                        "prod_type" => out.prod_type = map.next_value_seed(StrFieldSeed(child))?,
                        "issuance" => out.issuance = map.next_value_seed(StrFieldSeed(child))?,
                        "expiration" => {
                            out.expiration = map.next_value_seed(StrFieldSeed(child))?;
                        }
                        "ends" => out.ends = map.next_value_seed(StrFieldSeed(child))?,
                        "wfo" => out.wfo = map.next_value_seed(StrFieldSeed(child))?,
                        "url" => out.url = map.next_value_seed(StrFieldSeed(child))?,
                        _ => {
                            map.next_value_seed(ValidatedSkipSeed::new(child))?;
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
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(RawAlertProps::default())
                } else {
                    Err(E::custom("number out of range"))
                }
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
                let child = enter_depth(self.0)?;
                drain_seq(&mut seq, child)?;
                Ok(RawAlertProps::default())
            }
        }
        deserializer.deserialize_any(V(self.0))
    }
}

pub(super) struct ActiveProps {
    id: String,
    sig: String,
    phenom: String,
    prod_type: String,
    issued: OffsetDateTime,
    expires: OffsetDateTime,
    wfo: String,
    url: String,
}

pub(super) enum PropsDecision {
    Skip,
    Active(ActiveProps),
}

pub(super) fn evaluate_props(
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

pub(super) struct SnapshotState<'a> {
    pub layer: usize,
    pub now: OffsetDateTime,
    pub colours: &'a Colours,
    pub alerts: &'a mut Vec<Alert>,
    pub identities: &'a mut HashMap<String, usize>,
    pub preferred: &'a mut HashSet<String>,
    pub points: &'a mut usize,
    pub feature_count: usize,
    pub collection_invalid: bool,
    pub domain_error: Option<String>,
}

impl SnapshotState<'_> {
    pub(super) fn validate_and_record_alert(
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
