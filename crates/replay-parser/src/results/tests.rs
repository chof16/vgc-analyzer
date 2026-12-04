use super::*;
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));
fn summary() -> BattleSummary {
    let record = crate::prepare(LOG.as_bytes(), "synthetic")
        .unwrap()
        .remove(0);
    BattleSummary {
        id: "test".into(),
        format: record.format,
        p1: record.p1,
        p2: record.p2,
        outcome: Outcome::Unknown,
        source: "synthetic".into(),
        imported_at: "2026-11-04T10:00:00Z".into(),
        parser_version: vgc_core::PARSER_VERSION.into(),
        warnings: vec![],
        series: Some(vgc_core::ReplaySeries {
            id: "series".into(),
            game: 2,
            best_of: 3,
        }),
        acquisitions: vec![],
        preview: record.preview,
    }
}
#[test]
fn metadata_is_reported_evidence_only_for_an_unambiguous_matching_player() {
    let summary = summary();
    let found = recorded_result_evidence(
        LOG,
        Some(r#"{"winner":"aSTer","p1":"Aster","p2":"Mica"}"#),
        &summary,
    )
    .unwrap();
    assert_eq!(found.winner, Some(Outcome::P1Win));
    for metadata in [
        r#"{"winner":"spectator"}"#,
        r#"{"winner":"Aster","p1":"Other"}"#,
        r#"{"winner":true}"#,
    ] {
        assert!(
            recorded_result_evidence(LOG, Some(metadata), &summary)
                .unwrap()
                .winner
                .is_none()
        );
    }
    assert!(recorded_result_evidence(LOG, Some("<html>disguised</html>"), &summary).is_err());
    let mut explicit = summary;
    explicit.outcome = Outcome::P2Win;
    assert!(
        recorded_result_evidence(LOG, Some(r#"{"winner":"Aster"}"#), &explicit)
            .unwrap()
            .conflict
    );
}
#[test]
fn fixed_scoreboard_is_inert_bounded_and_matches_both_players() {
    let circles = "<i class=\"fa fa-circle\"></i> <i class=\"fa fa-circle-o\"></i> ";
    let empty = "<i class=\"fa fa-circle-o\"></i> <i class=\"fa fa-circle-o\"></i> ";
    let table = format!(
        "|html|<table width=\"100%\"><tr><td align=\"left\">Aster</td><td align=\"right\">Mica</tr><tr><td align=\"left\">{circles}</td><td align=\"right\">{empty}</tr></table>"
    );
    let summary = summary();
    assert_eq!(
        recorded_result_evidence(&table, None, &summary)
            .unwrap()
            .score_before,
        Some(SeriesScore { p1: 1, p2: 0 })
    );
    for invalid in [
        table.replace("Aster", "Other"),
        table.replace("fa-circle\"", "fa-circle\" onclick=\"x\""),
        table.replace(empty, circles),
    ] {
        assert!(
            recorded_result_evidence(&invalid, None, &summary)
                .unwrap()
                .score_before
                .is_none()
        );
    }
}
