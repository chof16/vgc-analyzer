use super::*;
use crate::capture::{Capture, ListenerState, http::HEAD_DEADLINE};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::Ipv4Addr,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use vgc_core::MAX_BYTES;
use vgc_persistence::Library;

const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
const OTHER_ORIGIN: &str = "moz-extension://12345678-1234-1234-1234-123456789abc";
const SHOWDOWN: &str = "https://play.pokemonshowdown.com";
const BATTLE_LOG: &str = "|player|p1|Alice\n|player|p2|Bob\n|tier|Test\n|start\n|tie|";
const EXPOSE_HEADER: &str = "Access-Control-Expose-Headers: X-VGC-Signature";

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256_hex_of(bytes: &[u8]) -> String {
    hex_of(&Sha256::digest(bytes))
}

fn hmac_hex(key: &[u8], message: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
    mac.update(message.as_bytes());
    hex_of(&mac.finalize().into_bytes())
}

fn expected_response_signature(key: &[u8; 32], nonce: &str, status: u16, body: &str) -> String {
    hmac_hex(
        key,
        &format!(
            "VGC3-response\n{nonce}\n{status}\n{}",
            sha256_hex_of(body.as_bytes())
        ),
    )
}

fn canonical_code(display: &str) -> String {
    let (port, rest) = display.split_once('-').unwrap();
    format!("{port}-{}", rest.replace('-', ""))
}

fn expected_pairing_signature(display: &str, status: u16, body: &str) -> String {
    hmac_hex(
        &Sha256::digest(canonical_code(display).as_bytes()),
        &format!("VGC3-pair\n{status}\n{}", sha256_hex_of(body.as_bytes())),
    )
}

fn now_milliseconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn fresh_nonce() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    format!("{:022}", COUNTER.fetch_add(1, Ordering::SeqCst))
}

struct Paired {
    token: String,
    key: [u8; 32],
    origin: String,
}

struct Fixture {
    _directory: tempfile::TempDir,
    database: PathBuf,
    capture: Capture,
    port: u16,
}

impl Fixture {
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("library.db");
        Library::open(&database).unwrap();
        let capture = Capture::new(database.clone());
        capture.start(&[0]).await;
        let ListenerState::Listening { port } = capture.overview().unwrap().listener else {
            panic!("the test listener must bind an ephemeral port");
        };
        Self {
            _directory: directory,
            database,
            capture,
            port,
        }
    }

    fn library(&self) -> Library {
        Library::open(&self.database).unwrap()
    }

    fn saved_battles(&self) -> usize {
        self.library().list(0).unwrap().len()
    }

    fn post(&self, path: &str) -> Request {
        Request::new(self.port, "POST", path)
    }

    fn signed_post(&self, path: &str, paired: &Paired) -> Request {
        self.post(path).origin(&paired.origin).signed(paired)
    }

    async fn pair_from(&self, origin: &str, name: &str) -> Paired {
        let code = self.capture.begin_pairing().unwrap().code;
        let response = self
            .post("/v3/pair")
            .origin(origin)
            .json(json!({"version":3,"code":code,"name":name}))
            .send()
            .await;
        assert_eq!(response.status, 200, "{}", response.body);
        response.assert_pairing_signed(&code);
        let token = response.json()["token"].as_str().unwrap().to_string();
        Paired {
            key: Sha256::digest(token.as_bytes()).into(),
            token,
            origin: origin.to_string(),
        }
    }

    async fn pair(&self) -> Paired {
        self.pair_from(ORIGIN, "Test browser").await
    }

    async fn status(&self, paired: &Paired) -> Response {
        self.signed_post("/v3/status", paired)
            .json(json!({"version":3}))
            .send()
            .await
    }

    async fn capture_battle(&self, paired: &Paired, source: Value, replay: Value) -> Response {
        let mut body = json!({"version":3,"replay":replay});
        if !source.is_null() {
            body["source"] = source;
        }
        self.signed_post("/v3/capture", paired)
            .json(body)
            .send()
            .await
    }

    async fn capture_valid(&self, paired: &Paired, id: &str) -> Response {
        self.capture_battle(paired, json!(SHOWDOWN), json!({"id":id,"log":BATTLE_LOG}))
            .await
    }
}

type Tamper = fn(&mut Signing);

struct Signing {
    key: [u8; 32],
    timestamp: String,
    nonce: String,
    method: Option<String>,
    path: Option<String>,
    origin: Option<String>,
    host: Option<String>,
    body: Option<Vec<u8>>,
}

struct Request {
    port: u16,
    method: &'static str,
    path: String,
    host: Option<String>,
    origin: Option<String>,
    authorization: Option<String>,
    signing: Option<Signing>,
    content_type: Option<String>,
    declared_length: Option<usize>,
    extra: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn new(port: u16, method: &'static str, path: &str) -> Self {
        Self {
            port,
            method,
            path: path.into(),
            host: Some(format!("127.0.0.1:{port}")),
            origin: Some(ORIGIN.into()),
            authorization: None,
            signing: None,
            content_type: Some("application/json".into()),
            declared_length: None,
            extra: Vec::new(),
            body: Vec::new(),
        }
    }

    fn host(mut self, host: Option<&str>) -> Self {
        self.host = host.map(str::to_string);
        self
    }

    fn origin(mut self, origin: &str) -> Self {
        self.origin = Some(origin.into());
        self
    }

    fn no_origin(mut self) -> Self {
        self.origin = None;
        self
    }

    fn signed(mut self, paired: &Paired) -> Self {
        self.signing = Some(Signing {
            key: paired.key,
            timestamp: now_milliseconds().to_string(),
            nonce: fresh_nonce(),
            method: None,
            path: None,
            origin: None,
            host: None,
            body: None,
        });
        self
    }

    fn tampered(mut self, change: impl FnOnce(&mut Signing)) -> Self {
        change(self.signing.as_mut().unwrap());
        self
    }

    fn authorization(mut self, value: &str) -> Self {
        self.authorization = Some(value.into());
        self
    }

    fn content_type(mut self, value: Option<&str>) -> Self {
        self.content_type = value.map(str::to_string);
        self
    }

    fn declared_length(mut self, length: usize) -> Self {
        self.declared_length = Some(length);
        self
    }

    fn header(mut self, name: &str, value: &str) -> Self {
        self.extra.push((name.into(), value.into()));
        self
    }

    fn json(mut self, body: Value) -> Self {
        self.body = serde_json::to_vec(&body).unwrap();
        self
    }

    fn raw_body(mut self, body: &[u8]) -> Self {
        self.body = body.to_vec();
        self
    }

    fn authorization_header(&self) -> Option<String> {
        if let Some(signing) = &self.signing {
            let body_hash = sha256_hex_of(signing.body.as_deref().unwrap_or(&self.body));
            let message = format!(
                "VGC3\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
                signing.method.as_deref().unwrap_or(self.method),
                signing.path.as_deref().unwrap_or(&self.path),
                signing
                    .origin
                    .as_deref()
                    .or(self.origin.as_deref())
                    .unwrap_or_default(),
                signing
                    .host
                    .as_deref()
                    .or(self.host.as_deref())
                    .unwrap_or_default(),
                signing.timestamp,
                signing.nonce,
                body_hash
            );
            return Some(format!(
                "VGC3 ts={}, nonce={}, mac={}",
                signing.timestamp,
                signing.nonce,
                hmac_hex(&signing.key, &message)
            ));
        }
        self.authorization.clone()
    }

    async fn send(self) -> Response {
        let mut head = format!("{} {} HTTP/1.1\r\n", self.method, self.path);
        if let Some(host) = &self.host {
            head.push_str(&format!("Host: {host}\r\n"));
        }
        if let Some(origin) = &self.origin {
            head.push_str(&format!("Origin: {origin}\r\n"));
        }
        if let Some(authorization) = self.authorization_header() {
            head.push_str(&format!("Authorization: {authorization}\r\n"));
        }
        if let Some(content_type) = &self.content_type {
            head.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        for (name, value) in &self.extra {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        let length = self.declared_length.unwrap_or(self.body.len());
        if self.method == "POST" && length > 0 {
            head.push_str(&format!("Content-Length: {length}\r\n"));
        }
        head.push_str("\r\n");
        let mut bytes = head.into_bytes();
        bytes.extend_from_slice(&self.body);
        let mut response = send_raw(self.port, &bytes).await;
        response.nonce = self.signing.map(|signing| signing.nonce);
        response
    }
}

struct Response {
    status: u16,
    head: String,
    body: String,
    nonce: Option<String>,
}

impl Response {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }

    fn has_cors(&self) -> bool {
        self.head.to_ascii_lowercase().contains("access-control-")
    }

    fn signature(&self) -> Option<&str> {
        self.head
            .lines()
            .find_map(|line| line.strip_prefix("X-VGC-Signature: "))
    }

    fn assert_verified(&self, paired: &Paired) {
        let nonce = self.nonce.as_deref().unwrap();
        let expected = expected_response_signature(&paired.key, nonce, self.status, &self.body);
        assert_eq!(self.signature(), Some(expected.as_str()), "{}", self.head);
        assert!(self.head.contains(EXPOSE_HEADER));
    }

    fn assert_pairing_signed(&self, display_code: &str) {
        let expected = expected_pairing_signature(display_code, self.status, &self.body);
        assert_eq!(self.signature(), Some(expected.as_str()), "{}", self.head);
        assert!(self.head.contains(EXPOSE_HEADER));
    }

    fn assert_unsigned(&self) {
        assert_eq!(self.signature(), None, "{}", self.head);
    }

    fn assert_unrecognised(&self) {
        assert_eq!(self.status, 401, "{}", self.body);
        assert_eq!(self.json()["state"], "revoked");
        assert!(self.json()["result"].is_null());
        self.assert_unsigned();
    }
}

async fn send_raw(port: u16, bytes: &[u8]) -> Response {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    let _ = stream.write_all(bytes).await;
    let mut received = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut received)).await;
    let text = String::from_utf8_lossy(&received).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or(0);
    Response {
        status,
        head: head.into(),
        body: body.into(),
        nonce: None,
    }
}

#[tokio::test]
async fn the_host_header_must_name_the_bound_loopback_port_exactly() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let port = fixture.port;
    for host in [
        Some("localhost:1".to_string()),
        Some(format!("localhost:{port}")),
        Some(format!("127.0.0.1:{}", port.wrapping_add(1))),
        Some("127.0.0.1".to_string()),
        Some(format!("127.0.0.1:{port}.evil.invalid")),
        Some(format!("[::1]:{port}")),
        Some("evil.invalid".to_string()),
        Some(String::new()),
        None,
    ] {
        let response = fixture
            .signed_post("/v3/status", &paired)
            .host(host.as_deref())
            .json(json!({"version":3}))
            .send()
            .await;
        assert_eq!(response.status, 403, "{host:?}");
        assert!(!response.has_cors(), "{host:?}");
        response.assert_unsigned();
    }
    assert_eq!(fixture.status(&paired).await.status, 200);
}

#[tokio::test]
async fn web_null_and_missing_origins_are_forbidden_without_cors_headers() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let port = fixture.port;
    let web = [
        "null".to_string(),
        format!("http://127.0.0.1:{port}"),
        "http://localhost".to_string(),
        "https://example.com".to_string(),
        SHOWDOWN.to_string(),
        "chrome-extension://UPPERCASE".to_string(),
        "chrome-extension://".to_string(),
        "safari-web-extension://abc".to_string(),
    ];
    for origin in &web {
        let response = fixture
            .signed_post("/v3/capture", &paired)
            .origin(origin)
            .json(json!({"version":3,"source":SHOWDOWN,"replay":{"id":"web-1","log":BATTLE_LOG}}))
            .send()
            .await;
        assert_eq!(response.status, 403, "{origin}");
        assert!(!response.has_cors(), "{origin}");
        response.assert_unsigned();
        let preflight = Request::new(port, "OPTIONS", "/v3/capture")
            .origin(origin)
            .send()
            .await;
        assert_eq!(preflight.status, 403, "{origin}");
        assert!(!preflight.has_cors(), "{origin}");
    }
    let missing = fixture
        .signed_post("/v3/status", &paired)
        .no_origin()
        .json(json!({"version":3}))
        .send()
        .await;
    assert_eq!(missing.status, 403);
    assert!(!missing.has_cors());
    assert_eq!(fixture.saved_battles(), 0);
}

#[tokio::test]
async fn a_web_origin_cannot_pair_and_leaves_the_code_usable() {
    let fixture = Fixture::new().await;
    let code = fixture.capture.begin_pairing().unwrap().code;
    let response = fixture
        .post("/v3/pair")
        .origin(SHOWDOWN)
        .json(json!({"version":3,"code":code,"name":"Page"}))
        .send()
        .await;
    assert_eq!(response.status, 403);
    assert!(fixture.library().paired_extensions().unwrap().is_empty());
    let accepted = fixture
        .post("/v3/pair")
        .json(json!({"version":3,"code":code,"name":"Extension"}))
        .send()
        .await;
    assert_eq!(accepted.status, 200);
}

#[tokio::test]
async fn preflight_answers_with_cors_for_the_validated_origin_only() {
    let fixture = Fixture::new().await;
    for path in [
        "/v3/pair",
        "/v3/status",
        "/v3/capture",
        "/v3/disconnect",
        "/v3/other",
    ] {
        let response = Request::new(fixture.port, "OPTIONS", path)
            .origin(OTHER_ORIGIN)
            .send()
            .await;
        assert_eq!(response.status, 204, "{path}");
        response.assert_unsigned();
        let head = response.head.to_ascii_lowercase();
        for expected in [
            format!("access-control-allow-origin: {OTHER_ORIGIN}"),
            "access-control-allow-methods: post, options".to_string(),
            "access-control-allow-headers: authorization, content-type".to_string(),
            "access-control-allow-private-network: true".to_string(),
            "access-control-expose-headers: x-vgc-signature".to_string(),
            "vary: origin".to_string(),
            "cache-control: no-store".to_string(),
        ] {
            assert!(head.contains(&expected), "{path}: {expected}");
        }
    }
    for outside in ["/status", "/v2/status", "/v2/pair", "/v4/status"] {
        let response = Request::new(fixture.port, "OPTIONS", outside)
            .origin(ORIGIN)
            .send()
            .await;
        assert_eq!(response.status, 404, "{outside}");
    }
}

#[tokio::test]
async fn version_two_paths_and_bearer_authentication_no_longer_exist() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    for path in ["/v2/pair", "/v2/status", "/v2/capture", "/v2/disconnect"] {
        let response = fixture
            .post(path)
            .authorization(&format!("Bearer {}", paired.token))
            .json(json!({"version":2}))
            .send()
            .await;
        assert_eq!(response.status, 404, "{path}");
    }
    let bearer = fixture
        .post("/v3/status")
        .authorization(&format!("Bearer {}", paired.token))
        .json(json!({"version":3}))
        .send()
        .await;
    bearer.assert_unrecognised();
    assert_eq!(fixture.status(&paired).await.status, 200);
}

#[tokio::test]
async fn method_path_content_type_encoding_and_length_are_enforced() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let body = json!({"version":3});
    let get = Request::new(fixture.port, "GET", "/v3/status")
        .signed(&paired)
        .send()
        .await;
    assert_eq!(get.status, 405);
    let unknown = fixture
        .signed_post("/v3/library", &paired)
        .json(body.clone())
        .send()
        .await;
    assert_eq!(unknown.status, 404);
    let wrong_type = fixture
        .signed_post("/v3/status", &paired)
        .content_type(Some("text/plain"))
        .json(body.clone())
        .send()
        .await;
    assert_eq!(wrong_type.status, 400);
    let missing_type = fixture
        .signed_post("/v3/status", &paired)
        .content_type(None)
        .json(body.clone())
        .send()
        .await;
    assert_eq!(missing_type.status, 400);
    let chunked = fixture
        .signed_post("/v3/status", &paired)
        .header("Transfer-Encoding", "chunked")
        .json(body.clone())
        .send()
        .await;
    assert_eq!(chunked.status, 400);
    assert_eq!(chunked.json()["error"], "invalid_message");
    let empty = fixture.signed_post("/v3/status", &paired).send().await;
    assert_eq!(empty.status, 400);
    let signed_length = fixture
        .signed_post("/v3/status", &paired)
        .declared_length(0)
        .header("Content-Length", "+13")
        .json(body.clone())
        .send()
        .await;
    assert_eq!(signed_length.status, 400);
    let with_charset = fixture
        .signed_post("/v3/status", &paired)
        .content_type(Some("Application/JSON; charset=utf-8"))
        .json(body)
        .send()
        .await;
    assert_eq!(with_charset.status, 200);
    with_charset.assert_verified(&paired);
}

#[tokio::test]
async fn malformed_and_oversized_request_heads_are_refused() {
    let fixture = Fixture::new().await;
    let garbage = send_raw(fixture.port, b"not http\r\n\r\n").await;
    assert_eq!(garbage.status, 400);
    let mut oversized = format!(
        "POST /v3/status HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Padding: ",
        fixture.port
    )
    .into_bytes();
    oversized.extend(vec![b'a'; 9000]);
    oversized.extend_from_slice(b"\r\n\r\n");
    assert_eq!(send_raw(fixture.port, &oversized).await.status, 413);
    let mut many = format!(
        "POST /v3/status HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: {ORIGIN}\r\n",
        fixture.port
    );
    for index in 0..40 {
        many.push_str(&format!("X-{index}: v\r\n"));
    }
    many.push_str("\r\n");
    assert_eq!(send_raw(fixture.port, many.as_bytes()).await.status, 413);
}

#[tokio::test]
async fn pairing_issues_a_token_and_stores_only_its_hash_as_the_key() {
    let fixture = Fixture::new().await;
    let code = fixture.capture.begin_pairing().unwrap().code;
    let response = fixture
        .post("/v3/pair")
        .origin(OTHER_ORIGIN)
        .json(json!({"version":3,"code":code,"name":"  Firefox on desktop  "}))
        .send()
        .await;
    assert_eq!(response.status, 200);
    assert!(
        response
            .head
            .contains(&format!("Access-Control-Allow-Origin: {OTHER_ORIGIN}"))
    );
    response.assert_pairing_signed(&code);
    let reply = response.json();
    assert_eq!(reply["version"], 3);
    assert_eq!(reply["state"], "connected");
    let token = reply["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    assert!(
        token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );
    let library = fixture.library();
    let stored = library.paired_extensions().unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].name, "Firefox on desktop");
    assert_eq!(stored[0].origin, OTHER_ORIGIN);
    let key = library
        .extension_key_by_origin(OTHER_ORIGIN)
        .unwrap()
        .unwrap();
    assert_eq!(key.key_hex, sha256_hex_of(token.as_bytes()));
    assert_ne!(key.key_hex, token);
    let database_bytes = std::fs::read(&fixture.database).unwrap();
    assert!(
        !database_bytes
            .windows(token.len())
            .any(|window| window == token.as_bytes())
    );
    let paired = Paired {
        token: token.to_string(),
        key: Sha256::digest(token.as_bytes()).into(),
        origin: OTHER_ORIGIN.to_string(),
    };
    let status = fixture.status(&paired).await;
    assert_eq!(status.status, 200);
    assert_eq!(status.json()["state"], "connected");
    status.assert_verified(&paired);
}

#[tokio::test]
async fn pairing_replies_are_signed_with_the_code_and_the_wrong_code_gets_no_credentials() {
    let fixture = Fixture::new().await;
    let attempt = |code: String| {
        fixture
            .post("/v3/pair")
            .json(json!({"version":3,"code":code,"name":"Browser"}))
            .send()
    };
    let none_started = attempt("47615-AAAA-AAAA-AAAA-AAAA-AAAA".into()).await;
    assert_eq!(none_started.status, 401);
    assert_eq!(
        none_started.json(),
        json!({"version":3,"state":"error","error":"pairing_rejected","token":null})
    );
    none_started.assert_unsigned();
    let code = fixture.capture.begin_pairing().unwrap().code;
    let wrong = attempt("wrong".into()).await;
    assert_eq!(wrong.status, 401);
    wrong.assert_pairing_signed(&code);
    let impostor = expected_pairing_signature("47615-AAAA-AAAA-AAAA-AAAA-AAAA", 401, &wrong.body);
    assert_ne!(wrong.signature(), Some(impostor.as_str()));
    assert!(fixture.library().paired_extensions().unwrap().is_empty());
}

#[tokio::test]
async fn missing_wrong_expired_and_reused_codes_are_rejected() {
    let fixture = Fixture::new().await;
    let attempt = |code: String| {
        fixture
            .post("/v3/pair")
            .json(json!({"version":3,"code":code,"name":"Browser"}))
            .send()
    };
    assert_eq!(
        attempt("47615-AAAA-AAAA-AAAA-AAAA-AAAA".into())
            .await
            .status,
        401
    );
    fixture.capture.begin_pairing().unwrap();
    assert_eq!(attempt("wrong".into()).await.status, 401);
    fixture
        .capture
        .begin_pairing_for(Duration::from_millis(40))
        .unwrap();
    let expired_code = fixture.capture.overview().unwrap().pairing.unwrap().code;
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert_eq!(attempt(expired_code).await.status, 401);
    assert!(fixture.library().paired_extensions().unwrap().is_empty());
    let code = fixture.capture.begin_pairing().unwrap().code;
    assert_eq!(attempt(code.clone()).await.status, 200);
    let reused = attempt(code).await;
    assert_eq!(reused.status, 401);
    reused.assert_unsigned();
    assert_eq!(fixture.library().paired_extensions().unwrap().len(), 1);
}

#[test]
fn a_panic_while_saving_does_not_block_later_revokes_or_captures() {
    let shared = Arc::new(Shared::new(PathBuf::new()));
    let poisoner = shared.clone();
    let _ = std::thread::spawn(move || {
        let _gate = poisoner.gate.lock();
        panic!("simulated failure while the save gate is held");
    })
    .join();
    assert!(shared.gate.is_poisoned());
    drop(crate::capture::state::locked(&shared.gate));
}

#[tokio::test]
async fn many_wrong_codes_do_not_close_the_window_and_the_right_code_still_pairs() {
    let fixture = Fixture::new().await;
    let offer = fixture.capture.begin_pairing().unwrap();
    for _ in 0..25 {
        let response = fixture
            .post("/v3/pair")
            .json(json!({"version":3,"code":"47615-WRONG-WRONG","name":"Browser"}))
            .send()
            .await;
        assert_eq!(response.status, 401);
        assert_eq!(
            response.json(),
            json!({"version":3,"state":"error","error":"pairing_rejected","token":null})
        );
        response.assert_pairing_signed(&offer.code);
    }
    assert_eq!(
        fixture.capture.overview().unwrap().pairing,
        Some(offer.clone())
    );
    assert!(fixture.library().paired_extensions().unwrap().is_empty());
    let response = fixture
        .post("/v3/pair")
        .json(json!({"version":3,"code":offer.code,"name":"Browser"}))
        .send()
        .await;
    assert_eq!(response.status, 200);
    response.assert_pairing_signed(&offer.code);
    assert_eq!(fixture.capture.overview().unwrap().pairing, None);
    assert_eq!(fixture.library().paired_extensions().unwrap().len(), 1);
}

#[tokio::test]
async fn a_cancelled_pairing_rejects_its_code() {
    let fixture = Fixture::new().await;
    let code = fixture.capture.begin_pairing().unwrap().code;
    fixture.capture.cancel_pairing();
    assert_eq!(fixture.capture.overview().unwrap().pairing, None);
    let response = fixture
        .post("/v3/pair")
        .json(json!({"version":3,"code":code,"name":"Browser"}))
        .send()
        .await;
    assert_eq!(response.status, 401);
    response.assert_unsigned();
}

#[tokio::test]
async fn invalid_pairing_bodies_are_refused_without_consuming_the_code() {
    let fixture = Fixture::new().await;
    let code = fixture.capture.begin_pairing().unwrap().code;
    let long_name = "n".repeat(65);
    for body in [
        json!({"version":3,"code":code,"name":""}),
        json!({"version":3,"code":code,"name":long_name}),
        json!({"version":3,"code":code,"name":"line\nbreak"}),
        json!({"version":3,"code":code}),
        json!({"version":3,"name":"Browser"}),
        json!({"version":3,"code":5,"name":"Browser"}),
        json!({"code":code,"name":"Browser"}),
        json!([1, 2]),
    ] {
        let response = fixture.post("/v3/pair").json(body).send().await;
        assert_eq!(response.status, 400);
        assert_eq!(response.json()["error"], "invalid_message");
        response.assert_pairing_signed(&code);
    }
    for version in [1, 2, 4] {
        let mismatch = fixture
            .post("/v3/pair")
            .json(json!({"version":version,"code":code,"name":"Browser"}))
            .send()
            .await;
        assert_eq!(mismatch.status, 400);
        assert_eq!(mismatch.json()["error"], "version_mismatch");
    }
    let not_json = fixture.post("/v3/pair").raw_body(b"{").send().await;
    assert_eq!(not_json.status, 400);
    let accepted = fixture
        .post("/v3/pair")
        .json(json!({"version":3,"code":code,"name":"Browser"}))
        .send()
        .await;
    assert_eq!(accepted.status, 200);
}

#[tokio::test]
async fn the_seventeenth_extension_conflicts_and_repairing_an_origin_replaces_its_key() {
    let fixture = Fixture::new().await;
    let mut pairings = Vec::new();
    for index in 0..16 {
        pairings.push(
            fixture
                .pair_from(&format!("chrome-extension://extension{index}"), "Browser")
                .await,
        );
    }
    let code = fixture.capture.begin_pairing().unwrap().code;
    let overflow = fixture
        .post("/v3/pair")
        .origin("chrome-extension://overflow")
        .json(json!({"version":3,"code":code,"name":"Seventeenth"}))
        .send()
        .await;
    assert_eq!(overflow.status, 409);
    assert!(overflow.json()["token"].is_null());
    overflow.assert_pairing_signed(&code);
    assert_eq!(fixture.library().paired_extensions().unwrap().len(), 16);
    let replacement = fixture
        .pair_from("chrome-extension://extension3", "Renamed")
        .await;
    assert_ne!(replacement.token, pairings[3].token);
    fixture.status(&pairings[3]).await.assert_unrecognised();
    let fresh = fixture.status(&replacement).await;
    assert_eq!(fresh.status, 200);
    fresh.assert_verified(&replacement);
    let stored = fixture.library().paired_extensions().unwrap();
    assert_eq!(stored.len(), 16);
    assert!(stored.iter().any(|extension| extension.name == "Renamed"));
}

#[tokio::test]
async fn unknown_origins_and_unverifiable_credentials_are_revoked_and_unsigned() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let body = json!({"version":3});
    let missing_header = fixture.post("/v3/status").json(body.clone()).send().await;
    let malformed = fixture
        .post("/v3/status")
        .authorization("VGC3 ts=1, nonce=short, mac=00")
        .json(body.clone())
        .send()
        .await;
    let unknown_origin = fixture
        .signed_post("/v3/status", &paired)
        .origin(OTHER_ORIGIN)
        .json(body.clone())
        .send()
        .await;
    let wrong_key = fixture
        .signed_post("/v3/status", &paired)
        .tampered(|signing| signing.key = [7; 32])
        .json(body.clone())
        .send()
        .await;
    let stolen_token_as_key = fixture
        .signed_post("/v3/status", &paired)
        .tampered(|signing| {
            signing.key = decode_token(&paired.token);
        })
        .json(body)
        .send()
        .await;
    for response in [
        missing_header,
        malformed,
        unknown_origin,
        wrong_key,
        stolen_token_as_key,
    ] {
        response.assert_unrecognised();
    }
    assert_eq!(fixture.status(&paired).await.status, 200);
}

fn decode_token(token: &str) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    for (slot, pair) in bytes.iter_mut().zip(token.as_bytes().chunks(2)) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    }
    bytes
}

#[tokio::test]
async fn every_signed_field_is_bound_to_the_mac() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let body = json!({"version":3});
    let tampers: [(&str, Tamper); 5] = [
        ("method", |signing| signing.method = Some("GET".into())),
        ("path", |signing| {
            signing.path = Some("/v3/capture".into());
        }),
        ("origin", |signing| {
            signing.origin = Some(OTHER_ORIGIN.into());
        }),
        ("host", |signing| {
            signing.host = Some("127.0.0.1:1".into());
        }),
        ("body", |signing| {
            signing.body = Some(br#"{"version":3,"x":1}"#.to_vec());
        }),
    ];
    for (field, change) in tampers {
        let response = fixture
            .signed_post("/v3/status", &paired)
            .tampered(change)
            .json(body.clone())
            .send()
            .await;
        assert_eq!(response.status, 401, "{field}");
        response.assert_unrecognised();
    }
    assert_eq!(fixture.status(&paired).await.status, 200);
}

#[tokio::test]
async fn a_signature_over_a_different_timestamp_or_nonce_than_sent_is_rejected() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let request = fixture
        .signed_post("/v3/status", &paired)
        .json(json!({"version":3}));
    let header = request.authorization_header().unwrap();
    let swapped_nonce = header.replace(
        request.signing.as_ref().unwrap().nonce.as_str(),
        "ZZZZZZZZZZZZZZZZZZZZZZ",
    );
    let swapped_timestamp = header.replace(
        request.signing.as_ref().unwrap().timestamp.as_str(),
        &(now_milliseconds() + 1).to_string(),
    );
    for forged in [swapped_nonce, swapped_timestamp] {
        let response = fixture
            .post("/v3/status")
            .authorization(&forged)
            .json(json!({"version":3}))
            .send()
            .await;
        response.assert_unrecognised();
    }
}

#[tokio::test]
async fn origins_are_signed_exactly_as_sent_but_matched_normalized() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let with_slash = format!("{ORIGIN}/");
    let accepted = fixture
        .signed_post("/v3/status", &paired)
        .origin(&with_slash)
        .json(json!({"version":3}))
        .send()
        .await;
    assert_eq!(accepted.status, 200);
    accepted.assert_verified(&paired);
    let signed_normalized = fixture
        .signed_post("/v3/status", &paired)
        .origin(&with_slash)
        .tampered(|signing| signing.origin = Some(ORIGIN.into()))
        .json(json!({"version":3}))
        .send()
        .await;
    signed_normalized.assert_unrecognised();
}

#[tokio::test]
async fn stale_and_future_timestamps_are_rejected_and_the_window_edges_are_accepted() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let now = now_milliseconds();
    for (offset, accepted) in [
        (-61_000i64, false),
        (61_000, false),
        (-3_600_000, false),
        (3_600_000, false),
        (-55_000, true),
        (55_000, true),
    ] {
        let timestamp = now.checked_add_signed(offset).unwrap().to_string();
        let response = fixture
            .signed_post("/v3/status", &paired)
            .tampered(|signing| signing.timestamp = timestamp)
            .json(json!({"version":3}))
            .send()
            .await;
        if accepted {
            assert_eq!(response.status, 200, "{offset}");
            response.assert_verified(&paired);
        } else {
            response.assert_unrecognised();
        }
    }
    let epoch = fixture
        .signed_post("/v3/status", &paired)
        .tampered(|signing| signing.timestamp = "0".into())
        .json(json!({"version":3}))
        .send()
        .await;
    epoch.assert_unrecognised();
}

#[tokio::test]
async fn a_replayed_nonce_is_rejected_per_extension() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let other = fixture.pair_from(OTHER_ORIGIN, "Other").await;
    let nonce = "REPLAYREPLAYREPLAYREPL";
    let send = |paired: &Paired| {
        fixture
            .signed_post("/v3/status", paired)
            .tampered(|signing| signing.nonce = nonce.into())
            .json(json!({"version":3}))
            .send()
    };
    let first = send(&paired).await;
    assert_eq!(first.status, 200);
    first.assert_verified(&paired);
    send(&paired).await.assert_unrecognised();
    send(&paired).await.assert_unrecognised();
    let elsewhere = send(&other).await;
    assert_eq!(elsewhere.status, 200);
    elsewhere.assert_verified(&other);
    assert_eq!(fixture.status(&paired).await.status, 200);
}

#[tokio::test]
async fn a_captured_request_cannot_be_replayed_to_save_twice() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let nonce = fresh_nonce();
    let send = || {
        fixture
            .signed_post("/v3/capture", &paired)
            .tampered(|signing| signing.nonce = nonce.clone())
            .json(
                json!({"version":3,"source":SHOWDOWN,"replay":{"id":"replay-1","log":BATTLE_LOG}}),
            )
            .send()
    };
    let first = send().await;
    assert_eq!(first.status, 200);
    assert_eq!(first.json()["result"]["saved"], 1);
    send().await.assert_unrecognised();
    assert_eq!(fixture.saved_battles(), 1);
    let overview = fixture.capture.overview().unwrap();
    assert_eq!((overview.received, overview.duplicates), (1, 0));
}

#[tokio::test]
async fn a_revoked_extension_is_refused_immediately_and_unsigned() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    assert_eq!(fixture.status(&paired).await.status, 200);
    let id = fixture.library().paired_extensions().unwrap()[0].id;
    fixture.capture.revoke(id).await.unwrap();
    fixture.status(&paired).await.assert_unrecognised();
    fixture
        .capture_valid(&paired, "revoked-1")
        .await
        .assert_unrecognised();
    assert_eq!(fixture.saved_battles(), 0);
}

#[tokio::test]
async fn an_extension_revoked_while_its_verified_request_waits_is_refused_unsigned() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("library.db");
    Library::open(&database).unwrap();
    let shared = Arc::new(Shared::new(database.clone()));
    let bound = start(&[0], shared.clone()).await.unwrap();
    let code = crate::capture::state::locked(&shared.pairing)
        .begin(bound.port, Duration::from_secs(120), Instant::now())
        .code;
    let pairing = Request::new(bound.port, "POST", "/v3/pair")
        .json(json!({"version":3,"code":code,"name":"Browser"}))
        .send()
        .await;
    let token = pairing.json()["token"].as_str().unwrap().to_string();
    let paired = Paired {
        key: Sha256::digest(token.as_bytes()).into(),
        token,
        origin: ORIGIN.into(),
    };
    let (holding, held) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let gate_owner = shared.clone();
    let holder = std::thread::spawn(move || {
        let _gate = crate::capture::state::locked(&gate_owner.gate);
        holding.send(()).unwrap();
        let _ = released.recv();
    });
    held.recv().unwrap();
    let waiting = tokio::spawn(
        Request::new(bound.port, "POST", "/v3/status")
            .signed(&paired)
            .json(json!({"version":3}))
            .send(),
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    let library = Library::open(&database).unwrap();
    let id = library.paired_extensions().unwrap()[0].id;
    assert!(library.revoke_extension(id).unwrap());
    release.send(()).unwrap();
    holder.join().unwrap();
    waiting.await.unwrap().assert_unrecognised();
    bound.task.abort();
}

#[tokio::test]
async fn pausing_refuses_signed_requests_with_a_signed_paused_answer_and_saves_nothing() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    fixture.capture.set_paused(true).await.unwrap();
    let status = fixture.status(&paired).await;
    assert_eq!(status.status, 503);
    assert_eq!(
        status.json(),
        json!({"version":3,"state":"paused","error":"paused","result":null})
    );
    status.assert_verified(&paired);
    let capture = fixture.capture_valid(&paired, "paused-1").await;
    assert_eq!(capture.status, 503);
    assert_eq!(capture.json()["state"], "paused");
    assert_eq!(capture.json()["error"], "paused");
    capture.assert_verified(&paired);
    assert_eq!(fixture.saved_battles(), 0);
    assert!(fixture.capture.overview().unwrap().paused);
    fixture.capture.set_paused(false).await.unwrap();
    assert_eq!(fixture.capture_valid(&paired, "paused-1").await.status, 200);
    assert_eq!(fixture.saved_battles(), 1);
}

#[tokio::test]
async fn a_wrong_or_missing_source_is_refused_with_a_signed_answer_and_nothing_is_saved() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let replay = json!({"id":"source-1","log":BATTLE_LOG});
    for source in [
        Value::Null,
        json!("https://play.pokemonshowdown.com/"),
        json!("https://play.pokemonshowdown.com/battle-gen9vgc-1"),
        json!("http://play.pokemonshowdown.com"),
        json!("https://replay.pokemonshowdown.com"),
        json!("https://example.com"),
        json!(""),
        json!(7),
        json!(["https://play.pokemonshowdown.com"]),
    ] {
        let response = fixture
            .capture_battle(&paired, source.clone(), replay.clone())
            .await;
        assert_eq!(response.status, 400, "{source}");
        assert_eq!(response.json()["error"], "invalid_message", "{source}");
        response.assert_verified(&paired);
    }
    assert_eq!(fixture.saved_battles(), 0);
    let missing_replay = fixture
        .signed_post("/v3/capture", &paired)
        .json(json!({"version":3,"source":SHOWDOWN}))
        .send()
        .await;
    assert_eq!(missing_replay.status, 400);
    missing_replay.assert_verified(&paired);
    for version in [1, 2, 4] {
        let mismatch = fixture
            .signed_post("/v3/capture", &paired)
            .json(json!({"version":version,"source":SHOWDOWN,"replay":replay}))
            .send()
            .await;
        assert_eq!(mismatch.status, 400);
        assert_eq!(mismatch.json()["error"], "version_mismatch");
        mismatch.assert_verified(&paired);
    }
}

#[tokio::test]
async fn captures_are_saved_once_and_duplicates_are_counted() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let first = fixture.capture_valid(&paired, "synthetic-auto-1").await;
    assert_eq!(first.status, 200);
    assert_eq!(first.json()["state"], "connected");
    assert_eq!(first.json()["result"]["saved"], 1);
    assert_eq!(first.json()["result"]["duplicates"], 0);
    first.assert_verified(&paired);
    let second = fixture.capture_valid(&paired, "synthetic-auto-1").await;
    assert_eq!(second.status, 200);
    assert_eq!(second.json()["result"]["saved"], 0);
    assert_eq!(second.json()["result"]["duplicates"], 1);
    second.assert_verified(&paired);
    assert_eq!(fixture.saved_battles(), 1);
    let overview = fixture.capture.overview().unwrap();
    assert_eq!((overview.received, overview.duplicates), (1, 1));
    assert_eq!(overview.last_error, None);
    assert!(overview.extensions[0].last_seen_seconds_ago < 5);
}

#[tokio::test]
async fn replays_that_are_not_battles_are_unprocessable_with_a_signed_answer() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    for replay in [
        json!({"id":"bad-1","log":"not a battle"}),
        json!({"id":"bad-2"}),
        json!(5),
        json!("text"),
    ] {
        let response = fixture
            .capture_battle(&paired, json!(SHOWDOWN), replay)
            .await;
        assert_eq!(response.status, 422);
        assert_eq!(response.json()["error"], "invalid_replay");
        assert_eq!(response.json()["state"], "error");
        response.assert_verified(&paired);
    }
    assert_eq!(fixture.saved_battles(), 0);
    assert_eq!(
        fixture.capture.overview().unwrap().last_error,
        Some(crate::capture::CaptureFailure::InvalidReplay)
    );
    assert_eq!(fixture.capture_valid(&paired, "good-1").await.status, 200);
    assert_eq!(fixture.capture.overview().unwrap().last_error, None);
}

#[tokio::test]
async fn bodies_over_the_limits_are_refused_without_being_kept_and_signed_when_verified() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let capture = fixture
        .signed_post("/v3/capture", &paired)
        .raw_body(&vec![b'a'; MAX_BYTES + 1])
        .send()
        .await;
    assert_eq!(capture.status, 413);
    assert!(capture.has_cors());
    capture.assert_verified(&paired);
    let status = fixture
        .signed_post("/v3/status", &paired)
        .raw_body(&vec![b'a'; 4097])
        .send()
        .await;
    assert_eq!(status.status, 413);
    status.assert_verified(&paired);
    let forged = fixture
        .signed_post("/v3/status", &paired)
        .tampered(|signing| signing.key = [1; 32])
        .raw_body(&vec![b'a'; 4097])
        .send()
        .await;
    forged.assert_unrecognised();
    let far_too_large = fixture
        .signed_post("/v3/capture", &paired)
        .declared_length(MAX_BYTES * 2 + 1)
        .send()
        .await;
    assert_eq!(far_too_large.status, 413);
    far_too_large.assert_unsigned();
    let control_too_large = fixture
        .signed_post("/v3/status", &paired)
        .declared_length(8193)
        .send()
        .await;
    assert_eq!(control_too_large.status, 413);
    control_too_large.assert_unsigned();
    assert_eq!(fixture.saved_battles(), 0);
}

#[tokio::test]
async fn an_oversized_pairing_body_is_refused_before_it_is_read() {
    let fixture = Fixture::new().await;
    let unopened = fixture.post("/v3/pair").declared_length(4097).send().await;
    assert_eq!(unopened.status, 413);
    unopened.assert_unsigned();
    let code = fixture.capture.begin_pairing().unwrap().code;
    let opened = fixture.post("/v3/pair").declared_length(4097).send().await;
    assert_eq!(opened.status, 413);
    opened.assert_pairing_signed(&code);
    let accepted = fixture
        .post("/v3/pair")
        .json(json!({"version":3,"code":code,"name":"Browser"}))
        .send()
        .await;
    assert_eq!(accepted.status, 200);
}

#[tokio::test]
async fn the_sixty_first_signed_request_in_a_minute_is_rate_limited_with_a_signed_answer() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    let other = fixture
        .pair_from("chrome-extension://secondextension", "Other")
        .await;
    for _ in 0..60 {
        assert_eq!(fixture.status(&paired).await.status, 200);
    }
    let limited = fixture.status(&paired).await;
    assert_eq!(limited.status, 429);
    assert_eq!(limited.json()["error"], "rate_limited");
    limited.assert_verified(&paired);
    let capture = fixture.capture_valid(&paired, "limited-1").await;
    assert_eq!(capture.status, 429);
    capture.assert_verified(&paired);
    assert_eq!(fixture.saved_battles(), 0);
    let unaffected = fixture.status(&other).await;
    assert_eq!(unaffected.status, 200);
    unaffected.assert_verified(&other);
}

#[tokio::test]
async fn disconnecting_deletes_the_record_even_while_paused_and_signs_the_answer() {
    let fixture = Fixture::new().await;
    let paired = fixture.pair().await;
    fixture.capture.set_paused(true).await.unwrap();
    let response = fixture
        .signed_post("/v3/disconnect", &paired)
        .json(json!({"version":3}))
        .send()
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["state"], "revoked");
    response.assert_verified(&paired);
    assert!(fixture.library().paired_extensions().unwrap().is_empty());
    assert!(
        fixture
            .library()
            .extension_key_by_origin(ORIGIN)
            .unwrap()
            .is_none()
    );
    fixture.capture.set_paused(false).await.unwrap();
    fixture.status(&paired).await.assert_unrecognised();
}

#[tokio::test]
async fn the_listener_falls_back_to_the_next_port_when_the_first_is_taken() {
    let taken = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let taken_port = taken.local_addr().unwrap().port();
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("library.db");
    Library::open(&database).unwrap();
    let capture = Capture::new(database);
    capture.start(&[taken_port, 0]).await;
    let ListenerState::Listening { port } = capture.overview().unwrap().listener else {
        panic!("a free port must be used");
    };
    assert_ne!(port, taken_port);
    let code = capture.begin_pairing().unwrap().code;
    assert!(code.starts_with(&format!("{port}-")));
    let response = Request::new(port, "POST", "/v3/pair")
        .origin(ORIGIN)
        .json(json!({"version":3,"code":code,"name":"Browser"}))
        .send()
        .await;
    assert_eq!(response.status, 200);
    response.assert_pairing_signed(&code);
    drop(taken);
}

#[tokio::test]
async fn pairing_is_unavailable_when_no_port_can_be_bound() {
    let blocker = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let blocked = blocker.local_addr().unwrap().port();
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("library.db");
    Library::open(&database).unwrap();
    let capture = Capture::new(database);
    assert_eq!(
        capture.overview().unwrap().listener,
        ListenerState::Starting
    );
    capture.start(&[blocked]).await;
    assert_eq!(
        capture.overview().unwrap().listener,
        ListenerState::Unavailable
    );
    assert!(capture.begin_pairing().is_err());
}

#[test]
fn the_default_candidates_are_the_five_contract_ports() {
    assert_eq!(PORTS, [47615, 47616, 47617, 47618, 47619]);
}

#[tokio::test]
async fn at_most_four_connections_are_served_at_once() {
    let fixture = Fixture::new().await;
    let mut idle = Vec::new();
    for _ in 0..4 {
        idle.push(
            TcpStream::connect((Ipv4Addr::LOCALHOST, fixture.port))
                .await
                .unwrap(),
        );
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut fifth = TcpStream::connect((Ipv4Addr::LOCALHOST, fixture.port))
        .await
        .unwrap();
    let _ = fifth.write_all(b"POST /v3/status HTTP/1.1\r\n\r\n").await;
    let mut received = Vec::new();
    let finished =
        tokio::time::timeout(Duration::from_secs(2), fifth.read_to_end(&mut received)).await;
    assert!(finished.is_ok());
    assert!(received.is_empty());
    drop(idle);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let paired = fixture.pair().await;
    assert_eq!(fixture.status(&paired).await.status, 200);
}

#[tokio::test]
async fn connections_that_do_not_finish_their_head_are_closed_after_the_deadline() {
    let fixture = Fixture::new().await;
    let port = fixture.port;
    let closed_without_reply = |partial: &'static [u8]| async move {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        stream.write_all(partial).await.unwrap();
        let started = Instant::now();
        let mut received = Vec::new();
        let finished = tokio::time::timeout(
            HEAD_DEADLINE + Duration::from_secs(5),
            stream.read_to_end(&mut received),
        )
        .await;
        assert!(finished.is_ok());
        assert!(received.is_empty());
        started.elapsed()
    };
    let (silent, trickling) = tokio::join!(
        closed_without_reply(b""),
        closed_without_reply(b"POST /v3/status HTTP/1.1\r\nHost: 127.0.0.1")
    );
    for elapsed in [silent, trickling] {
        assert!(
            elapsed >= HEAD_DEADLINE - Duration::from_millis(200),
            "{elapsed:?}"
        );
        assert!(
            elapsed < HEAD_DEADLINE + Duration::from_secs(3),
            "{elapsed:?}"
        );
    }
    let paired = fixture.pair().await;
    assert_eq!(fixture.status(&paired).await.status, 200);
}

#[tokio::test]
async fn overview_reports_pairing_progress_and_connected_extensions() {
    let fixture = Fixture::new().await;
    let initial = fixture.capture.overview().unwrap();
    assert!(!initial.paused);
    assert_eq!(initial.pairing, None);
    assert!(initial.extensions.is_empty());
    let before = Instant::now();
    let offer = fixture.capture.begin_pairing().unwrap();
    assert!(offer.expires >= before + Duration::from_secs(120));
    assert!(offer.expires <= Instant::now() + Duration::from_secs(120));
    assert_eq!(fixture.capture.overview().unwrap().pairing, Some(offer));
    let paired = fixture.pair_from(OTHER_ORIGIN, "Firefox").await;
    let overview = fixture.capture.overview().unwrap();
    assert_eq!(overview.pairing, None);
    assert_eq!(overview.extensions.len(), 1);
    assert_eq!(overview.extensions[0].name, "Firefox");
    assert_eq!(overview.extensions[0].origin, OTHER_ORIGIN);
    assert_eq!(paired.token.len(), 64);
}

#[tokio::test]
async fn dropping_the_capture_service_stops_the_listener() {
    let fixture = Fixture::new().await;
    let port = fixture.port;
    drop(fixture);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .is_err()
    );
}
