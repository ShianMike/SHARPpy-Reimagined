//! SPC and WPC convective, rainfall, and winter weather outlook operations.

use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::backend::map_ops::{context, key_ok, time_ok};
use crate::backend::router::Router;
use crate::backend::sounding_ops::{invalid, rejected};
use crate::dto::map::SpcOutlook;
use crate::dto::overlays::{DiscussionSection, Outlook, OutlookArea, OutlookDiscussion};
use crate::error::{BackendError, ErrorCode};

pub const OP_OUTLOOK: &str = "get_spc_outlook";
pub const OP_WPC_OUTLOOK: &str = "get_wpc_outlook";

const OUTLOOK_VERTEX_SCALE: f64 = 10_000.0;

fn build_outlook_dto(
    layer: &sharpmod_weather::spc_outlook::OutlookLayer,
    when: OffsetDateTime,
    include_states: bool,
    discussion: Option<sharpmod_weather::outlook_discussion::OutlookDiscussion>,
) -> Outlook {
    let round4 = |v: f64| (v * OUTLOOK_VERTEX_SCALE).round() / OUTLOOK_VERTEX_SCALE;
    Outlook {
        title: layer.title.clone(),
        subtitle: layer.subtitle.clone(),
        valid_from: layer.valid_from.clone(),
        valid_to: layer.valid_to.clone(),
        issued: layer.issued.clone(),
        covers: layer.covers(when),
        source_url: layer.source_url.clone(),
        attribution: layer.attribution.clone(),
        affected_states: include_states.then(|| {
            layer
                .affected_states()
                .into_iter()
                .map(Into::into)
                .collect()
        }),
        discussion: discussion.map(|disc| OutlookDiscussion {
            headline: disc.headline,
            summary: disc.summary,
            sections: disc
                .sections
                .into_iter()
                .map(|s| DiscussionSection {
                    heading: s.heading,
                    body: s.body,
                })
                .collect(),
            issued: disc.issued,
            source_url: disc.source_url,
        }),
        areas: layer
            .areas
            .iter()
            .map(|area| OutlookArea {
                label: area.label.clone(),
                description: area.description.clone(),
                fill: Some(area.fill.clone()),
                stroke: area.stroke.clone(),
                rank: area.rank,
                hatch: area.hatch,
                hatch_level: area.hatch_level,
                rings: area
                    .rings
                    .iter()
                    .map(|ring| {
                        ring.iter()
                            .map(|&[lon, lat]| [round4(lon), round4(lat)])
                            .collect()
                    })
                    .collect(),
            })
            .collect(),
    }
}

impl Router {
    /// Read one outlook by valid time or by its current issuance day.
    pub async fn spc_outlook(
        &self,
        product: &str,
        valid_time: &str,
        day: Option<u8>,
    ) -> Result<SpcOutlook, BackendError> {
        let context = context(OP_OUTLOOK, &format!("SPC {product} outlook"));
        if !key_ok(product) || !time_ok(valid_time) {
            return Err(invalid(
                &context,
                "product must be a key and validTime an RFC 3339 time",
            ));
        }
        let when = OffsetDateTime::parse(valid_time, &Rfc3339)
            .map_err(|_| invalid(&context, "validTime must be an RFC 3339 time"))?;
        if day.is_some_and(|day| !(1..=3).contains(&day)) {
            return Err(invalid(&context, "day must be 1, 2, or 3"));
        }
        let product = if matches!(product, "cat" | "torn" | "wind" | "hail" | "prob") {
            product
        } else {
            "cat"
        };
        let client = sharpmod_weather::spc_outlook::client();
        let (layer_res, discussion) = match day {
            Some(d) => tokio::join!(
                client.fetch_latest(d, product),
                client.fetch_discussion(d, None)
            ),
            None => (
                client.fetch(when, OffsetDateTime::now_utc(), product).await,
                None,
            ),
        };
        let layer = layer_res.map_err(|error| BackendError {
            code: ErrorCode::OverlayFetchFailed,
            message: format!("The SPC outlook could not be read: {error}."),
            retryable: true,
            context: Some(Box::new(context.clone())),
            details: None,
        })?;
        let outlook = SpcOutlook {
            product: product.to_owned(),
            valid_time: Some(sharpmod_weather::format_rfc3339_utc(when)),
            outlook: layer.map(|layer| build_outlook_dto(&layer, when, day.is_some(), discussion)),
        };
        outlook
            .validate()
            .map_err(|reason| rejected(&context, "outlooks.spc", reason))?;
        Ok(outlook)
    }

    /// Read the WPC Excessive Rainfall or Winter Weather Outlook by valid time or issuance day.
    pub async fn wpc_outlook(
        &self,
        valid_time: &str,
        day: Option<u8>,
        product: Option<&str>,
    ) -> Result<SpcOutlook, BackendError> {
        let product = product.unwrap_or("ero");
        let winter = sharpmod_weather::wpc_winter_outlook::winter_product_spec(product).is_some();
        let label = if winter {
            "WPC winter weather outlook"
        } else {
            "WPC excessive rainfall outlook"
        };
        let context = context(OP_WPC_OUTLOOK, label);
        if product != "ero" && !winter {
            return Err(invalid(&context, "product is not a supported WPC outlook"));
        }
        if !time_ok(valid_time) {
            return Err(invalid(&context, "validTime must be an RFC 3339 time"));
        }
        let when = OffsetDateTime::parse(valid_time, &Rfc3339)
            .map_err(|_| invalid(&context, "validTime must be an RFC 3339 time"))?;
        if day.is_some_and(|day| !(1..=3).contains(&day)) {
            return Err(invalid(&context, "day must be 1, 2, or 3"));
        }
        let resolved = if winter {
            let client = sharpmod_weather::wpc_winter_outlook::client();
            match day {
                Some(d) => client.fetch_latest(d, product).await,
                None => client
                    .fetch(when, OffsetDateTime::now_utc(), product)
                    .await
                    .map(|opt| opt.map(|layer| (layer, None))),
            }
        } else {
            let client = sharpmod_weather::wpc_outlook::client();
            match day {
                Some(d) => client.fetch_latest(d).await,
                None => client
                    .fetch(when, OffsetDateTime::now_utc())
                    .await
                    .map(|opt| opt.map(|layer| (layer, None))),
            }
        }
        .map_err(|error| BackendError {
            code: ErrorCode::OverlayFetchFailed,
            message: format!("The WPC outlook could not be read: {error}."),
            retryable: true,
            context: Some(Box::new(context.clone())),
            details: None,
        })?;
        let outlook = SpcOutlook {
            product: product.to_owned(),
            valid_time: Some(sharpmod_weather::format_rfc3339_utc(when)),
            outlook: resolved
                .map(|(layer, disc)| build_outlook_dto(&layer, when, day.is_some(), disc)),
        };
        outlook
            .validate()
            .map_err(|reason| rejected(&context, "outlooks.wpc", reason))?;
        Ok(outlook)
    }
}
