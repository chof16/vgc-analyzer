use serde::Serialize;
use serde_json::{Map, Value};
use vgc_core::ImportResult;

pub(super) const PROTOCOL_VERSION: u64 = 3;
pub(super) const SHOWDOWN_SOURCE: &str = "https://play.pokemonshowdown.com";
pub(super) const MAX_CONTROL_BODY_BYTES: usize = 4096;
pub(super) const MAX_NAME_CHARACTERS: usize = 64;
const MAX_ORIGIN_IDENTIFIER: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    Connected,
    Paused,
    Revoked,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Failure {
    InvalidMessage,
    InvalidReplay,
    StorageError,
    VersionMismatch,
    PairingRejected,
    RateLimited,
    Paused,
}

#[derive(Serialize)]
struct Envelope {
    version: u64,
    state: State,
    error: Option<Failure>,
    result: Option<ImportResult>,
}

#[derive(Serialize)]
struct PairEnvelope<'a> {
    version: u64,
    token: Option<&'a str>,
    state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Failure>,
}

pub(super) fn envelope(
    state: State,
    error: Option<Failure>,
    result: Option<ImportResult>,
) -> String {
    serde_json::to_string(&Envelope {
        version: PROTOCOL_VERSION,
        state,
        error,
        result,
    })
    .unwrap_or_default()
}

pub(super) fn paired(token: &str) -> String {
    serde_json::to_string(&PairEnvelope {
        version: PROTOCOL_VERSION,
        token: Some(token),
        state: State::Connected,
        error: None,
    })
    .unwrap_or_default()
}

pub(super) fn pairing_failure(error: Failure) -> String {
    serde_json::to_string(&PairEnvelope {
        version: PROTOCOL_VERSION,
        token: None,
        state: State::Error,
        error: Some(error),
    })
    .unwrap_or_default()
}

pub(super) fn validated_origin(value: &str) -> Option<String> {
    let (scheme, identifier) = ["chrome-extension://", "moz-extension://"]
        .into_iter()
        .find_map(|scheme| Some((scheme, value.strip_prefix(scheme)?)))?;
    let identifier = identifier.strip_suffix('/').unwrap_or(identifier);
    let valid = (1..=MAX_ORIGIN_IDENTIFIER).contains(&identifier.len())
        && identifier
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    valid.then(|| format!("{scheme}{identifier}"))
}

pub(super) fn versioned_object(bytes: &[u8]) -> Result<Map<String, Value>, Failure> {
    let object: Map<String, Value> =
        serde_json::from_slice(bytes).map_err(|_| Failure::InvalidMessage)?;
    match object.get("version").map(Value::as_u64) {
        Some(Some(PROTOCOL_VERSION)) => Ok(object),
        Some(_) => Err(Failure::VersionMismatch),
        None => Err(Failure::InvalidMessage),
    }
}

fn reorders_or_breaks_text(character: char) -> bool {
    matches!(
        character,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

pub(super) fn display_name(value: &str) -> Option<String> {
    let name = value.trim();
    (!name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARACTERS
        && !name
            .chars()
            .any(|character| character.is_control() || reorders_or_breaks_text(character)))
    .then(|| name.to_string())
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;
