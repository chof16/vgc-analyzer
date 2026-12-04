use super::*;
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));

#[test]
fn no_target_replay_recovers_saved_leads_backs_and_ratings_without_reimport() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("no-target.db");
    let log = LOG
        .replace(
            "|win|",
            "|move|p1a: Gholdengo|Last Respects|p2: Synthetic|[notarget]\n|win|",
        )
        .replace("|player|p1|Aster|1", "|player|p1|Aster|1|1500");
    let mut prepared = vgc_replay_parser::prepare(log.as_bytes(), "synthetic").unwrap();
    let expected = prepared[0].processed.clone().unwrap();
    // Earlier versions retained the source when semantic processing failed.
    prepared[0].processed = None;
    let mut db = Library::open(&path).unwrap();
    db.save(&prepared, || false).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let original = db.source(&id).unwrap().log;
    let rebuilt = observations(&mut db, &id).unwrap();
    assert_eq!(rebuilt.battle, expected);
    assert_eq!(rebuilt.battle.participants[0].rating, Some(1500));
    let roles = vgc_analytics::observed_roles(&rebuilt.battle, vgc_core::Side::P1);
    assert_eq!(
        roles.leads,
        Some(vec!["Gholdengo".into(), "Incineroar".into()])
    );
    assert!(roles.backs.is_some());
    assert_eq!(db.source(&id).unwrap().log, original);
    drop(db);
    let mut reopened = Library::open(&path).unwrap();
    assert_eq!(observations(&mut reopened, &id).unwrap().battle, expected);
}

#[test]
fn import_report_restart_and_reprocess_work_offline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("processing.db");
    let mut library = Library::open(&path).unwrap();
    let records = vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap();
    library.save(&records, || false).unwrap();
    let id = library.list(0).unwrap()[0].id.clone();
    let first = library.processed(&id).unwrap().unwrap();
    let replay = reprocess(&mut library, &id).unwrap();
    assert_eq!(first.battle, replay.battle);
    drop(library);
    let filter = ReportFilter {
        player: "Aster".into(),
        format: "[Gen 9] Doubles Custom Game".into(),
        generation: 9,
        saved_from: None,
        saved_through: None,
        result: None,
        opponent_species: None,
        own_lead: None,
        own_back: None,
        opponent_lead: None,
        opponent_back: None,
        minimum_matchup_games: 4,
    };
    let result = report(&path, &filter).unwrap();
    assert_eq!(result.report.record.wins, 1);
    assert_eq!(result.report.games, [id]);
    assert_eq!(result.summaries.len(), 1);
    assert_eq!(result.summaries[0].id, result.report.games[0]);
    let mut reopened = Library::open(&path).unwrap();
    assert_eq!(
        observations(&mut reopened, &result.report.games[0])
            .unwrap()
            .battle,
        first.battle
    );
    assert!(observations(&mut reopened, "invalid-id").is_err());
    assert!(result.unavailable.is_empty());
    assert_eq!(result.reprocessed, 0);
}

#[test]
fn old_animation_cache_rebuilds_roles_from_retained_source_and_reopens_offline() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("roles.db");
    let log = LOG.replace(
        "|turn|2",
        "|-anim|p1a: Gholdengo|Make It Rain|p2a: Flutter Mane\n|turn|2",
    );
    let mut prepared = vgc_replay_parser::prepare(log.as_bytes(), "synthetic").unwrap();
    let old = prepared[0].processed.as_mut().unwrap();
    old.processor_version = "doubles-1".into();
    for side in &mut old.coverage {
        side.identity_complete = false;
        side.leads_known = false;
        side.selection_known = false;
    }
    for member in &mut old.roster {
        member.identity_reliable = false;
    }
    let mut db = Library::open(&path).unwrap();
    db.save(&prepared, || false).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let original = serde_json::to_value(db.source(&id).unwrap()).unwrap();
    assert!(db.processed(&id).unwrap().is_none());
    let rebuilt = observations(&mut db, &id).unwrap();
    assert_eq!(
        rebuilt.battle.processor_version,
        vgc_core::PROCESSOR_VERSION
    );
    assert_eq!(
        vgc_analytics::observed_roles(&rebuilt.battle, vgc_core::Side::P1).leads,
        Some(vec!["Gholdengo".into(), "Incineroar".into()])
    );
    assert!(
        rebuilt
            .battle
            .coverage
            .iter()
            .all(|c| c.leads_known && c.selection_known)
    );
    assert_eq!(
        serde_json::to_value(db.source(&id).unwrap()).unwrap(),
        original,
        "reprocessing changes only the disposable interpretation"
    );
    drop(db);
    let mut db = Library::open(&path).unwrap();
    assert_eq!(observations(&mut db, &id).unwrap().battle, rebuilt.battle);
    assert_eq!(db.list(0).unwrap().len(), 1);
}
#[test]
fn alternate_acquisitions_never_double_count_normalized_games() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aliases.db");
    let mut library = Library::open(&path).unwrap();
    let banner = "|uhtml|bestof|<h2><strong>Game 1</strong> of <a href=\"/game-bestof3-gen9test-123\">a best-of-3</a></h2>\n";
    for (source, prefix) in [("companion-auto", ""), ("showdown-url", "|t:|12345\n")] {
        let records =
            vgc_replay_parser::prepare(format!("{banner}{prefix}{LOG}").as_bytes(), source)
                .unwrap();
        library.save(&records, || false).unwrap();
    }
    let filter = ReportFilter {
        player: "Aster".into(),
        format: "[Gen 9] Doubles Custom Game".into(),
        generation: 9,
        saved_from: None,
        saved_through: None,
        result: None,
        opponent_species: None,
        own_lead: None,
        own_back: None,
        opponent_lead: None,
        opponent_back: None,
        minimum_matchup_games: 4,
    };
    let result = report(&path, &filter).unwrap();
    assert_eq!(result.report.record.wins, 1);
    assert_eq!(result.report.coverage.eligible_games, 1);
    assert_eq!(library.list(0).unwrap()[0].acquisitions.len(), 2);
}

#[test]
fn older_sources_are_reprocessed_and_semantic_failures_keep_originals() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("older.db");
    let mut library = Library::open(&path).unwrap();
    let mut older = vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap();
    older[0].processed = None;
    library.save(&older, || false).unwrap();
    let malformed = LOG.replace("|turn|1", "|turn|invalid");
    let bad = vgc_replay_parser::prepare(malformed.as_bytes(), "synthetic").unwrap();
    library.save(&bad, || false).unwrap();
    let filter = ReportFilter {
        player: "Aster".into(),
        format: "[Gen 9] Doubles Custom Game".into(),
        generation: 9,
        saved_from: None,
        saved_through: None,
        result: None,
        opponent_species: None,
        own_lead: None,
        own_back: None,
        opponent_lead: None,
        opponent_back: None,
        minimum_matchup_games: 4,
    };
    let result = report(&path, &filter).unwrap();
    assert_eq!(
        (
            result.reprocessed,
            result.unavailable.len(),
            result.report.record.wins
        ),
        (1, 1, 1)
    );
    assert_eq!(
        library.source(&result.unavailable[0].id).unwrap().log,
        malformed
    );
    assert_eq!(library.list(0).unwrap().len(), 2);
    assert_eq!(report(&path, &filter).unwrap().reprocessed, 0);
}
