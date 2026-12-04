use super::*;
const LOG: &str =
    "|player|p1|Alice\n|player|p2|Bob\n|tier|Synthetic doubles\n|start\n|turn|1\n|win|Alice";
#[test]
fn valid_and_unknown() {
    assert_eq!(
        prepare(LOG.as_bytes(), "local").unwrap()[0].outcome,
        Outcome::P1Win
    );
    assert_eq!(
        prepare(LOG.split("|win|").next().unwrap().as_bytes(), "local").unwrap()[0].outcome,
        Outcome::Unknown
    );
    let json = serde_json::json!([{ "id": "synthetic-1-secret", "log": LOG, "bestOf": 1 }]);
    let result = prepare(json.to_string().as_bytes(), "extension-export").unwrap();
    assert_eq!(result.len(), 1);
    assert!(!result[0].identity_hash.as_ref().unwrap().contains("secret"));
}
#[test]
fn hostile_boundaries() {
    for bytes in [
        b"<html>error</html>".as_slice(),
        b"\xff",
        b"{\"log\":\"x\"",
        b"[1]",
        b"{\"log\":null}",
        b"PK\x03\x04",
    ] {
        assert!(prepare(bytes, "local").is_err());
    }
    assert!(preflight(&vec![b'a'; MAX_BYTES + 1], false).is_err());
    assert!(
        preflight(
            format!("{}0{}", "[".repeat(33), "]".repeat(33)).as_bytes(),
            true
        )
        .is_err()
    );
    assert!(
        preflight(
            format!("\"{}\"", "a".repeat(MAX_STRING + 1)).as_bytes(),
            true
        )
        .is_err()
    );
    assert!(prepare(format!("{LOG}\n|tie|").as_bytes(), "local").is_err());
    assert!(prepare(format!("{LOG}\n|c|x|\0").as_bytes(), "local").is_err());
}
#[test]
fn previews_are_bounded_protocol_evidence_not_metadata_or_selections() {
    let roster =
        "|poke|p1|Gholdengo, L50|\n|poke|p1|Gholdengo, L50|\n|poke|p2|Flutter Mane, L50|\n";
    let text = LOG.replace("|start", &format!("{roster}|start"));
    let record = prepare(text.as_bytes(), "local").unwrap().remove(0);
    assert_eq!(
        record.preview.p1,
        ["Gholdengo", "Gholdengo"],
        "duplicate species remain distinct preview slots"
    );
    assert_eq!(record.preview.p2, ["Flutter Mane"]);
    let json = serde_json::json!({"log": LOG, "p1Team": ["Unverified species"]});
    assert!(
        prepare(json.to_string().as_bytes(), "local").unwrap()[0]
            .preview
            .p1
            .is_empty()
    );
    let reset = text.replace("|start", "|clearpoke\n|poke|p1|Incineroar, L50|\n|start");
    assert_eq!(
        prepare(reset.as_bytes(), "local").unwrap()[0].preview.p1,
        ["Incineroar"]
    );
    for invalid in [
        "|poke|p3|Pikachu|".to_owned(),
        "|poke|p1|, L50|".to_owned(),
        "|poke|p1|Pikachu|\n".repeat(7),
    ] {
        assert!(
            prepare(
                LOG.replace("|start", &format!("{invalid}\n|start"))
                    .as_bytes(),
                "local"
            )
            .is_err()
        );
    }
}
#[test]
fn empty_player_updates_do_not_erase_established_participants_or_results() {
    for winner in ["Alice", "Bob"] {
        let text = format!(
            "{}\n|player|p1||\n|player|p2||",
            LOG.replace("|win|Alice", &format!("|win|{winner}"))
        );
        let json =
            serde_json::json!({ "id": "gen9championsvgc2026regmcbo3-123-synthetic", "log": text });
        let record = prepare(json.to_string().as_bytes(), "showdown-url")
            .unwrap()
            .remove(0);
        assert_eq!(record.p1.as_deref(), Some("Alice"));
        assert_eq!(record.p2.as_deref(), Some("Bob"));
        assert_eq!(
            record.outcome,
            if winner == "Alice" {
                Outcome::P1Win
            } else {
                Outcome::P2Win
            }
        );
    }
    assert!(
        prepare(
            LOG.replace("|player|p2|Bob", "|player|p2||").as_bytes(),
            "local-file"
        )
        .is_err()
    );
}
#[test]
fn series_grouping_requires_an_explicit_bounded_banner() {
    let first = "|uhtml|bestof|<h2><strong>Game 1</strong> of <a href=\"/game-bestof3-gen9test-123\">a best-of-3</a></h2>";
    let one = prepare(format!("{first}\n{LOG}").as_bytes(), "local")
        .unwrap()
        .remove(0);
    let two = prepare(
        format!("{}\n{LOG}", first.replace("Game 1", "Game 2")).as_bytes(),
        "local",
    )
    .unwrap()
    .remove(0);
    assert_eq!(
        one.series.as_ref().unwrap().id,
        two.series.as_ref().unwrap().id
    );
    assert_eq!(two.series.unwrap().game, 2);
    assert!(!one.series.unwrap().id.contains("gen9test"));
    let unlinked = prepare(
        LOG.replace("Synthetic doubles", "VGC (Bo3)").as_bytes(),
        "local",
    )
    .unwrap();
    assert!(unlinked[0].series.is_none());
    for invalid in [
        first.replace("Game 1", "Game 0"),
        first.replace("a best-of-3", "a best-of-5"),
        first.replace("</h2>", "<script>evil()</script></h2>"),
    ] {
        assert!(series_banner(&invalid).is_none());
    }
}
