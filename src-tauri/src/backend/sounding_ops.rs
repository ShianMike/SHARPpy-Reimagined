//! Sounding and forecast-model operations served by the Python bridge.
//! The frontend sees operation names, so providers can move to Rust later.
//!
//! | Operation | Bridge method | Deadline |
//! |---|---|---|
//! | `get_model_catalog` | `models.catalog`, cached 10 min | 30 s |
//! | `open_sounding` | `soundings.open_observed` / `open_model` / `open_era5` / `open_file` | 90 / 300 / 300 / 60 s |
//! | `get_sounding_analysis` | `soundings.analysis` | 60 s |
//! | `render_sounding` | `soundings.render` (the Qt render worker) | 200 s |

use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::backend::convert::decode_standard_base64;
use crate::backend::router::Router;
use crate::dto::analysis::SoundingAnalysis;
use crate::dto::checks::check_text;
use crate::dto::models::{ModelCatalog, ModelStatus};
use crate::dto::sounding_progress::SoundingProgress;
use crate::dto::soundings::{
    BorrowedRenderResult, ImageMode, OpenSoundingRequest, RenderParcel, SoundingColorStyle,
    SoundingSummary,
};
use crate::dto::wrf::WrfFile;
use crate::error::{BackendError, BridgeFailure, ErrorCode, ErrorContext, PYTHON_PROVIDER};
use crate::python::protocol::{decode_payload_borrowed, RawPayload};

pub const OP_MODELS: &str = "get_model_catalog";
pub const OP_OPEN: &str = "open_sounding";
pub const OP_ANALYSIS: &str = "get_sounding_analysis";
pub const OP_RENDER: &str = "render_sounding";

const MODELS_TIMEOUT: Duration = Duration::from_secs(30);
const MODELS_TTL: Duration = Duration::from_secs(600);
const OPEN_OBSERVED_TIMEOUT: Duration = Duration::from_secs(90);
const OPEN_MODEL_TIMEOUT: Duration = Duration::from_secs(300);
const OPEN_FILE_TIMEOUT: Duration = Duration::from_secs(60);
const ANALYSIS_TIMEOUT: Duration = Duration::from_secs(60);
const RENDER_TIMEOUT: Duration = Duration::from_secs(200);
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub(crate) fn invalid(context: &ErrorContext, reason: &str) -> BackendError {
    BackendError {
        code: ErrorCode::InvalidArgument,
        message: format!("The request was not valid: {reason}."),
        retryable: false,
        context: Some(Box::new(context.clone())),
        details: None,
    }
}

pub(crate) fn rejected(context: &ErrorContext, method: &str, reason: String) -> BackendError {
    log::error!("bridge {method}: result rejected: {reason}");
    BridgeFailure::Protocol {
        reason: format!("{method} result rejected: {reason}"),
        details: None,
    }
    .into_backend_error(context)
}

/// Sounding ids are the bridge's 16 hex digits; anything else never reaches Python.
pub(crate) fn sounding_id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

const BAD_ID: &str = "soundingId must be 1 to 64 letters or digits";

impl Router {
    pub(crate) async fn call_with<R>(
        &self,
        context: &ErrorContext,
        method: &str,
        params: Value,
        limit: Duration,
        decode: impl FnOnce(&RawPayload) -> Result<R, String>,
    ) -> Result<R, BackendError> {
        self.supervisor()
            .request_with(method, params, limit, decode)
            .await
            .map_err(|failure| {
                let error = failure.into_backend_error(context);
                log::log!(
                    if error.is_cancelled() {
                        log::Level::Info
                    } else {
                        log::Level::Warn
                    },
                    "{} {}: {} ({}) details={:?}",
                    context.operation,
                    if error.is_cancelled() {
                        "cancelled"
                    } else {
                        "failed"
                    },
                    error.message,
                    error.code.as_str(),
                    error.details
                );
                error
            })
    }

    pub(crate) async fn call<T: DeserializeOwned>(
        &self,
        context: &ErrorContext,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<T, BackendError> {
        self.call_with(context, method, params, limit, |raw| {
            decode_payload_borrowed(raw)
        })
        .await
    }

    /// The forecast models that can produce a point sounding, with recent runs.
    pub async fn model_catalog(&self) -> Result<Arc<ModelCatalog>, BackendError> {
        {
            let cached = self.models.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, catalog)) = cached.as_ref() {
                if at.elapsed() < MODELS_TTL {
                    return Ok(Arc::clone(catalog));
                }
            }
        }
        let context = ErrorContext::new(
            OP_MODELS,
            Some(PYTHON_PROVIDER),
            Some("forecast model catalogue"),
        );
        let catalog: ModelCatalog = self
            .call(&context, "models.catalog", json!({}), MODELS_TIMEOUT)
            .await?;
        catalog
            .validate()
            .map_err(|reason| rejected(&context, "models.catalog", reason))?;
        let catalog = Arc::new(catalog);
        *self.models.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Instant::now(), Arc::clone(&catalog)));
        Ok(catalog)
    }

    pub async fn model_status(
        &self,
        model: &str,
        run_time: &str,
        forecast_hour: u32,
    ) -> Result<ModelStatus, BackendError> {
        let context = ErrorContext::new("get_model_status", Some(PYTHON_PROVIDER), Some(model));
        check_text("model", model, 1, 40)
            .and_then(|()| check_text("runTime", run_time, 1, 40))
            .map_err(|reason| invalid(&context, &reason))?;
        if forecast_hour > 1000 {
            return Err(invalid(&context, "forecastHour is out of range"));
        }
        let status: ModelStatus = self
            .call(
                &context,
                "models.status",
                json!({"model": model, "run_time": run_time, "forecast_hour": forecast_hour}),
                Duration::from_secs(30),
            )
            .await?;
        status
            .validate()
            .map_err(|reason| rejected(&context, "models.status", reason))?;
        if status.model != model
            || status.run_time != run_time
            || status.forecast_hour != forecast_hour
        {
            return Err(rejected(
                &context,
                "models.status",
                "response does not match the requested cycle".into(),
            ));
        }
        Ok(status)
    }

    /// Fetches, extracts, or decodes one sounding and keeps it open in the bridge.
    pub async fn inspect_wrf(&self, file_path: &str) -> Result<WrfFile, BackendError> {
        let context = ErrorContext::new("inspect_wrf", Some(PYTHON_PROVIDER), Some(file_path));
        check_text("filePath", file_path, 1, 4096).map_err(|reason| invalid(&context, &reason))?;
        if !std::path::Path::new(file_path).is_absolute() {
            return Err(invalid(&context, "filePath must be absolute"));
        }
        let result: WrfFile = self
            .call(
                &context,
                "soundings.inspect_wrf",
                json!({ "file_path": file_path }),
                OPEN_FILE_TIMEOUT,
            )
            .await?;
        result
            .validate()
            .map_err(|reason| rejected(&context, "soundings.inspect_wrf", reason))?;
        Ok(result)
    }

    pub async fn open_sounding(
        &self,
        request: OpenSoundingRequest,
        progress_id: Option<&str>,
        request_id: Option<&str>,
    ) -> Result<SoundingSummary, BackendError> {
        let resource = request.resource();
        let context = ErrorContext::new(OP_OPEN, Some(PYTHON_PROVIDER), Some(&resource));
        request
            .validate()
            .map_err(|reason| invalid(&context, &reason))?;
        let limit = match request {
            OpenSoundingRequest::Observed { .. } => OPEN_OBSERVED_TIMEOUT,
            OpenSoundingRequest::Model { .. } | OpenSoundingRequest::Era5 { .. } => {
                OPEN_MODEL_TIMEOUT
            }
            OpenSoundingRequest::File { .. } => OPEN_FILE_TIMEOUT,
            OpenSoundingRequest::Wrf { .. } => OPEN_MODEL_TIMEOUT,
        };
        let (method, mut params) = request.bridge_call();
        if let Some(id) = request_id {
            params["request_id"] = json!(id);
        }
        if let Some(id) = progress_id {
            if !sounding_id_ok(id) || method != "soundings.open_model" {
                return Err(invalid(
                    &context,
                    "progressId requires a model request and 1 to 64 letters or digits",
                ));
            }
            params["progress_id"] = json!(id);
        }
        let summary: SoundingSummary = self.call(&context, method, params, limit).await?;
        summary
            .validate()
            .map_err(|reason| rejected(&context, method, reason))?;
        log::info!(
            "{OP_OPEN}: {} ({:?}) as {}",
            summary.title,
            summary.kind,
            summary.sounding_id
        );
        Ok(summary)
    }

    pub async fn sounding_progress(
        &self,
        progress_id: &str,
    ) -> Result<SoundingProgress, BackendError> {
        let context = ErrorContext::new("get_sounding_progress", Some(PYTHON_PROVIDER), None);
        if !sounding_id_ok(progress_id) {
            return Err(invalid(
                &context,
                "progressId must be 1 to 64 letters or digits",
            ));
        }
        let result: SoundingProgress = self
            .call(
                &context,
                "soundings.progress",
                json!({"progress_id": progress_id}),
                Duration::from_secs(5),
            )
            .await?;
        result
            .validate()
            .map_err(|reason| rejected(&context, "soundings.progress", reason))?;
        Ok(result)
    }

    /// Parcels, storm motion, hazard type, and every parameter, from sharpmod.
    pub async fn sounding_analysis(
        &self,
        sounding_id: &str,
    ) -> Result<SoundingAnalysis, BackendError> {
        let context = ErrorContext::new(
            OP_ANALYSIS,
            Some(PYTHON_PROVIDER),
            Some("sounding parameters"),
        );
        if !sounding_id_ok(sounding_id) {
            return Err(invalid(&context, BAD_ID));
        }
        let analysis: SoundingAnalysis = self
            .call(
                &context,
                "soundings.analysis",
                json!({ "sounding_id": sounding_id }),
                ANALYSIS_TIMEOUT,
            )
            .await?;
        analysis
            .validate()
            .map_err(|reason| rejected(&context, "soundings.analysis", reason))?;
        Ok(analysis)
    }

    /// The edited PNG and hit targets, or a wind measurement for animation.
    pub async fn render_sounding_view(
        &self,
        sounding_id: &str,
        parcel: RenderParcel,
        image_mode: ImageMode,
        view: Value,
        color_style: SoundingColorStyle,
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
        let measure_wind = view.get("measureWind").and_then(Value::as_bool) == Some(true);
        let result: Value = self
            .call(
                &context,
                "soundings.view",
                json!({
                    "sounding_id": sounding_id, "parcel": parcel.as_str(),
                    "image_mode": image_mode.as_str(), "view": view, "color_style": color_style,
                }),
                RENDER_TIMEOUT,
            )
            .await?;
        if measure_wind {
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
