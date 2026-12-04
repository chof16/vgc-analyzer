use super::*;
use self_update::http_client::HeaderMap;

const URL: &str = "https://api.github.com/repos/chof16/vgc-analyzer/releases/latest";

#[test]
fn rate_limits_are_reported_as_such() {
    let mut headers = HeaderMap::new();
    headers.insert("x-ratelimit-remaining", "0".parse().unwrap());
    for error in [
        Error::http_status_error_with_headers(403, URL, &headers),
        Error::http_status_error(429, URL),
    ] {
        let mapped = failure(&error);
        assert_eq!(mapped.code, ErrorCode::RateLimited);
        assert!(mapped.message.contains("limiting requests"));
    }
}

#[test]
fn http_and_transport_failures_map_to_safe_messages() {
    assert_eq!(
        failure(&Error::http_status_error(403, URL)).code,
        ErrorCode::Inaccessible
    );
    assert_eq!(
        failure(&Error::http_status_error(404, URL)).code,
        ErrorCode::Inaccessible
    );
    assert_eq!(
        failure(&Error::no_release_found()).code,
        ErrorCode::Inaccessible
    );
    assert_eq!(
        failure(&Error::http_status_error(503, URL)).code,
        ErrorCode::Network
    );
    assert_eq!(
        failure(&Error::transport("connection refused")).code,
        ErrorCode::Network
    );
    assert_eq!(
        failure(&Error::Io(std::io::Error::other("disk"))).code,
        ErrorCode::Network
    );
}

#[test]
fn verification_failures_say_nothing_was_installed() {
    for error in [
        Error::checksum_mismatch("aa", "bb"),
        Error::archive_verification_rejected("not a zip"),
        Error::verification_rejected("not an executable"),
        Error::missing_asset_field("url"),
        Error::invalid_response("not json"),
    ] {
        let mapped = failure(&error);
        assert_eq!(mapped.code, ErrorCode::Unsupported, "{error}");
        assert!(mapped.message.contains("nothing was installed"));
    }
}

#[test]
fn messages_never_echo_urls_or_upstream_details() {
    for error in [
        Error::http_status_error(500, URL),
        Error::transport("tls handshake with secret-host failed"),
        Error::checksum_mismatch("expected-digest", "computed-digest"),
    ] {
        let message = failure(&error).message;
        for leaked in ["api.github.com", "secret-host", "digest"] {
            assert!(!message.contains(leaked), "{message}");
        }
    }
}
