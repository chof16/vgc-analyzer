use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

pub(super) type Key = [u8; 32];

pub(super) const MAX_CLOCK_SKEW_MS: u64 = 60_000;
const SCHEME: &str = "VGC3 ";
const NONCE_LENGTH: usize = 22;
const MAX_TIMESTAMP_DIGITS: usize = 16;
const MAC_HEX_LENGTH: usize = 64;

pub(super) struct Authorization<'a> {
    pub(super) timestamp: &'a str,
    pub(super) timestamp_ms: u64,
    pub(super) nonce: &'a str,
    pub(super) mac: [u8; 32],
}

pub(super) struct SignedRequest<'a> {
    pub(super) method: &'a str,
    pub(super) path: &'a str,
    pub(super) origin: &'a str,
    pub(super) host: &'a str,
    pub(super) timestamp: &'a str,
    pub(super) nonce: &'a str,
    pub(super) body_sha256: &'a str,
}

#[derive(Clone)]
pub(super) enum Signer {
    Unsigned,
    Pairing(Key),
    Request { key: Key, nonce: String },
}

impl Signer {
    pub(super) fn signature(&self, status: u16, body: &[u8]) -> Option<String> {
        match self {
            Self::Unsigned => None,
            Self::Pairing(key) => pairing_signature(key, status, body),
            Self::Request { key, nonce } => response_signature(key, nonce, status, body),
        }
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

pub(super) fn decode_hex32(text: &str) -> Option<[u8; 32]> {
    if text.len() != MAC_HEX_LENGTH {
        return None;
    }
    let mut decoded = [0u8; 32];
    for (slot, pair) in decoded.iter_mut().zip(text.as_bytes().chunks(2)) {
        let [high, low] = pair else {
            return None;
        };
        *slot = (hex_digit(*high)? << 4) | hex_digit(*low)?;
    }
    Some(decoded)
}

pub(super) fn parse_authorization(value: &str) -> Option<Authorization<'_>> {
    let mut parameters = value.strip_prefix(SCHEME)?.split(", ");
    let timestamp = parameters.next()?.strip_prefix("ts=")?;
    let nonce = parameters.next()?.strip_prefix("nonce=")?;
    let mac = parameters.next()?.strip_prefix("mac=")?;
    if parameters.next().is_some()
        || !(1..=MAX_TIMESTAMP_DIGITS).contains(&timestamp.len())
        || !timestamp.bytes().all(|byte| byte.is_ascii_digit())
        || nonce.len() != NONCE_LENGTH
        || !nonce
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    Some(Authorization {
        timestamp,
        timestamp_ms: timestamp.parse().ok()?,
        nonce,
        mac: decode_hex32(mac)?,
    })
}

pub(super) fn within_clock_skew(timestamp_ms: u64, now_ms: u64) -> bool {
    timestamp_ms.abs_diff(now_ms) <= MAX_CLOCK_SKEW_MS
}

fn authenticator(key: &[u8], message: &str) -> Option<HmacSha256> {
    let mut authenticator = HmacSha256::new_from_slice(key).ok()?;
    authenticator.update(message.as_bytes());
    Some(authenticator)
}

fn tag(key: &[u8], message: &str) -> Option<String> {
    Some(hex(&authenticator(key, message)?.finalize().into_bytes()))
}

fn request_authenticator(key: &Key, request: &SignedRequest<'_>) -> Option<HmacSha256> {
    authenticator(
        key,
        &format!(
            "VGC3\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            request.method,
            request.path,
            request.origin,
            request.host,
            request.timestamp,
            request.nonce,
            request.body_sha256
        ),
    )
}

pub(super) fn verify_request(key: &Key, request: &SignedRequest<'_>, mac: &[u8; 32]) -> bool {
    request_authenticator(key, request)
        .is_some_and(|authenticator| authenticator.verify_slice(mac).is_ok())
}

fn response_signature(key: &Key, nonce: &str, status: u16, body: &[u8]) -> Option<String> {
    tag(
        key,
        &format!("VGC3-response\n{nonce}\n{status}\n{}", sha256_hex(body)),
    )
}

pub(super) fn pairing_key(canonical_code: &str) -> Key {
    Sha256::digest(canonical_code.as_bytes()).into()
}

fn pairing_signature(key: &Key, status: u16, body: &[u8]) -> Option<String> {
    tag(key, &format!("VGC3-pair\n{status}\n{}", sha256_hex(body)))
}

#[cfg(test)]
#[path = "signing_tests.rs"]
mod tests;
