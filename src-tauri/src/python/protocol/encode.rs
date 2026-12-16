//! Bounded single-line request encoding and `\n`-delimited stdout line reading.

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

use super::MAX_FRAME_BYTES;

#[derive(Serialize)]
struct OutboundRequest<'a> {
    id: u64,
    method: &'a str,
    params: &'a Value,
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

/// Serializes one compact single-line request frame by reference without
/// constructing an intermediate `Value` map.
pub fn encode_request_ref(id: u64, method: &str, params: &Value) -> Result<Vec<u8>, String> {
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
