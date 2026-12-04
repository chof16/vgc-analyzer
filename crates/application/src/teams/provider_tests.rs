use super::*;
#[test]
fn exact_endpoints_preserve_authorized_secrets_and_reject_unsafe_urls() {
    assert_eq!(
        location("https://psim.us/t/1234567-abcdefghijklmnopqrst")
            .unwrap()
            .url
            .query_pairs()
            .find(|(k, _)| k == "password")
            .unwrap()
            .1,
        "abcdefghijklmnopqrst"
    );
    assert_eq!(
        location("https://www.vrpastes.com/Ab12Cd34").unwrap().host,
        "vrpaste-backend.vercel.app"
    );
    for url in [
        "https://www.vrpastes.com/",
        "https://vrpaste-backend.vercel.app/api/paste/Ab12Cd34",
        "https://pokepast.es:443/0123456789abcdef",
        "https://psim.us/t/123?x=1",
        "https://psim.us/t/123-secret",
        "https://psim.us/t/../123",
        "https://127.0.0.1/t/123",
        "https://user@psim.us/t/123",
        "https://psim.us/t/%31",
        "https://pokepast.es/0123456789abcdef//",
    ] {
        assert!(location(url).is_err(), "{url}");
    }
}
#[test]
fn json_providers_fail_closed_and_disclose_missing_omission_provenance() {
    let vr = location("https://www.vrpastes.com/Ab12Cd34").unwrap();
    let acquired = decode(
        &vr,
        br#"{"teams":[{"species":"Pikachu","moves":["Protect"]}],"hasPassword":false}"#,
    )
    .unwrap();
    assert!(acquired.note.unwrap().contains("provider-reported"));
    assert!(!acquired.text.contains("IVs:"));
    for bytes in [
        br#"{"hasPassword":true,"teams":[]}"#.as_slice(),
        b"<html>error</html>",
        br#"{"teams":[{"species":"Pikachu","moves":"bad"}]}"#,
    ] {
        assert!(decode(&vr, bytes).is_err());
    }
    let sd = location("https://psim.us/t/1234567").unwrap();
    assert!(
        decode(&sd, br#"]{"team":"Pikachu||||protect"}"#)
            .unwrap()
            .original
            .is_some()
    );
    assert!(decode(&sd, br#"]{"actionerror":"secret error"}"#).is_err());
}
