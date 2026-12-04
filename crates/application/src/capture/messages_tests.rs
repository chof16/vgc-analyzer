use super::*;

#[test]
fn only_extension_origins_are_accepted_and_normalized() {
    assert_eq!(
        validated_origin("chrome-extension://abcdefghijklmnopabcdefghijklmnop"),
        Some("chrome-extension://abcdefghijklmnopabcdefghijklmnop".into())
    );
    assert_eq!(
        validated_origin("chrome-extension://abc/"),
        Some("chrome-extension://abc".into())
    );
    assert_eq!(
        validated_origin("moz-extension://12345678-90ab-cdef-1234-567890abcdef"),
        Some("moz-extension://12345678-90ab-cdef-1234-567890abcdef".into())
    );
    let longest = format!("chrome-extension://{}", "a".repeat(64));
    assert_eq!(validated_origin(&longest), Some(longest.clone()));
}

#[test]
fn web_null_and_malformed_origins_are_rejected() {
    let too_long = format!("chrome-extension://{}", "a".repeat(65));
    for origin in [
        "https://play.pokemonshowdown.com",
        "http://127.0.0.1:47615",
        "https://evil.invalid",
        "null",
        "",
        "chrome-extension://",
        "chrome-extension:///",
        "chrome-extension://ABC",
        "chrome-extension://abc/path",
        "chrome-extension://abc//",
        "chrome-extension://ab c",
        "chrome-extension://a_b",
        "moz-extension://",
        "ftp-extension://abc",
        "safari-web-extension://abc",
        " chrome-extension://abc",
        too_long.as_str(),
    ] {
        assert_eq!(validated_origin(origin), None, "{origin}");
    }
}

#[test]
fn the_protocol_version_is_three() {
    assert_eq!(PROTOCOL_VERSION, 3);
}

#[test]
fn names_are_trimmed_printable_and_bounded() {
    assert_eq!(display_name("  Work Brave  "), Some("Work Brave".into()));
    assert_eq!(
        display_name(&"n".repeat(MAX_NAME_CHARACTERS)),
        Some("n".repeat(MAX_NAME_CHARACTERS))
    );
    assert_eq!(
        display_name("Firefox \u{1f98a}"),
        Some("Firefox \u{1f98a}".into())
    );
    for name in [
        "",
        "   ",
        "line\nbreak",
        "tab\there",
        "\u{7}bell",
        "Chrome\u{202e}xof\u{202c}eriF",
        "isolate\u{2066}d",
        "mark\u{200f}ed",
        "line\u{2028}separator",
        "paragraph\u{2029}separator",
    ] {
        assert_eq!(display_name(name), None, "{name:?}");
    }
    assert_eq!(display_name(&"n".repeat(MAX_NAME_CHARACTERS + 1)), None);
}

#[test]
fn request_bodies_must_be_objects_of_the_current_version() {
    assert!(versioned_object(br#"{"version":3,"code":"c"}"#).is_ok());
    for body in [
        &br#"{"version":2}"#[..],
        br#"{"version":4}"#,
        br#"{"version":"3"}"#,
        br#"{"version":3.5}"#,
    ] {
        assert_eq!(versioned_object(body).err(), Some(Failure::VersionMismatch));
    }
    for body in [&b"{}"[..], b"[3]", b"3", b"{", b""] {
        assert_eq!(versioned_object(body).err(), Some(Failure::InvalidMessage));
    }
}

#[test]
fn envelopes_match_the_contract_shapes() {
    let status: Value =
        serde_json::from_str(&envelope(State::Paused, Some(Failure::Paused), None)).unwrap();
    assert_eq!(
        status,
        serde_json::json!({"version":3,"state":"paused","error":"paused","result":null})
    );
    let saved = envelope(
        State::Connected,
        None,
        Some(ImportResult {
            saved: 1,
            duplicates: 2,
            sets_created: 3,
            sets_updated: 4,
        }),
    );
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["result"]["saved"], 1);
    assert_eq!(saved["result"]["duplicates"], 2);
    assert_eq!(saved["error"], Value::Null);
    let paired: Value = serde_json::from_str(&paired("t")).unwrap();
    assert_eq!(
        paired,
        serde_json::json!({"version":3,"token":"t","state":"connected"})
    );
    let rejected: Value = serde_json::from_str(&pairing_failure(Failure::PairingRejected)).unwrap();
    assert_eq!(
        rejected,
        serde_json::json!({"version":3,"state":"error","error":"pairing_rejected","token":null})
    );
}
