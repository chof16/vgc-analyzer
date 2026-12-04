use super::*;

fn open(pairing: &mut Pairing, now: Instant) -> String {
    pairing.begin(47615, PAIRING_TTL, now).code
}

#[test]
fn codes_use_the_grouped_crockford_format_with_the_port_prefix() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    let offer = pairing.begin(47615, PAIRING_TTL, now);
    assert_eq!(offer.expires, now + Duration::from_secs(120));
    let parts: Vec<&str> = offer.code.split('-').collect();
    assert_eq!(parts.len(), 6);
    assert_eq!(parts[0], "47615");
    for group in &parts[1..] {
        assert_eq!(group.len(), 4);
        assert!(group.bytes().all(|byte| ALPHABET.contains(&byte)));
    }
}

#[test]
fn the_signing_key_derives_from_the_canonical_code_and_survives_until_the_window_closes() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    assert_eq!(pairing.signing_key(), None);
    let code = open(&mut pairing, now);
    let (port, characters) = code.split_once('-').unwrap();
    let canonical = format!("{port}-{}", characters.replace('-', ""));
    assert_eq!(canonical.len(), "47615-".len() + CODE_LENGTH);
    let key = pairing.signing_key().unwrap();
    assert_eq!(key, pairing_key(&canonical));
    assert!(!pairing.accept("47615-WRONG", now));
    assert_eq!(pairing.signing_key(), Some(key));
    assert!(pairing.accept(&code, now));
    assert_eq!(pairing.signing_key(), None);
    open(&mut pairing, now);
    assert_ne!(pairing.signing_key(), Some(key));
    pairing.cancel();
    assert_eq!(pairing.signing_key(), None);
}

#[test]
fn consecutive_codes_differ() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    assert_ne!(open(&mut pairing, now), open(&mut pairing, now));
}

#[test]
fn a_correct_code_is_accepted_once_with_or_without_dashes_and_case() {
    let now = Instant::now();
    for variant in [
        |code: &str| code.to_string(),
        |code: &str| code.replace('-', ""),
        |code: &str| code.to_lowercase(),
        |code: &str| format!("  {code}  "),
    ] {
        let mut pairing = Pairing::default();
        let code = open(&mut pairing, now);
        assert!(pairing.accept(&variant(&code), now));
        assert!(!pairing.accept(&code, now));
    }
}

#[test]
fn crockford_lookalikes_are_equivalent() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    pairing.window = Some(Window {
        canonical: "4761500111ABCDEFGHJKMNPQRST".into(),
        key: [0; 32],
        offer: PairingOffer {
            code: String::new(),
            expires: now + PAIRING_TTL,
        },
    });
    assert!(pairing.accept("47615-OOIL-1ABC-DEFG-HJKM-NPQRST", now));
}

#[test]
fn an_expired_code_is_rejected_and_the_window_closes() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    let code = open(&mut pairing, now);
    let later = now + PAIRING_TTL;
    assert!(!pairing.accept(&code, later));
    assert_eq!(pairing.view(later), None);
    assert_eq!(pairing.signing_key(), None);
}

#[test]
fn a_cancelled_or_never_started_pairing_rejects_every_code() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    assert!(!pairing.accept("anything", now));
    let code = open(&mut pairing, now);
    pairing.cancel();
    assert!(!pairing.accept(&code, now));
}

#[test]
fn oversized_submissions_are_rejected_without_closing_the_window() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    let offer = pairing.begin(47615, PAIRING_TTL, now);
    assert!(!pairing.accept(&"A".repeat(500), now));
    assert_eq!(pairing.view(now), Some(offer));
}

#[test]
fn the_view_keeps_the_offer_until_expiry() {
    let mut pairing = Pairing::default();
    let now = Instant::now();
    let offer = pairing.begin(47615, PAIRING_TTL, now);
    assert_eq!(
        pairing.view(now + Duration::from_secs(30)),
        Some(offer.clone())
    );
    assert_eq!(pairing.view(now + Duration::from_secs(121)), None);
    assert_eq!(pairing.view(now), None);
}
