use super::*;
#[test]
fn provider_boundaries() {
    assert_eq!(
        replay_url("https://replay.pokemonshowdown.com/gen9-test-123-secret")
            .unwrap()
            .path(),
        "/gen9-test-123-secret.json"
    );
    for perspective in ["p1", "p2"] {
        let url = replay_url(&format!(
            "https://replay.pokemonshowdown.com/gen9vgc2026regmbo3-2722837645?{perspective}"
        ))
        .unwrap();
        assert_eq!(
            url.as_str(),
            "https://replay.pokemonshowdown.com/gen9vgc2026regmbo3-2722837645.json"
        );
    }
    for value in [
        "http://replay.pokemonshowdown.com/gen9-1",
        "https://user@replay.pokemonshowdown.com/gen9-1",
        "https://127.0.0.1/gen9-1",
        "https://replay.pokemonshowdown.com/gen9-1?token=x",
        "https://replay.pokemonshowdown.com/gen9-1?p3",
        "https://replay.pokemonshowdown.com/gen9-1?p2&token=x",
        "https://replay.pokemonshowdown.com/gen9-1?p2=x",
        "https://replay.pokemonshowdown.com/gen9-1?",
        "https://replay.pokemonshowdown.com/gen9-1?p2#turn",
        "https://replay.pokemonshowdown.com/a/../gen9-1",
        "https://replay.pokemonshowdown.com/gen9%2d1",
    ] {
        assert!(replay_url(value).is_err());
    }
    for address in [
        "127.0.0.1",
        "10.0.0.1",
        "169.254.1.1",
        "100.64.0.1",
        "192.0.2.1",
        "198.51.100.1",
        "203.0.113.1",
        "::1",
        "::ffff:127.0.0.1",
        "2001:db8::1",
    ] {
        assert!(!public_address(address.parse().unwrap()));
    }
    assert!(public_address("8.8.8.8".parse().unwrap()));
}
#[test]
fn streaming_interrupt_limit_cancel() {
    struct Interrupted;
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::UnexpectedEof.into())
        }
    }
    let cancel = AtomicBool::new(false);
    assert!(bounded_read(Interrupted, &cancel, |_| {}).is_err());
    assert_eq!(
        bounded_read(&vec![0; MAX_BYTES + 1][..], &cancel, |_| {})
            .unwrap_err()
            .code,
        ErrorCode::LimitExceeded
    );
    cancel.store(true, Ordering::SeqCst);
    assert_eq!(
        bounded_read(&b"x"[..], &cancel, |_| {}).unwrap_err().code,
        ErrorCode::Cancelled
    );
}
