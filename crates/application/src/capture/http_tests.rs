use super::*;
use tokio::io::{BufReader, duplex};

async fn head(raw: &[u8]) -> Result<Head, HeadError> {
    read_head(&mut BufReader::new(raw)).await
}

#[tokio::test]
async fn a_well_formed_head_is_parsed_with_lowercase_header_names() {
    let parsed =
        head(b"POST /v3/status HTTP/1.1\r\nHost: 127.0.0.1:1\r\nContent-Length:  12 \r\n\r\n")
            .await
            .unwrap();
    assert_eq!(parsed.method, "POST");
    assert_eq!(parsed.path, "/v3/status");
    assert_eq!(parsed.header("host"), Some("127.0.0.1:1"));
    assert_eq!(parsed.header("content-length"), Some("12"));
    assert_eq!(parsed.header("origin"), None);
}

#[tokio::test]
async fn malformed_request_lines_and_headers_are_rejected() {
    for raw in [
        &b"POST /v3/status HTTP/1.0\r\n\r\n"[..],
        b"POST /v3/status\r\n\r\n",
        b"post /v3/status HTTP/1.1\r\n\r\n",
        b"POST v3/status HTTP/1.1\r\n\r\n",
        b"POST /v3/status HTTP/1.1 extra\r\n\r\n",
        b"POST /v3/status HTTP/1.1\r\nno-colon\r\n\r\n",
        b"POST /v3/status HTTP/1.1\r\nBad Name: x\r\n\r\n",
        b"POST /v3/status HTTP/1.1\r\nA: 1\r\nA: 2\r\n\r\n",
        b"POST /v3/status HTTP/1.1\r\nA: bad\nvalue\r\n\r\n",
        "POST /v3/status HTTP/1.1\r\nA: caf\u{e9}\r\n\r\n".as_bytes(),
    ] {
        assert_eq!(head(raw).await.err(), Some(HeadError::Malformed));
    }
}

#[tokio::test]
async fn oversized_heads_and_too_many_headers_are_bounded() {
    let mut oversized = b"POST /v3/status HTTP/1.1\r\nA: ".to_vec();
    oversized.extend(vec![b'a'; MAX_HEAD_BYTES]);
    assert_eq!(head(&oversized).await.err(), Some(HeadError::TooLarge));
    let mut many = String::from("POST /v3/status HTTP/1.1\r\n");
    for index in 0..=MAX_HEADERS {
        many.push_str(&format!("H{index}: v\r\n"));
    }
    many.push_str("\r\n");
    assert_eq!(head(many.as_bytes()).await.err(), Some(HeadError::TooLarge));
    let mut allowed = String::from("POST /v3/status HTTP/1.1\r\n");
    for index in 0..MAX_HEADERS {
        allowed.push_str(&format!("H{index}: v\r\n"));
    }
    allowed.push_str("\r\n");
    assert!(head(allowed.as_bytes()).await.is_ok());
}

#[tokio::test]
async fn a_closed_connection_before_the_head_ends_is_reported() {
    assert_eq!(
        head(b"POST /v3/status HTTP/1.1\r\n").await.err(),
        Some(HeadError::Closed)
    );
}

#[tokio::test]
async fn a_head_that_never_completes_times_out() {
    let (mut client, server) = duplex(64);
    client.write_all(b"POST /v3/status HTT").await.unwrap();
    let outcome = read_head_within(&mut BufReader::new(server), Duration::from_millis(60)).await;
    assert_eq!(outcome.err(), Some(HeadError::TimedOut));
    let (mut client, server) = duplex(64);
    client
        .write_all(b"POST /v3/status HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    let outcome = read_head_within(&mut BufReader::new(server), Duration::from_secs(5)).await;
    assert!(outcome.is_ok());
}

#[test]
fn the_head_deadline_is_five_seconds() {
    assert_eq!(HEAD_DEADLINE, Duration::from_secs(5));
}

#[tokio::test]
async fn replies_carry_cors_only_for_a_validated_origin() {
    let mut with_origin = Vec::new();
    write_reply(
        &mut with_origin,
        &Reply {
            status: 200,
            origin: Some("chrome-extension://abc".into()),
            body: "{}".into(),
            signer: Signer::Unsigned,
        },
    )
    .await
    .unwrap();
    let text = String::from_utf8(with_origin).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    for header in [
        "Access-Control-Allow-Origin: chrome-extension://abc",
        "Access-Control-Allow-Methods: POST, OPTIONS",
        "Access-Control-Allow-Headers: authorization, content-type",
        "Access-Control-Allow-Private-Network: true",
        "Access-Control-Expose-Headers: X-VGC-Signature",
        "Vary: Origin",
        "Cache-Control: no-store",
        "Connection: close",
        "Content-Length: 2",
    ] {
        assert!(text.contains(header), "{header}");
    }
    assert!(!text.contains("X-VGC-Signature: "));
    let mut bare = Vec::new();
    write_reply(&mut bare, &Reply::bare(403)).await.unwrap();
    let text = String::from_utf8(bare).unwrap();
    assert!(text.starts_with("HTTP/1.1 403 Forbidden\r\n"));
    assert!(!text.to_ascii_lowercase().contains("access-control"));
    assert!(!text.contains("X-VGC-Signature"));
}

#[tokio::test]
async fn signed_replies_sign_exactly_the_bytes_they_write() {
    let key = [9u8; 32];
    let body = "{\"version\":3,\"note\":\"caf\u{e9}\"}";
    let mut written = Vec::new();
    write_reply(
        &mut written,
        &Reply {
            status: 422,
            origin: None,
            body: body.into(),
            signer: Signer::Request {
                key,
                nonce: "AAECAwQFBgcICQoLDA0ODw".into(),
            },
        },
    )
    .await
    .unwrap();
    let text = String::from_utf8(written).unwrap();
    let (head, written_body) = text.split_once("\r\n\r\n").unwrap();
    assert_eq!(written_body, body);
    assert!(head.contains(&format!("Content-Length: {}", body.len())));
    let signature = head
        .lines()
        .find_map(|line| line.strip_prefix("X-VGC-Signature: "))
        .unwrap();
    let expected = Signer::Request {
        key,
        nonce: "AAECAwQFBgcICQoLDA0ODw".into(),
    }
    .signature(422, written_body.as_bytes())
    .unwrap();
    assert_eq!(signature, expected);
    assert_eq!(signature.len(), 64);
}
