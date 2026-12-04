use super::*;
use vgc_core::{Outcome, SeriesScore};
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));
fn banner(game: u32) -> String {
    format!(
        "|uhtml|bestof|<h2><strong>Game {game}</strong> of <a href=\"/game-bestof3-gen9test-123\">a best-of-3</a></h2>\n"
    )
}
#[test]
fn persisted_results_resolve_across_sources_filters_aliases_and_restart() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("results.db");
    let mut library = Library::open(&path).unwrap();
    for (game, acquisition) in [
        (1, "local-file"),
        (2, "companion-auto"),
        (1, "showdown-url"),
    ] {
        let prefix = if acquisition == "showdown-url" {
            "|t:|12345\n"
        } else {
            ""
        };
        library
            .save(
                &vgc_replay_parser::prepare(
                    format!("{}{prefix}{LOG}", banner(game)).as_bytes(),
                    acquisition,
                )
                .unwrap(),
                || false,
            )
            .unwrap();
    }
    let id = library.list(0).unwrap()[0].id.clone();
    let result = resolve(&library, &id).unwrap();
    assert_eq!(result.games.len(), 2);
    assert_eq!(result.outcome, Outcome::P1Win);
    assert_eq!(result.score, Some(SeriesScore { p1: 2, p2: 0 }));
    drop(library);
    assert_eq!(
        resolve(&Library::open(&path).unwrap(), &id)
            .unwrap()
            .outcome,
        Outcome::P1Win
    );
    assert!(resolve(&Library::open(&path).unwrap(), "../invalid").is_err());
}
#[test]
fn missing_game_terminal_uses_reported_winner_without_rewriting_protocol_metrics() {
    let directory = tempfile::tempdir().unwrap();
    let mut library = Library::open(&directory.path().join("fallback.db")).unwrap();
    let log = LOG.replace("|win|Aster", "");
    let json = serde_json::json!({"log": log,"winner":"Aster","p1":"Aster","p2":"Mica"});
    library
        .save(
            &vgc_replay_parser::prepare(json.to_string().as_bytes(), "local-file").unwrap(),
            || false,
        )
        .unwrap();
    let saved = library.list(0).unwrap().remove(0);
    let result = resolve(&library, &saved.id).unwrap();
    assert_eq!(result.games[0].outcome, Outcome::P1Win);
    assert_eq!(
        result.games[0].basis,
        vgc_analytics::ResultBasis::RecordedWinner
    );
    assert_eq!(
        library.source(&saved.id).unwrap().summary.outcome,
        Outcome::Unknown
    );
    assert_eq!(
        library
            .processed(&saved.id)
            .unwrap()
            .unwrap()
            .battle
            .outcome,
        Outcome::Unknown
    );
}
