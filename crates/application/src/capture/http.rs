use super::signing::Signer;
use std::{collections::HashMap, io, time::Duration};
use tokio::io::{AsyncBufRead, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use vgc_core::MAX_BYTES;

pub(super) const MAX_HEAD_BYTES: usize = 8192;
pub(super) const MAX_HEADERS: usize = 32;
pub(super) const HEAD_DEADLINE: Duration = Duration::from_secs(5);
const MAX_METHOD_BYTES: usize = 16;
const MAX_TARGET_BYTES: usize = 256;
const DRAIN_DEADLINE: Duration = Duration::from_millis(50);

pub(super) struct Head {
    pub(super) method: String,
    pub(super) path: String,
    headers: HashMap<String, String>,
}

impl Head {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum HeadError {
    Malformed,
    TooLarge,
    Closed,
    TimedOut,
}

pub(super) struct Reply {
    pub(super) status: u16,
    pub(super) origin: Option<String>,
    pub(super) body: String,
    pub(super) signer: Signer,
}

impl Reply {
    pub(super) fn bare(status: u16) -> Self {
        Self {
            status,
            origin: None,
            body: String::new(),
            signer: Signer::Unsigned,
        }
    }
}

pub(super) async fn read_head_within<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    deadline: Duration,
) -> Result<Head, HeadError> {
    tokio::time::timeout(deadline, read_head(reader))
        .await
        .unwrap_or(Err(HeadError::TimedOut))
}

pub(super) async fn read_head<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Head, HeadError> {
    let mut bytes = Vec::with_capacity(512);
    loop {
        if bytes.len() >= MAX_HEAD_BYTES {
            return Err(HeadError::TooLarge);
        }
        let byte = reader.read_u8().await.map_err(|_| HeadError::Closed)?;
        bytes.push(byte);
        if bytes.ends_with(b"\r\n\r\n") {
            return parse_head(&bytes);
        }
    }
}

fn parse_head(bytes: &[u8]) -> Result<Head, HeadError> {
    if !bytes.is_ascii() {
        return Err(HeadError::Malformed);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| HeadError::Malformed)?;
    let mut lines = text.trim_end_matches("\r\n").split("\r\n");
    let request = lines.next().ok_or(HeadError::Malformed)?;
    let parts: Vec<&str> = request.split(' ').collect();
    let [method, path, "HTTP/1.1"] = parts[..] else {
        return Err(HeadError::Malformed);
    };
    if method.is_empty()
        || method.len() > MAX_METHOD_BYTES
        || !method.bytes().all(|byte| byte.is_ascii_uppercase())
        || !path.starts_with('/')
        || path.len() > MAX_TARGET_BYTES
        || path.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(HeadError::Malformed);
    }
    let mut headers = HashMap::new();
    for line in lines {
        if headers.len() >= MAX_HEADERS {
            return Err(HeadError::TooLarge);
        }
        let (name, value) = line.split_once(':').ok_or(HeadError::Malformed)?;
        let value = value.trim_matches([' ', '\t']);
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            || value
                .bytes()
                .any(|byte| byte.is_ascii_control() && byte != b'\t')
            || headers
                .insert(name.to_ascii_lowercase(), value.to_string())
                .is_some()
        {
            return Err(HeadError::Malformed);
        }
    }
    Ok(Head {
        method: method.to_string(),
        path: path.to_string(),
        headers,
    })
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Result",
    }
}

pub(super) async fn write_reply<W: AsyncWrite + Unpin>(
    writer: &mut W,
    reply: &Reply,
) -> io::Result<()> {
    let cors = reply
        .origin
        .as_ref()
        .map(|origin| {
            format!(
                "Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nAccess-Control-Allow-Headers: authorization, content-type\r\nAccess-Control-Allow-Private-Network: true\r\nAccess-Control-Expose-Headers: X-VGC-Signature\r\nVary: Origin\r\n"
            )
        })
        .unwrap_or_default();
    let signature = reply
        .signer
        .signature(reply.status, reply.body.as_bytes())
        .map(|signature| format!("X-VGC-Signature: {signature}\r\n"))
        .unwrap_or_default();
    let response = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\nCache-Control: no-store\r\n{cors}{signature}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        reply.status,
        reason(reply.status),
        reply.body.len(),
        reply.body
    );
    writer.write_all(response.as_bytes()).await?;
    writer.shutdown().await
}

pub(super) async fn drain<R: AsyncRead + Unpin>(reader: &mut R) {
    let _ = tokio::time::timeout(DRAIN_DEADLINE, async {
        let mut buffer = [0; 8192];
        let mut drained = 0;
        while drained < MAX_BYTES {
            match reader.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(count) => drained += count,
            }
        }
    })
    .await;
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
