//! Zero-DOM stage-1 envelope validation and stage-2 typed payload decoding.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

use serde::de::{
    self, DeserializeOwned, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor,
};
use serde::Deserialize;
use serde_json::value::RawValue;

use super::{CorruptFrame, Envelope, RawPayload, MAX_FRAME_BYTES, MAX_REQUEST_ID};

/// `serde_json` permits 127 nested containers total (failing on the 128th);
/// the outer envelope object consumes 1 level, leaving 126 payload levels.
const MAX_PAYLOAD_DEPTH: u8 = 126;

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
    Ok(start..end)
}

/// Validates JSON string escapes (including UTF-16 surrogate pairs), numeric
/// ranges (`i64`/`u64`/`f64`), and container recursion depth without allocating
/// a `serde_json::Value` DOM or copying unescaped strings.
#[derive(Clone, Copy)]
struct ValidatedJsonSkip {
    depth: u8,
}

impl<'de> DeserializeSeed<'de> for ValidatedJsonSkip {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ValidatedJsonSkip {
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

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
        Ok(())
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

    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let next_depth = self.depth + 1;
        if next_depth > MAX_PAYLOAD_DEPTH {
            return Err(de::Error::custom("recursion limit exceeded"));
        }
        let child = ValidatedJsonSkip { depth: next_depth };
        while seq.next_element_seed(child)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let next_depth = self.depth + 1;
        if next_depth > MAX_PAYLOAD_DEPTH {
            return Err(de::Error::custom("recursion limit exceeded"));
        }
        let child = ValidatedJsonSkip { depth: next_depth };
        while map.next_entry_seed(child, child)?.is_some() {}
        Ok(())
    }
}

fn validate_raw_json(slice: &str) -> Result<(), serde_json::Error> {
    let mut de = serde_json::Deserializer::from_str(slice);
    ValidatedJsonSkip { depth: 0 }.deserialize(&mut de)?;
    de.end()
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
                        "id" => {
                            let raw: &'de RawValue = map.next_value()?;
                            validate_raw_json(raw.get()).map_err(de::Error::custom)?;
                            id = Some(raw);
                        }
                        "result" => {
                            let raw: &'de RawValue = map.next_value()?;
                            validate_raw_json(raw.get()).map_err(de::Error::custom)?;
                            result = Some(raw);
                        }
                        "error" => {
                            let raw: &'de RawValue = map.next_value()?;
                            validate_raw_json(raw.get()).map_err(de::Error::custom)?;
                            error = Some(raw);
                        }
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
