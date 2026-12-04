use super::*;
use vgc_core::{BattleSummary, RecordedResultEvidence};
fn game(number: u32, outcome: Outcome) -> SeriesGameEvidence {
    let record = vgc_replay_parser::prepare(
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/playback-doubles.log"
        )),
        "synthetic",
    )
    .unwrap()
    .remove(0);
    SeriesGameEvidence {
        summary: BattleSummary {
            id: number.to_string(),
            format: record.format,
            p1: record.p1,
            p2: record.p2,
            outcome,
            source: "synthetic".into(),
            imported_at: "2026-11-04T10:00:00Z".into(),
            parser_version: vgc_core::PARSER_VERSION.into(),
            warnings: vec![],
            series: Some(vgc_core::ReplaySeries {
                id: "explicit".into(),
                game: number,
                best_of: 3,
            }),
            acquisitions: vec![],
            preview: record.preview,
        },
        evidence: RecordedResultEvidence::default(),
    }
}
#[test]
fn linked_games_resolve_two_zero_and_two_one_without_inventing_missing_results() {
    let result = captured_series_result(&[game(2, Outcome::P1Win), game(1, Outcome::P1Win)]);
    assert_eq!(result.outcome, Outcome::P1Win);
    assert_eq!(result.score, Some(SeriesScore { p1: 2, p2: 0 }));
    let result = captured_series_result(&[
        game(1, Outcome::P2Win),
        game(2, Outcome::P1Win),
        game(3, Outcome::P2Win),
    ]);
    assert_eq!(result.outcome, Outcome::P2Win);
    for games in [
        vec![game(1, Outcome::P1Win), game(3, Outcome::P1Win)],
        vec![game(1, Outcome::Unknown), game(2, Outcome::P1Win)],
        vec![game(1, Outcome::P1Win), game(1, Outcome::P1Win)],
        vec![
            game(1, Outcome::P1Win),
            game(2, Outcome::P1Win),
            game(3, Outcome::P2Win),
        ],
    ] {
        assert_eq!(captured_series_result(&games).outcome, Outcome::Unknown);
    }
    assert_eq!(
        captured_series_result(&[game(1, Outcome::Draw)]).score,
        Some(SeriesScore { p1: 0, p2: 0 })
    );
}
#[test]
fn missing_terminal_can_use_recorded_winner_or_next_explicit_score_with_provenance() {
    let mut first = game(1, Outcome::Unknown);
    first.evidence.winner = Some(Outcome::P1Win);
    let result = captured_series_result(&[first, game(2, Outcome::P1Win)]);
    assert_eq!(result.outcome, Outcome::P1Win);
    assert_eq!(result.games[0].basis, ResultBasis::RecordedWinner);
    let mut second = game(2, Outcome::P1Win);
    second.evidence.score_before = Some(SeriesScore { p1: 1, p2: 0 });
    let result = captured_series_result(&[game(1, Outcome::Unknown), second]);
    assert_eq!(result.outcome, Outcome::P1Win);
    assert_eq!(result.games[0].basis, ResultBasis::SeriesScore);
    let mut conflicting = game(2, Outcome::P1Win);
    conflicting.evidence.score_before = Some(SeriesScore { p1: 0, p2: 1 });
    assert!(captured_series_result(&[game(1, Outcome::P1Win), conflicting]).conflict);
}
