use super::{
    contracts::CaptureFailure,
    http::{HEAD_DEADLINE, Head, HeadError, Reply, read_head_within},
    limits::NonceOutcome,
    messages::{
        Failure, MAX_CONTROL_BODY_BYTES, SHOWDOWN_SOURCE, State, display_name, envelope, paired,
        pairing_failure, validated_origin, versioned_object,
    },
    signing::{
        SignedRequest, Signer, decode_hex32, hex, parse_authorization, sha256_hex, verify_request,
        within_clock_skew,
    },
    state::{Shared, locked},
};
use rand::RngCore;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::io::{AsyncBufRead, AsyncRead, AsyncReadExt};
use vgc_core::{AppError, ErrorCode, MAX_BYTES};
use vgc_persistence::Library;

const BODY_CHUNK_BYTES: usize = 8192;

type Answer = (u16, String);
type Outcome = (Answer, Signer);

struct Context<'a> {
    head: &'a Head,
    raw_origin: &'a str,
    origin: &'a str,
    port: u16,
    shared: &'a Arc<Shared>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Pair,
    Status,
    Capture,
    Disconnect,
}

fn unsigned(answer: Answer) -> Outcome {
    (answer, Signer::Unsigned)
}

fn signed(answer: Answer, signer: &Signer) -> Outcome {
    (answer, signer.clone())
}

fn now_milliseconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
        .unwrap_or_default()
}

pub(super) async fn handle<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    shared: &Arc<Shared>,
    port: u16,
) -> Option<Reply> {
    let head = match read_head_within(reader, HEAD_DEADLINE).await {
        Ok(head) => head,
        Err(HeadError::Malformed) => return Some(Reply::bare(400)),
        Err(HeadError::TooLarge) => return Some(Reply::bare(413)),
        Err(HeadError::Closed | HeadError::TimedOut) => return None,
    };
    if head.header("host") != Some(format!("127.0.0.1:{port}").as_str()) {
        return Some(Reply::bare(403));
    }
    let raw_origin = head.header("origin").unwrap_or_default();
    let Some(origin) = validated_origin(raw_origin) else {
        return Some(Reply::bare(403));
    };
    if head.method == "OPTIONS" && head.path.starts_with("/v3/") {
        return Some(Reply {
            status: 204,
            origin: Some(origin),
            body: String::new(),
            signer: Signer::Unsigned,
        });
    }
    let context = Context {
        head: &head,
        raw_origin,
        origin: &origin,
        port,
        shared,
    };
    let ((status, body), signer) = dispatch(reader, &context).await;
    Some(Reply {
        status,
        origin: Some(origin),
        body,
        signer,
    })
}

async fn dispatch<R: AsyncBufRead + Unpin>(reader: &mut R, context: &Context<'_>) -> Outcome {
    let head = context.head;
    let operation = match head.path.as_str() {
        "/v3/pair" => Operation::Pair,
        "/v3/status" => Operation::Status,
        "/v3/capture" => Operation::Capture,
        "/v3/disconnect" => Operation::Disconnect,
        _ => return unsigned(invalid_message(404)),
    };
    let pairing_signer = if operation == Operation::Pair {
        locked(&context.shared.pairing)
            .signing_key()
            .map_or(Signer::Unsigned, Signer::Pairing)
    } else {
        Signer::Unsigned
    };
    if head.method != "POST" {
        return signed(invalid_message(405), &pairing_signer);
    }
    if !declares_json(head) || head.header("transfer-encoding").is_some() {
        return signed(invalid_message(400), &pairing_signer);
    }
    let Some(length) = head
        .header("content-length")
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|length| *length > 0)
    else {
        return signed(invalid_message(400), &pairing_signer);
    };
    if operation == Operation::Pair {
        let answer = pair(reader, length, context).await;
        signed(answer, &pairing_signer)
    } else {
        authenticated(reader, length, operation, context).await
    }
}

fn declares_json(head: &Head) -> bool {
    head.header("content-type")
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
}

fn failure(status: u16, state: State, error: Failure) -> Answer {
    (status, envelope(state, Some(error), None))
}

fn invalid_message(status: u16) -> Answer {
    failure(status, State::Error, Failure::InvalidMessage)
}

fn storage_failure() -> Answer {
    failure(503, State::Error, Failure::StorageError)
}

fn revoked() -> Answer {
    (401, envelope(State::Revoked, None, None))
}

struct Body {
    bytes: Vec<u8>,
    sha256: String,
}

async fn read_body<R: AsyncRead + Unpin>(
    reader: &mut R,
    length: usize,
    keep_up_to: usize,
) -> Option<Body> {
    let keep = length <= keep_up_to;
    let mut bytes = Vec::with_capacity(if keep { length } else { 0 });
    let mut digest = Sha256::new();
    let mut chunk = [0u8; BODY_CHUNK_BYTES];
    let mut remaining = length;
    while remaining > 0 {
        let wanted = remaining.min(BODY_CHUNK_BYTES);
        let count = reader.read(chunk.get_mut(..wanted)?).await.ok()?;
        if count == 0 {
            return None;
        }
        let received = chunk.get(..count)?;
        digest.update(received);
        if keep {
            bytes.extend_from_slice(received);
        }
        remaining -= count;
    }
    Some(Body {
        bytes,
        sha256: hex(&digest.finalize()),
    })
}

fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex(&bytes)
}

async fn pair<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    length: usize,
    context: &Context<'_>,
) -> Answer {
    let shared = context.shared;
    if length > MAX_CONTROL_BODY_BYTES {
        return invalid_message(413);
    }
    let Some(body) = read_body(reader, length, MAX_CONTROL_BODY_BYTES).await else {
        return (400, pairing_failure(Failure::InvalidMessage));
    };
    let object = match versioned_object(&body.bytes) {
        Ok(object) => object,
        Err(error) => return (400, pairing_failure(error)),
    };
    let (Some(code), Some(name)) = (
        object.get("code").and_then(Value::as_str),
        object
            .get("name")
            .and_then(Value::as_str)
            .and_then(display_name),
    ) else {
        return (400, pairing_failure(Failure::InvalidMessage));
    };
    let accepted = locked(&shared.pairing).accept(code, Instant::now());
    if accepted {
        issue_token(shared, context.origin, name).await
    } else {
        (401, pairing_failure(Failure::PairingRejected))
    }
}

async fn issue_token(shared: &Arc<Shared>, origin: &str, name: String) -> Answer {
    let token = new_token();
    let hash = sha256_hex(token.as_bytes());
    let shared = shared.clone();
    let origin = origin.to_string();
    let stored = crate::blocking(move || {
        let _gate = locked(&shared.gate);
        Library::open(&shared.db)?.pair_extension(&hash, &origin, &name)
    })
    .await;
    match stored {
        Ok(_) => (200, paired(&token)),
        Err(error) if error.code == ErrorCode::Conflict => {
            (409, pairing_failure(Failure::PairingRejected))
        }
        Err(_) => (503, pairing_failure(Failure::StorageError)),
    }
}

async fn authenticated<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    length: usize,
    operation: Operation,
    context: &Context<'_>,
) -> Outcome {
    let limit = if operation == Operation::Capture {
        MAX_BYTES
    } else {
        MAX_CONTROL_BODY_BYTES
    };
    if length > limit.saturating_mul(2) {
        return unsigned(invalid_message(413));
    }
    let Some(authorization) = context
        .head
        .header("authorization")
        .and_then(parse_authorization)
    else {
        return unsigned(revoked());
    };
    let lookup = {
        let database = context.shared.db.clone();
        let origin = context.origin.to_string();
        crate::blocking(move || Library::open(&database)?.extension_key_by_origin(&origin)).await
    };
    let (extension, key) = match lookup {
        Ok(Some(found)) => match decode_hex32(&found.key_hex) {
            Some(key) => (found.id, key),
            None => return unsigned(revoked()),
        },
        Ok(None) => return unsigned(revoked()),
        Err(_) => return unsigned(storage_failure()),
    };
    let Some(body) = read_body(reader, length, limit).await else {
        return unsigned(invalid_message(400));
    };
    let host = format!("127.0.0.1:{}", context.port);
    let request = SignedRequest {
        method: &context.head.method,
        path: &context.head.path,
        origin: context.raw_origin,
        host: &host,
        timestamp: authorization.timestamp,
        nonce: authorization.nonce,
        body_sha256: &body.sha256,
    };
    if !verify_request(&key, &request, &authorization.mac)
        || !within_clock_skew(authorization.timestamp_ms, now_milliseconds())
    {
        return unsigned(revoked());
    }
    let nonce =
        locked(&context.shared.nonces).accept(extension, authorization.nonce, Instant::now());
    if nonce == NonceOutcome::Replayed {
        return unsigned(revoked());
    }
    let signer = Signer::Request {
        key,
        nonce: authorization.nonce.to_string(),
    };
    if nonce == NonceOutcome::Full
        || !locked(&context.shared.limiter).allow(extension, Instant::now())
    {
        return signed(failure(429, State::Error, Failure::RateLimited), &signer);
    }
    if length > limit {
        return signed(invalid_message(413), &signer);
    }
    let shared = context.shared.clone();
    let executed =
        crate::blocking(move || execute(&shared, operation, extension, &body.bytes)).await;
    match executed {
        Ok(Some(answer)) => signed(answer, &signer),
        Ok(None) => unsigned(revoked()),
        Err(_) => signed(storage_failure(), &signer),
    }
}

fn execute(
    shared: &Shared,
    operation: Operation,
    extension: i64,
    body: &[u8],
) -> Result<Option<Answer>, AppError> {
    let _gate = locked(&shared.gate);
    let mut library = Library::open(&shared.db)?;
    if !library.touch_extension(extension)? {
        return Ok(None);
    }
    answer(shared, &mut library, operation, extension, body).map(Some)
}

fn answer(
    shared: &Shared,
    library: &mut Library,
    operation: Operation,
    extension: i64,
    body: &[u8],
) -> Result<Answer, AppError> {
    if operation != Operation::Disconnect && library.capture_paused()? {
        return Ok(failure(503, State::Paused, Failure::Paused));
    }
    let mut object = match versioned_object(body) {
        Ok(object) => object,
        Err(error) => return Ok(failure(400, State::Error, error)),
    };
    if operation == Operation::Disconnect {
        library.revoke_extension(extension)?;
        return Ok((200, envelope(State::Revoked, None, None)));
    }
    if operation == Operation::Status {
        return Ok((200, envelope(State::Connected, None, None)));
    }
    if object.get("source").and_then(Value::as_str) != Some(SHOWDOWN_SOURCE) {
        return Ok(invalid_message(400));
    }
    let replay = object
        .remove("replay")
        .and_then(|replay| serde_json::to_vec(&replay).ok());
    let Some(replay) = replay else {
        return Ok(invalid_message(400));
    };
    let records = match vgc_replay_parser::prepare(&replay, "companion-auto") {
        Ok(records) if records.len() == 1 => records,
        _ => {
            record_failure(shared, CaptureFailure::InvalidReplay);
            return Ok(failure(422, State::Error, Failure::InvalidReplay));
        }
    };
    match library.save(&records, || false) {
        Ok(result) => {
            let mut activity = locked(&shared.activity);
            activity.received = activity.received.saturating_add(result.saved);
            activity.duplicates = activity.duplicates.saturating_add(result.duplicates);
            activity.last_error = None;
            Ok((200, envelope(State::Connected, None, Some(result))))
        }
        Err(error) if matches!(error.code, ErrorCode::Persistence | ErrorCode::Busy) => {
            record_failure(shared, CaptureFailure::Storage);
            Ok(storage_failure())
        }
        Err(_) => {
            record_failure(shared, CaptureFailure::InvalidReplay);
            Ok(failure(422, State::Error, Failure::InvalidReplay))
        }
    }
}

fn record_failure(shared: &Shared, failure: CaptureFailure) {
    locked(&shared.activity).last_error = Some(failure);
}
