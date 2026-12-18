//! Zero-DOM stage-1 envelope validation and stage-2 typed payload decoding.

use std::fmt;
use std::ops::Range;

use serde::de::{
    self, DeserializeOwned, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor,
};
use serde::Deserialize;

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

struct ValidatedValue;

impl<'de> Deserialize<'de> for ValidatedValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        ValidatedJsonSkip { depth: 0 }.deserialize(deserializer)?;
        Ok(ValidatedValue)
    }
}

#[derive(Clone, Copy)]
enum EnvelopeKey {
    Id,
    Result,
    Error,
}

impl<'de> Deserialize<'de> for EnvelopeKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor;

        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = EnvelopeKey;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a key")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                match v {
                    "id" => Ok(EnvelopeKey::Id),
                    "result" => Ok(EnvelopeKey::Result),
                    "error" => Ok(EnvelopeKey::Error),
                    other => Err(de::Error::custom(format!(
                        "unexpected envelope key {other:?}"
                    ))),
                }
            }
        }

        deserializer.deserialize_str(KeyVisitor)
    }
}

fn not_json_object(detail: impl fmt::Display) -> CorruptFrame {
    CorruptFrame(format!("not a JSON object: {detail}"))
}

fn next_stream_token<'de, T: Deserialize<'de>>(
    slice: &'de str,
    label: &str,
) -> Result<(T, usize), CorruptFrame> {
    let mut stream = serde_json::Deserializer::from_str(slice).into_iter::<T>();
    match stream.next() {
        Some(Ok(val)) => Ok((val, stream.byte_offset())),
        Some(Err(e)) => Err(not_json_object(e)),
        None => Err(not_json_object(format_args!(
            "EOF while parsing envelope {label}"
        ))),
    }
}

fn skip_json_ws(bytes: &[u8], pos: &mut usize) {
    while matches!(bytes.get(*pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        *pos += 1;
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
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    skip_json_ws(bytes, &mut pos);
    if bytes.get(pos) != Some(&b'{') {
        return Err(not_json_object("expected `{`"));
    }
    pos += 1;
    skip_json_ws(bytes, &mut pos);

    let mut id: Option<Range<usize>> = None;
    let mut result: Option<Range<usize>> = None;
    let mut error: Option<Range<usize>> = None;

    if bytes.get(pos) == Some(&b'}') {
        pos += 1;
    } else {
        loop {
            skip_json_ws(bytes, &mut pos);
            if bytes.get(pos) != Some(&b'"') {
                return Err(not_json_object(format_args!(
                    "expected envelope key string at byte {pos}"
                )));
            }
            let (key, key_len) = next_stream_token::<EnvelopeKey>(&text[pos..], "key")?;
            pos += key_len;

            skip_json_ws(bytes, &mut pos);
            if bytes.get(pos) != Some(&b':') {
                return Err(not_json_object(format_args!("expected `:` at byte {pos}")));
            }
            pos += 1;
            skip_json_ws(bytes, &mut pos);
            if pos >= text.len() {
                return Err(not_json_object("EOF while parsing envelope value"));
            }

            let val_start = pos;
            let (ValidatedValue, consumed) =
                next_stream_token::<ValidatedValue>(&text[val_start..], "value")?;
            if consumed == 0 || !text.is_char_boundary(val_start + consumed) {
                return Err(not_json_object("invalid envelope value span"));
            }
            pos = val_start + consumed;
            let span = val_start..pos;
            match key {
                EnvelopeKey::Id => id = Some(span),
                EnvelopeKey::Result => result = Some(span),
                EnvelopeKey::Error => error = Some(span),
            }

            skip_json_ws(bytes, &mut pos);
            match bytes.get(pos) {
                Some(&b',') => pos += 1,
                Some(&b'}') => {
                    pos += 1;
                    break;
                }
                Some(_) => {
                    return Err(not_json_object(format_args!(
                        "expected `,` or `}}` at byte {pos}"
                    )));
                }
                None => return Err(not_json_object("EOF while parsing an object")),
            }
        }
    }

    skip_json_ws(bytes, &mut pos);
    if pos != text.len() {
        return Err(not_json_object(format_args!(
            "trailing characters at byte {pos}"
        )));
    }

    let present =
        usize::from(id.is_some()) + usize::from(result.is_some()) + usize::from(error.is_some());

    if present != 2 || id.is_none() {
        let mut keys: Vec<&str> = Vec::with_capacity(present);
        if error.is_some() {
            keys.push("error");
        }
        if id.is_some() {
            keys.push("id");
        }
        if result.is_some() {
            keys.push("result");
        }
        return Err(CorruptFrame(format!("envelope keys are {keys:?}")));
    }

    let id_range = id.expect("checked is_some");
    let id_raw = &text[id_range];

    if let Some(range) = result {
        let id = parse_frame_id(id_raw).ok_or_else(|| {
            CorruptFrame(format!("result frame with id {}", preview_token(id_raw)))
        })?;
        return Ok(ValidatedSpan::Result { id, range });
    }
    if let Some(range) = error {
        if id_raw == "null" {
            return Ok(ValidatedSpan::Error { id: None, range });
        }
        let id = parse_frame_id(id_raw).ok_or_else(|| {
            CorruptFrame(format!("error frame with id {}", preview_token(id_raw)))
        })?;
        return Ok(ValidatedSpan::Error {
            id: Some(id),
            range,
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
