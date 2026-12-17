//! Bridge protocol version 1: one UTF-8 JSON object per `\n`-terminated line.
//!
//! Decoding has two stages, which is what separates a corrupt stream from a bad
//! payload: [`decode_envelope`] checks the envelope by key presence, and only
//! then is the `result` or `error` value decoded into the method's payload type
//! with [`decode_payload`].

mod decode;
mod encode;
#[cfg(test)]
mod tests;

use std::fmt;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::dto::health::{ActiveBackend, RequestedBackend, ScientificBackendCode};
use crate::error::ErrorCode;

pub use self::decode::{
    decode_envelope, decode_envelope_owned, decode_payload, decode_payload_borrowed,
};
pub use self::encode::{encode_request, encode_request_ref, read_line, LineRead};

pub const PROTOCOL_VERSION: u32 = 1;
/// Frame cap in bytes, excluding the terminator, in both directions.
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_REQUEST_ID: u64 = (1 << 53) - 1;

/// The codes a Python error frame may carry (DESIGN-contracts C6, plus soundings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BridgeErrorCode {
    MethodNotFound,
    InvalidArgument,
    BridgeProtocol,
    CatalogUnavailable,
    StationListUnavailable,
    Internal,
    SoundingUnavailable,
    SoundingFetchFailed,
    SoundingInvalid,
    SoundingNotFound,
    RenderFailed,
    FieldUnavailable,
    FieldFetchFailed,
    OverlayFetchFailed,
}

impl BridgeErrorCode {
    pub const ALL: [BridgeErrorCode; 14] = [
        BridgeErrorCode::MethodNotFound,
        BridgeErrorCode::InvalidArgument,
        BridgeErrorCode::BridgeProtocol,
        BridgeErrorCode::CatalogUnavailable,
        BridgeErrorCode::StationListUnavailable,
        BridgeErrorCode::Internal,
        BridgeErrorCode::SoundingUnavailable,
        BridgeErrorCode::SoundingFetchFailed,
        BridgeErrorCode::SoundingInvalid,
        BridgeErrorCode::SoundingNotFound,
        BridgeErrorCode::RenderFailed,
        BridgeErrorCode::FieldUnavailable,
        BridgeErrorCode::FieldFetchFailed,
        BridgeErrorCode::OverlayFetchFailed,
    ];

    pub fn to_error_code(self) -> ErrorCode {
        match self {
            BridgeErrorCode::MethodNotFound => ErrorCode::MethodNotFound,
            BridgeErrorCode::InvalidArgument => ErrorCode::InvalidArgument,
            BridgeErrorCode::BridgeProtocol => ErrorCode::BridgeProtocol,
            BridgeErrorCode::CatalogUnavailable => ErrorCode::CatalogUnavailable,
            BridgeErrorCode::StationListUnavailable => ErrorCode::StationListUnavailable,
            BridgeErrorCode::Internal => ErrorCode::Internal,
            BridgeErrorCode::SoundingUnavailable => ErrorCode::SoundingUnavailable,
            BridgeErrorCode::SoundingFetchFailed => ErrorCode::SoundingFetchFailed,
            BridgeErrorCode::SoundingInvalid => ErrorCode::SoundingInvalid,
            BridgeErrorCode::SoundingNotFound => ErrorCode::SoundingNotFound,
            BridgeErrorCode::RenderFailed => ErrorCode::RenderFailed,
            BridgeErrorCode::FieldUnavailable => ErrorCode::FieldUnavailable,
            BridgeErrorCode::FieldFetchFailed => ErrorCode::FieldFetchFailed,
            BridgeErrorCode::OverlayFetchFailed => ErrorCode::OverlayFetchFailed,
        }
    }
}

/// `hello` result: version facts, also the liveness ping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelloResult {
    pub protocol_version: u32,
    pub sharpmod_version: String,
    pub python_version: String,
    pub python_executable: String,
    /// `os.getpid()` of the interpreter itself.
    pub pid: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthResult {
    pub scientific_backend: BridgeScientificBackend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase", deny_unknown_fields)]
pub enum BridgeScientificBackend {
    Ok {
        requested_backend: RequestedBackend,
        active_backend: ActiveBackend,
        rust_installed: bool,
        rust_version: Option<String>,
        fallback_reason: Option<String>,
    },
    Unavailable {
        code: ScientificBackendCode,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeStation {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub src: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeOrigin {
    Bundled,
    SeedFallback,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogResult {
    pub stations: Vec<BridgeStation>,
    pub origin: BridgeOrigin,
    pub dropped_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShutdownResult {
    pub ok: bool,
}

/// The value of an error frame's `error` key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorPayload {
    pub code: BridgeErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "sharpmod_weather::bridge_cache::deserialize_literal_opt_json_map"
    )]
    pub details: Option<Map<String, Value>>,
}

/// Validated raw UTF-8 JSON slice of a frame's `result` or `error` field.
///
/// Retains the frame buffer read from stdout with a byte range so stage-1
/// envelope validation allocates zero `serde_json::Value` DOM nodes before
/// [`decode_payload`] deserializes directly into the target DTO.
#[derive(Debug, Clone)]
pub struct RawPayload {
    buf: String,
    range: Range<usize>,
}

impl RawPayload {
    pub fn from_string(text: String) -> Self {
        let len = text.len();
        Self {
            buf: text,
            range: 0..len,
        }
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.buf[self.range.clone()]
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        self.as_str().as_bytes()
    }
}

impl PartialEq for RawPayload {
    fn eq(&self, other: &Self) -> bool {
        if self.as_str() == other.as_str() {
            return true;
        }
        match (
            sharpmod_weather::bridge_cache::deserialize_literal_json_str(self.as_str()),
            sharpmod_weather::bridge_cache::deserialize_literal_json_str(other.as_str()),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for RawPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A response envelope that passed the first decoding stage.
#[derive(Debug, Clone, PartialEq)]
pub enum Envelope {
    Result {
        id: u64,
        result: RawPayload,
    },
    /// `id` is `None` when Python could not parse a request frame.
    Error {
        id: Option<u64>,
        error: RawPayload,
    },
}

/// A line that is not a valid envelope: the stream itself is corrupt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorruptFrame(pub String);
