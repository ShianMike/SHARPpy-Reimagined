//! Interactive sounding view and PNG rendering operations served by the Python bridge.

use std::time::Duration;

use serde_json::{json, Value};

use crate::backend::convert::decode_standard_base64;
use crate::backend::router::Router;
use crate::backend::sounding_ops::{invalid, rejected, sounding_id_ok, BAD_ID};
use crate::dto::soundings::{BorrowedRenderResult, ImageMode, RenderParcel, SoundingColorStyle};
use crate::error::{BackendError, ErrorContext, PYTHON_PROVIDER};
use crate::python::protocol::decode_payload_borrowed;

pub const OP_RENDER: &str = "render_sounding";

const RENDER_TIMEOUT: Duration = Duration::from_secs(200);
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

impl Router {
    /// The edited PNG, plot data for a client-side chart, or an animation wind measurement.
    pub async fn render_sounding_view(
        &self,
        sounding_id: &str,
        parcel: RenderParcel,
        image_mode: ImageMode,
        view: Value,
        color_style: SoundingColorStyle,
        request_id: Option<&str>,
    ) -> Result<Value, BackendError> {
        let context = ErrorContext::new(
            "render_sounding_view",
            Some(PYTHON_PROVIDER),
            Some("sounding image"),
        );
        if !sounding_id_ok(sounding_id) || !view.is_object() {
            return Err(invalid(
                &context,
                "A sounding id and view object are required",
            ));
        }
        let data_only = ["measureWind", "profileData"]
            .iter()
            .any(|key| view.get(*key).and_then(Value::as_bool) == Some(true));
        let mut params = json!({
            "sounding_id": sounding_id, "parcel": parcel.as_str(),
            "image_mode": image_mode.as_str(), "view": view, "color_style": color_style,
        });
        if let Some(id) = request_id {
            params["request_id"] = json!(id);
        }
        let result = self
            .call::<sharpmod_weather::bridge_cache::LiteralValue>(
                &context,
                "soundings.view",
                params,
                RENDER_TIMEOUT,
            )
            .await?
            .0;
        if data_only {
            return Ok(result);
        }
        let image = result.get("image").and_then(Value::as_str).unwrap_or("");
        let bytes = decode_standard_base64(image)
            .map_err(|e| rejected(&context, "soundings.view", e.to_string()))?;
        if !bytes.starts_with(PNG_SIGNATURE) {
            return Err(rejected(
                &context,
                "soundings.view",
                "Expected a PNG".to_owned(),
            ));
        }
        Ok(result)
    }

    /// The sounding image as PNG bytes, drawn by sharpmod's renderer.
    pub async fn render_sounding(
        &self,
        sounding_id: &str,
        parcel: RenderParcel,
        image_mode: ImageMode,
        color_style: SoundingColorStyle,
    ) -> Result<Vec<u8>, BackendError> {
        let context = ErrorContext::new(OP_RENDER, Some(PYTHON_PROVIDER), Some("sounding image"));
        if !sounding_id_ok(sounding_id) {
            return Err(invalid(&context, BAD_ID));
        }
        let (meta, bytes_res) = self
            .call_with(
                &context,
                "soundings.render",
                json!({
                    "sounding_id": sounding_id,
                    "parcel": parcel.as_str(),
                    "image_mode": image_mode.as_str(),
                    "color_style": color_style,
                }),
                RENDER_TIMEOUT,
                |raw| {
                    let res: BorrowedRenderResult<'_> = decode_payload_borrowed(raw)?;
                    let decoded = decode_standard_base64(&res.png_base64);
                    Ok((
                        (
                            res.sounding_id,
                            res.parcel,
                            res.image_mode,
                            res.width,
                            res.height,
                            res.byte_length,
                        ),
                        decoded,
                    ))
                },
            )
            .await?;
        let (res_sounding_id, res_parcel, res_image_mode, res_width, res_height, res_byte_length) =
            meta;
        let bytes = bytes_res
            .map_err(|e| rejected(&context, "soundings.render", format!("png_base64: {e}")))?;
        if !bytes.starts_with(PNG_SIGNATURE)
            || u64::try_from(bytes.len()).ok() != Some(res_byte_length)
            || res_sounding_id != sounding_id
        {
            return Err(rejected(
                &context,
                "soundings.render",
                "the image is not the PNG that was described".to_owned(),
            ));
        }
        log::info!(
            "{OP_RENDER}: {sounding_id} {} {} -> {}x{}, {} bytes",
            res_parcel.as_str(),
            res_image_mode.as_str(),
            res_width,
            res_height,
            bytes.len()
        );
        Ok(bytes)
    }
}
