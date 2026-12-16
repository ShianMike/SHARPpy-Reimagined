//! Bridge protocol version 1: one UTF-8 JSON object per `\n`-terminated line.
//!
//! Decoding has two stages, which is what separates a corrupt stream from a bad
//! payload: [`decode_envelope`] checks the envelope by key presence, and only
//! then is the `result` or `error` value decoded into the method's payload type
//! with [`decode_payload`].

use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

use crate::dto::health::{ActiveBackend, RequestedBackend, ScientificBackendCode};
use crate::error::ErrorCode;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
            serde_json::from_str::<Value>(self.as_str()),
            serde_json::from_str::<Value>(other.as_str()),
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

fn strip_terminator(mut line: &[u8]) -> &[u8] {
    if let Some(rest) = line.strip_suffix(b"\n") {
        line = rest;
    }
    line.strip_suffix(b"\r").unwrap_or(line)
}

fn strip_terminator_in_place(line: &mut Vec<u8>) {
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
}

fn parse_frame_id(raw: &str) -> Option<u64> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if raw.len() > 1 && raw.starts_with('0') {
        return None;
    }
    raw.parse::<u64>()
        .ok()
        .filter(|id| (1..=MAX_REQUEST_ID).contains(id))
}

fn preview_token(raw: &str) -> &str {
    if raw.len() <= 64 {
        return raw;
    }
    let mut end = 64;
    while !raw.is_char_boundary(end) {
        end -= 1;
    }
    &raw[..end]
}

fn subslice_range(parent: &str, child: &str) -> Result<Range<usize>, CorruptFrame> {
    let parent_range = parent.as_bytes().as_ptr_range();
    let child_bytes = child.as_bytes();
    let child_range = child_bytes.as_ptr_range();
    if child_range.start < parent_range.start || child_range.end > parent_range.end {
        return Err(CorruptFrame(
            "payload slice lies outside frame buffer".to_owned(),
        ));
    }
    let start = (child_range.start as usize) - (parent_range.start as usize);
    let end = start + child_bytes.len();
    if !parent.is_char_boundary(start) || !parent.is_char_boundary(end) {
        return Err(CorruptFrame(
            "payload slice is not on UTF-8 boundaries".to_owned(),
        ));
    }
    if !within_recursion_limit(child_bytes) {
        return Err(CorruptFrame(
            "not a JSON object: recursion limit exceeded".to_owned(),
        ));
    }
    Ok(start..end)
}

/// Enforces `serde_json`'s 128-level container recursion limit inside the outer
/// envelope map (which consumes 1 level, leaving 126 nested `{`/`[` containers).
fn within_recursion_limit(raw: &[u8]) -> bool {
    const MAX_INNER_DEPTH: usize = 126;
    let mut depth = 0usize;
    let mut i = 0;
    while i < raw.len() {
        i = skip_plain_json_bytes(raw, i);
        if i >= raw.len() {
            break;
        }
        match raw[i] {
            b'"' => {
                i = skip_json_string(raw, i + 1);
            }
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_INNER_DEPTH {
                    return false;
                }
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ => i += 1,
        }
    }
    true
}

#[inline]
fn has_zero_byte(x: u64) -> bool {
    (x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080) != 0
}

#[inline]
fn skip_json_string(raw: &[u8], mut i: usize) -> usize {
    const Q: u64 = 0x2222_2222_2222_2222;
    const B: u64 = 0x5c5c_5c5c_5c5c_5c5c;
    loop {
        while i + 32 <= raw.len() {
            let w0 = u64::from_le_bytes(raw[i..i + 8].try_into().unwrap());
            let w1 = u64::from_le_bytes(raw[i + 8..i + 16].try_into().unwrap());
            let w2 = u64::from_le_bytes(raw[i + 16..i + 24].try_into().unwrap());
            let w3 = u64::from_le_bytes(raw[i + 24..i + 32].try_into().unwrap());
            if !has_zero_byte(w0 ^ Q)
                && !has_zero_byte(w0 ^ B)
                && !has_zero_byte(w1 ^ Q)
                && !has_zero_byte(w1 ^ B)
                && !has_zero_byte(w2 ^ Q)
                && !has_zero_byte(w2 ^ B)
                && !has_zero_byte(w3 ^ Q)
                && !has_zero_byte(w3 ^ B)
            {
                i += 32;
                continue;
            }
            break;
        }
        while i + 8 <= raw.len() {
            let w = u64::from_le_bytes(raw[i..i + 8].try_into().unwrap());
            if !has_zero_byte(w ^ Q) && !has_zero_byte(w ^ B) {
                i += 8;
                continue;
            }
            break;
        }
        while i < raw.len() {
            match raw[i] {
                b'\\' => {
                    i = i.saturating_add(2);
                    break;
                }
                b'"' => return i + 1,
                _ => i += 1,
            }
        }
        if i >= raw.len() {
            return raw.len();
        }
    }
}

#[inline]
fn skip_plain_json_bytes(raw: &[u8], mut i: usize) -> usize {
    const Q: u64 = 0x2222_2222_2222_2222;
    while i + 8 <= raw.len() {
        let w = u64::from_le_bytes(raw[i..i + 8].try_into().unwrap());
        // Every byte < 0x5B ('[') and != 0x22 ('"') cannot be '"', '[', ']', '{', or '}'.
        // Notice: for ASCII bytes (high bit 0), `byte >= 0x5B` iff `(byte + (0x80 - 0x5B)) & 0x80 != 0`.
        let ge_bracket = w.wrapping_add(0x2525_2525_2525_2525) & 0x8080_8080_8080_8080;
        if (w & 0x8080_8080_8080_8080) == 0 && ge_bracket == 0 && !has_zero_byte(w ^ Q) {
            i += 8;
            continue;
        }
        break;
    }
    while i < raw.len() && !matches!(raw[i], b'"' | b'{' | b'[' | b'}' | b']') {
        i += 1;
    }
    i
}

struct BorrowedEnvelope<'a> {
    id: Option<&'a RawValue>,
    result: Option<&'a RawValue>,
    error: Option<&'a RawValue>,
}

impl<'de> Deserialize<'de> for BorrowedEnvelope<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = BorrowedEnvelope<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut id: Option<&'de RawValue> = None;
                let mut result: Option<&'de RawValue> = None;
                let mut error: Option<&'de RawValue> = None;

                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "id" => id = Some(map.next_value()?),
                        "result" => result = Some(map.next_value()?),
                        "error" => error = Some(map.next_value()?),
                        other => {
                            return Err(de::Error::custom(format!(
                                "unexpected envelope key {other:?}"
                            )));
                        }
                    }
                }
                Ok(BorrowedEnvelope { id, result, error })
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut _seq: A) -> Result<Self::Value, A::Error> {
                Err(de::Error::invalid_type(de::Unexpected::Seq, &self))
            }
        }
        deserializer.deserialize_map(V)
    }
}

enum ValidatedSpan {
    Result {
        id: u64,
        range: Range<usize>,
    },
    Error {
        id: Option<u64>,
        range: Range<usize>,
    },
}

fn validate_envelope_str(text: &str) -> Result<ValidatedSpan, CorruptFrame> {
    let parsed: BorrowedEnvelope<'_> =
        serde_json::from_str(text).map_err(|e| CorruptFrame(format!("not a JSON object: {e}")))?;

    let present = usize::from(parsed.id.is_some())
        + usize::from(parsed.result.is_some())
        + usize::from(parsed.error.is_some());

    if present != 2 || parsed.id.is_none() {
        let mut keys: Vec<&str> = Vec::with_capacity(present);
        if parsed.error.is_some() {
            keys.push("error");
        }
        if parsed.id.is_some() {
            keys.push("id");
        }
        if parsed.result.is_some() {
            keys.push("result");
        }
        return Err(CorruptFrame(format!("envelope keys are {keys:?}")));
    }

    let id_raw = parsed.id.expect("checked is_some").get();

    if let Some(result_raw) = parsed.result {
        let id = parse_frame_id(id_raw).ok_or_else(|| {
            CorruptFrame(format!("result frame with id {}", preview_token(id_raw)))
        })?;
        return Ok(ValidatedSpan::Result {
            id,
            range: subslice_range(text, result_raw.get())?,
        });
    }
    if let Some(error_raw) = parsed.error {
        if id_raw == "null" {
            return Ok(ValidatedSpan::Error {
                id: None,
                range: subslice_range(text, error_raw.get())?,
            });
        }
        let id = parse_frame_id(id_raw).ok_or_else(|| {
            CorruptFrame(format!("error frame with id {}", preview_token(id_raw)))
        })?;
        return Ok(ValidatedSpan::Error {
            id: Some(id),
            range: subslice_range(text, error_raw.get())?,
        });
    }
    Err(CorruptFrame(
        "envelope has neither result nor error".to_owned(),
    ))
}

/// Zero-copy owned variant of [`decode_envelope`] used by the stdout reader task.
pub fn decode_envelope_owned(mut line: Vec<u8>) -> Result<Envelope, CorruptFrame> {
    strip_terminator_in_place(&mut line);
    if line.len() > MAX_FRAME_BYTES {
        return Err(CorruptFrame(format!(
            "frame of {} bytes exceeds the cap",
            line.len()
        )));
    }
    let text =
        String::from_utf8(line).map_err(|e| CorruptFrame(format!("not a JSON object: {e}")))?;
    let compact = |buf: String, range: Range<usize>| -> RawPayload {
        if buf.capacity() > 64 * 1024 && range.len().saturating_mul(4) < buf.capacity() {
            RawPayload::from_string(buf[range].to_owned())
        } else {
            RawPayload { buf, range }
        }
    };
    match validate_envelope_str(&text)? {
        ValidatedSpan::Result { id, range } => Ok(Envelope::Result {
            id,
            result: compact(text, range),
        }),
        ValidatedSpan::Error { id, range } => Ok(Envelope::Error {
            id,
            error: compact(text, range),
        }),
    }
}

/// First decoding stage: a JSON object that is exactly `{id, result}` or `{id, error}`.
pub fn decode_envelope(line: &[u8]) -> Result<Envelope, CorruptFrame> {
    let line = strip_terminator(line);
    if line.len() > MAX_FRAME_BYTES {
        return Err(CorruptFrame(format!(
            "frame of {} bytes exceeds the cap",
            line.len()
        )));
    }
    let text =
        std::str::from_utf8(line).map_err(|e| CorruptFrame(format!("not a JSON object: {e}")))?;
    match validate_envelope_str(text)? {
        ValidatedSpan::Result { id, range } => Ok(Envelope::Result {
            id,
            result: RawPayload::from_string(text[range].to_owned()),
        }),
        ValidatedSpan::Error { id, range } => Ok(Envelope::Error {
            id,
            error: RawPayload::from_string(text[range].to_owned()),
        }),
    }
}

/// Second decoding stage (borrowed view): borrows string slices directly from
/// [`RawPayload`] without allocating intermediate owned `String` copies.
pub fn decode_payload_borrowed<'a, T: Deserialize<'a>>(
    payload: &'a RawPayload,
) -> Result<T, String> {
    serde_json::from_str(payload.as_str()).map_err(|e| e.to_string())
}

/// Second decoding stage: the payload of one method.
pub fn decode_payload<T: DeserializeOwned>(payload: RawPayload) -> Result<T, String> {
    decode_payload_borrowed(&payload)
}

#[derive(Serialize)]
struct OutboundRequest<'a, P: ?Sized> {
    id: u64,
    method: &'a str,
    params: &'a P,
}

struct CappedVec {
    buf: Vec<u8>,
    overflowed: bool,
}

impl std::io::Write for CappedVec {
    fn write(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        if self.buf.len().saturating_add(chunk.len()) > MAX_FRAME_BYTES {
            self.overflowed = true;
            return Err(std::io::Error::other(
                "request frame exceeds the 8 MiB limit",
            ));
        }
        self.buf.extend_from_slice(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Serializes one request frame by reference without constructing an intermediate `Value` map.
pub fn encode_request_ref<P: Serialize + ?Sized>(
    id: u64,
    method: &str,
    params: &P,
) -> Result<Vec<u8>, String> {
    let mut writer = CappedVec {
        buf: Vec::with_capacity(64 + method.len()),
        overflowed: false,
    };
    if let Err(error) = serde_json::to_writer(&mut writer, &OutboundRequest { id, method, params })
    {
        if writer.overflowed {
            return Err("request frame exceeds the 8 MiB limit".into());
        }
        return Err(error.to_string());
    }
    writer.buf.push(b'\n');
    Ok(writer.buf)
}

/// Serializes one request frame, including its `\n` terminator.
pub fn encode_request(id: u64, method: &str, params: Value) -> Result<Vec<u8>, String> {
    encode_request_ref(id, method, &params)
}

/// One read from the child's stdout.
#[derive(Debug, PartialEq, Eq)]
pub enum LineRead {
    Line(Vec<u8>),
    /// More than the cap arrived without a newline; the stream is corrupt.
    Oversized,
    /// End of stream (a trailing partial line is discarded).
    Eof,
}

/// Reads one `\n`-terminated line, never buffering more than the cap plus `\r\n`.
pub async fn read_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> std::io::Result<LineRead> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(LineRead::Eof);
        }
        if let Some(end) = available.iter().position(|b| *b == b'\n') {
            line.extend_from_slice(&available[..=end]);
            reader.consume(end + 1);
            return Ok(LineRead::Line(line));
        }
        let taken = available.len();
        line.extend_from_slice(available);
        reader.consume(taken);
        if line.len() > MAX_FRAME_BYTES + 1 {
            return Ok(LineRead::Oversized);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_classes() {
        let ok = decode_envelope(b"{\"id\":7,\"result\":{}}\r\n").unwrap();
        assert_eq!(
            ok,
            Envelope::Result {
                id: 7,
                result: RawPayload::from_string("{}".to_owned())
            }
        );
        let null = decode_envelope(br#"{"id":null,"error":{"code":"BRIDGE_PROTOCOL"}}"#).unwrap();
        assert!(matches!(null, Envelope::Error { id: None, .. }));
        for bad in [
            &b"not json"[..],
            br#"{}"#,
            br#"{"id":1,"result":NaN}"#,
            br#"{"id":1,"result":{},"error":{}}"#,
            br#"{"result":{},"error":{}}"#,
            br#"{"id":0,"result":{}}"#,
            br#"{"id":-1,"result":{}}"#,
            br#"{"id":-0,"result":{}}"#,
            br#"{"id":1.0,"result":{}}"#,
            br#"{"id":1e2,"result":{}}"#,
            br#"{"id":01,"result":{}}"#,
            br#"{"id":9007199254740992,"result":{}}"#,
            br#"{"id":99999999999999999999999999,"result":{}}"#,
            br#"{"id":null,"result":{}}"#,
            br#"{"id":"1","result":{}}"#,
            br#"{"id":1}"#,
            br#"{"id":1,"value":{}}"#,
            br#"{"id":1,"result":{},"extra":1}"#,
            br#"{"id":1,"result":{}} trailing"#,
            b"{\"id\":1,\"result\":\"bad\xffutf8\"}",
            br#"[1]"#,
            b"\xff\xfe",
        ] {
            assert!(
                decode_envelope(bad).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
            assert!(
                decode_envelope_owned(bad.to_vec()).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn owned_envelope_decodes_typed_payloads_escaped_keys_and_compacts_padded_buffers() {
        let spaced =
            b"  { \"\x5cu0069d\" : 9007199254740991 , \"\x5cu0072esult\" : { \"ok\" : true } } \r\n"
                .to_vec();
        let env = decode_envelope_owned(spaced).unwrap();
        match env {
            Envelope::Result { id, result } => {
                assert_eq!(id, MAX_REQUEST_ID);
                let decoded: ShutdownResult = decode_payload(result).unwrap();
                assert!(decoded.ok);
            }
            Envelope::Error { .. } => panic!("expected result envelope"),
        }

        // Deeply nested JSON inside RawValue matches serde_json's exact stage-1 recursion guard.
        for depth in 124..=130 {
            let mut deep = Vec::from(&b"{\"id\":1,\"result\":"[..]);
            deep.extend(std::iter::repeat_n(b'[', depth));
            deep.extend(std::iter::repeat_n(b']', depth));
            deep.push(b'}');
            let dom_ok = serde_json::from_slice::<Map<String, Value>>(&deep).is_ok();
            assert_eq!(decode_envelope(&deep).is_ok(), dom_ok, "depth={depth}");
            assert_eq!(decode_envelope_owned(deep).is_ok(), dom_ok, "depth={depth}");
        }

        // Sparse payload inside a large whitespace-padded buffer compacts instead of retaining capacity.
        let mut padded = Vec::with_capacity(256 * 1024);
        padded.extend_from_slice(br#"{"id":5,"result":{"ok":false}}"#);
        padded.resize(200 * 1024, b' ');
        padded.push(b'\n');
        match decode_envelope_owned(padded).unwrap() {
            Envelope::Result { id, result } => {
                assert_eq!(id, 5);
                assert!(result.buf.capacity() < 1024);
                let decoded: ShutdownResult = decode_payload(result).unwrap();
                assert!(!decoded.ok);
            }
            Envelope::Error { .. } => panic!("expected result envelope"),
        }
    }

    #[test]
    fn oversized_frame_is_corrupt() {
        let mut frame = br#"{"id":1,"result":""#.to_vec();
        frame.resize(MAX_FRAME_BYTES + 1, b'x');
        assert!(decode_envelope(&frame).is_err());
    }

    #[test]
    fn requests_are_compact_lines() {
        let bytes = encode_request(3, "hello", serde_json::json!({"protocol_version": 1})).unwrap();
        assert_eq!(
            bytes,
            b"{\"id\":3,\"method\":\"hello\",\"params\":{\"protocol_version\":1}}\n"
        );
    }

    #[test]
    fn request_limit_counts_serialized_utf8_envelope() {
        let overhead = encode_request(
            1,
            "test",
            serde_json::json!({"name": "雷".repeat(255), "data": ""}),
        )
        .unwrap()
        .len()
            - 1;
        let exact = serde_json::json!({"name": "雷".repeat(255), "data": "x".repeat(MAX_FRAME_BYTES - overhead)});
        assert_eq!(
            encode_request(1, "test", exact).unwrap().len(),
            MAX_FRAME_BYTES + 1
        );
        let oversized = serde_json::json!({"name": "雷".repeat(255), "data": "x".repeat(MAX_FRAME_BYTES - overhead + 1)});
        assert!(encode_request(1, "test", oversized).is_err());
    }

    #[tokio::test]
    async fn line_reader_splits_and_caps() {
        let data = b"{\"a\":1}\r\n{\"b\":2}\npartial".to_vec();
        let mut reader = tokio::io::BufReader::with_capacity(4, &data[..]);
        assert_eq!(
            read_line(&mut reader).await.unwrap(),
            LineRead::Line(b"{\"a\":1}\r\n".to_vec())
        );
        assert_eq!(
            read_line(&mut reader).await.unwrap(),
            LineRead::Line(b"{\"b\":2}\n".to_vec())
        );
        assert_eq!(read_line(&mut reader).await.unwrap(), LineRead::Eof);
        let big = vec![b'x'; MAX_FRAME_BYTES + 8];
        let mut reader = tokio::io::BufReader::new(&big[..]);
        assert_eq!(read_line(&mut reader).await.unwrap(), LineRead::Oversized);
    }
}
