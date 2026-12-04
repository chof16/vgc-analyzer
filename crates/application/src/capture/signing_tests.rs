use super::*;

const TOKEN: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const KEY_HEX: &str = "2a8abfa8cb9906290437854193ca6bca41d4d4e26d1d454bd66a35158095e737";
const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
const HOST: &str = "127.0.0.1:47615";
const TIMESTAMP: &str = "1767225600000";
const NONCE: &str = "AAECAwQFBgcICQoLDA0ODw";
const BODY: &str = r#"{"version":3}"#;
const BODY_SHA256: &str = "9af23cea10a478f3bb916ff35c07a36debe444adf9b56814ab63861ec674ab8b";
const MAC: &str = "f46f938a548896e537513acf61da3ab3606c192f3a5bb24cef9fdbc5171d7611";
const RESPONSE_BODY: &str = r#"{"version":3,"state":"connected","error":null,"result":null}"#;
const RESPONSE_SIGNATURE: &str = "377c5af235885db33a8a1ff552240eb9c415f51ccc416df03c15e3e5d8be8ac8";
const PAIRING_CODE: &str = "47615-0123456789ABCDEFGHJK";
const PAIRING_BODY: &str = r#"{"version":3,"token":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff","state":"connected"}"#;
const PAIRING_SIGNATURE: &str = "c646f62f2f2d0ea1b0ec4d4a1b485cebeeae451d228cff5fd6ec3d0851ff0909";

fn key() -> Key {
    decode_hex32(KEY_HEX).unwrap()
}

fn vector() -> SignedRequest<'static> {
    SignedRequest {
        method: "POST",
        path: "/v3/status",
        origin: ORIGIN,
        host: HOST,
        timestamp: TIMESTAMP,
        nonce: NONCE,
        body_sha256: BODY_SHA256,
    }
}

fn mac_of(request: &SignedRequest<'_>) -> String {
    hex(&request_authenticator(&key(), request)
        .unwrap()
        .finalize()
        .into_bytes())
}

#[test]
fn the_shared_key_is_the_sha256_of_the_token_text() {
    assert_eq!(sha256_hex(TOKEN.as_bytes()), KEY_HEX);
    assert_eq!(hex(&key()), KEY_HEX);
}

#[test]
fn the_request_vector_reproduces_the_body_hash_and_the_mac() {
    assert_eq!(sha256_hex(BODY.as_bytes()), BODY_SHA256);
    assert_eq!(mac_of(&vector()), MAC);
    assert!(verify_request(
        &key(),
        &vector(),
        &decode_hex32(MAC).unwrap()
    ));
}

#[test]
fn the_response_vector_reproduces_the_signature() {
    assert_eq!(
        response_signature(&key(), NONCE, 200, RESPONSE_BODY.as_bytes()).as_deref(),
        Some(RESPONSE_SIGNATURE)
    );
    let signer = Signer::Request {
        key: key(),
        nonce: NONCE.into(),
    };
    assert_eq!(
        signer.signature(200, RESPONSE_BODY.as_bytes()).as_deref(),
        Some(RESPONSE_SIGNATURE)
    );
}

#[test]
fn the_pairing_vector_reproduces_the_signature() {
    let pair_key = pairing_key(PAIRING_CODE);
    assert_eq!(
        pairing_signature(&pair_key, 200, PAIRING_BODY.as_bytes()).as_deref(),
        Some(PAIRING_SIGNATURE)
    );
    assert_eq!(
        Signer::Pairing(pair_key)
            .signature(200, PAIRING_BODY.as_bytes())
            .as_deref(),
        Some(PAIRING_SIGNATURE)
    );
}

#[test]
fn an_unsigned_signer_produces_no_signature() {
    assert_eq!(Signer::Unsigned.signature(401, b"{}"), None);
}

#[test]
fn signatures_bind_the_status_the_body_the_nonce_and_the_key() {
    let body = RESPONSE_BODY.as_bytes();
    let expected = response_signature(&key(), NONCE, 200, body);
    assert_ne!(expected, response_signature(&key(), NONCE, 503, body));
    assert_ne!(expected, response_signature(&key(), NONCE, 200, b"{}"));
    assert_ne!(
        expected,
        response_signature(&key(), "AAECAwQFBgcICQoLDA0ODx", 200, body)
    );
    assert_ne!(expected, response_signature(&[7; 32], NONCE, 200, body));
    let pair_key = pairing_key(PAIRING_CODE);
    assert_ne!(
        pairing_signature(&pair_key, 200, body),
        pairing_signature(&pair_key, 401, body)
    );
    assert_ne!(
        pairing_signature(&pair_key, 200, body),
        pairing_signature(&pairing_key("47615-0123456789ABCDEFGHJM"), 200, body)
    );
    assert_ne!(
        pairing_signature(&pair_key, 200, body),
        response_signature(&pair_key, NONCE, 200, body)
    );
}

#[test]
fn changing_any_signed_field_or_the_key_breaks_the_mac() {
    let mac = decode_hex32(MAC).unwrap();
    let base = vector();
    let changed = [
        SignedRequest {
            method: "GET",
            ..vector()
        },
        SignedRequest {
            path: "/v3/capture",
            ..vector()
        },
        SignedRequest {
            origin: "chrome-extension://abcdefghijklmnopabcdefghijklmnoq",
            ..vector()
        },
        SignedRequest {
            host: "127.0.0.1:47616",
            ..vector()
        },
        SignedRequest {
            timestamp: "1767225600001",
            ..vector()
        },
        SignedRequest {
            nonce: "AAECAwQFBgcICQoLDA0ODx",
            ..vector()
        },
        SignedRequest {
            body_sha256: "9af23cea10a478f3bb916ff35c07a36debe444adf9b56814ab63861ec674ab8c",
            ..vector()
        },
    ];
    assert!(verify_request(&key(), &base, &mac));
    for request in &changed {
        assert!(!verify_request(&key(), request, &mac));
    }
    assert!(!verify_request(&[0; 32], &base, &mac));
    let mut flipped = mac;
    flipped[31] ^= 1;
    assert!(!verify_request(&key(), &base, &flipped));
}

#[test]
fn authorization_headers_are_parsed_strictly() {
    let value = format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}, mac={MAC}");
    let parsed = parse_authorization(&value).unwrap();
    assert_eq!(parsed.timestamp, TIMESTAMP);
    assert_eq!(parsed.timestamp_ms, 1_767_225_600_000);
    assert_eq!(parsed.nonce, NONCE);
    assert_eq!(parsed.mac, decode_hex32(MAC).unwrap());
    let bearer = format!("Bearer {TOKEN}");
    let upper_mac = MAC.to_uppercase();
    let short_mac = &MAC[1..];
    let invalid = [
        bearer,
        format!("vgc3 ts={TIMESTAMP}, nonce={NONCE}, mac={MAC}"),
        format!("VGC3 nonce={NONCE}, ts={TIMESTAMP}, mac={MAC}"),
        format!("VGC3 ts={TIMESTAMP},nonce={NONCE},mac={MAC}"),
        format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}"),
        format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}, mac={MAC}, extra=1"),
        format!("VGC3 ts=, nonce={NONCE}, mac={MAC}"),
        format!("VGC3 ts=17672256000000000, nonce={NONCE}, mac={MAC}"),
        format!("VGC3 ts=-1, nonce={NONCE}, mac={MAC}"),
        format!("VGC3 ts=1e3, nonce={NONCE}, mac={MAC}"),
        format!("VGC3 ts={TIMESTAMP}, nonce={}, mac={MAC}", &NONCE[1..]),
        format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}A, mac={MAC}"),
        format!("VGC3 ts={TIMESTAMP}, nonce=AAECAwQFBgcICQoLDA0OD+, mac={MAC}"),
        format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}, mac={upper_mac}"),
        format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}, mac={short_mac}"),
        format!("VGC3 ts={TIMESTAMP}, nonce={NONCE}, mac={MAC}0"),
        String::new(),
    ];
    for value in invalid {
        assert!(parse_authorization(&value).is_none(), "{value}");
    }
}

#[test]
fn the_clock_window_is_sixty_seconds_either_way() {
    let now = 1_767_225_600_000;
    assert!(within_clock_skew(now, now));
    assert!(within_clock_skew(now - MAX_CLOCK_SKEW_MS, now));
    assert!(within_clock_skew(now + MAX_CLOCK_SKEW_MS, now));
    assert!(!within_clock_skew(now - MAX_CLOCK_SKEW_MS - 1, now));
    assert!(!within_clock_skew(now + MAX_CLOCK_SKEW_MS + 1, now));
    assert!(!within_clock_skew(0, now));
    assert!(!within_clock_skew(u64::MAX, 0));
}

#[test]
fn hex_decoding_requires_exactly_sixty_four_lowercase_digits() {
    assert_eq!(hex(&decode_hex32(KEY_HEX).unwrap()), KEY_HEX);
    for text in [
        String::new(),
        "00".into(),
        KEY_HEX[1..].into(),
        format!("{KEY_HEX}0"),
        KEY_HEX.to_uppercase(),
        KEY_HEX.replace('2', "g"),
        "\u{e9}".repeat(32),
    ] {
        assert!(decode_hex32(&text).is_none(), "{text}");
    }
}
