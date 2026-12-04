use super::*;
use vgc_core::{ReportedResult as R, TeamSource};
const LOG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));
fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn game(number: u32) -> ManualGameDetails {
    ManualGameDetails {
        number,
        reported: R::Unknown,
        played_date: None,
        notes: String::new(),
        version_id: None,
    }
}
fn replay(db: &mut Library) -> String {
    db.save(
        &vgc_replay_parser::prepare(LOG, "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    db.list(0).unwrap()[0].id.clone()
}
fn downgrade_five(db: &Library) {
    crate::extensions::downgrade_capture_schema(db);
    db.0.execute_batch("DROP TABLE captured_series_seen; DROP TABLE captured_set_issues; DROP TABLE captured_set_sources; DROP TABLE auto_set_settings; DROP TABLE record_note_events; DROP TABLE record_notes; DROP TABLE game_note_events; DROP TABLE manual_set_history; DROP TABLE manual_games; DROP TABLE manual_sets;
        DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=5)); INSERT INTO schema_version VALUES(5);").unwrap();
}
#[test]
fn schema_five_upgrade_preserves_sources_aliases_archive_versions_links_processing_consent() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("upgrade.db");
    let mut db = Library::open(&path).unwrap();
    let replay_id = replay(&mut db);
    let source = db.source(&replay_id).unwrap();
    let processed = db.processed(&replay_id).unwrap().unwrap();
    let alias = uuid();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,summary,metadata_json FROM battles WHERE id=?2",params![alias,replay_id]).unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, replay_id],
    )
    .unwrap();
    let preview = vgc_pokemon_data::parse(b"Pikachu\n- Protect", Some(9), None).unwrap();
    let version = db
        .save_team_version(None, "Archived test", &preview, TeamSource::Pokepaste)
        .unwrap();
    db.link_team_version(&alias, Side::P1, Some(&version.id), None)
        .unwrap();
    db.archive_team(&version.team_id).unwrap();
    db.set_capture_paused(true).unwrap();
    let assertions: i64 =
        db.0.query_row("SELECT count(*) FROM game_team_link_events", [], |r| {
            r.get(0)
        })
        .unwrap();
    downgrade_five(&db);
    drop(db);
    let db = Library::open(&path).unwrap();
    assert_eq!(db.source(&alias).unwrap().id, replay_id);
    assert_eq!(db.source(&replay_id).unwrap().log, source.log);
    assert_eq!(
        db.source(&replay_id).unwrap().summary.imported_at,
        source.summary.imported_at
    );
    assert_eq!(
        db.processed(&replay_id).unwrap().unwrap().battle,
        processed.battle
    );
    assert_eq!(db.team_version(&version.id).unwrap().preview, preview);
    assert!(db.teams(0).unwrap().is_empty());
    assert_eq!(
        db.game_team_links(&alias).unwrap()[0].version_id,
        version.id
    );
    assert_eq!(
        db.0.query_row("SELECT count(*) FROM game_team_link_events", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        assertions
    );
    assert!(db.capture_paused().unwrap());
    assert_eq!(
        db.0.query_row("SELECT count(*) FROM manual_sets", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0,
        "no inferred sets"
    );
    assert_eq!(
        db.0.query_row("SELECT version FROM schema_version", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        crate::migrations::SCHEMA_VERSION
    );
}
#[test]
fn migration_and_mutation_failures_roll_back_all_rows_and_assertions() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("failure.db");
    let mut db = Library::open(&path).unwrap();
    let replay_id = replay(&mut db);
    downgrade_five(&db);
    db.0.execute_batch(
        "CREATE TABLE manual_games(sentinel TEXT); INSERT INTO manual_games VALUES('preserve');",
    )
    .unwrap();
    drop(db);
    assert!(Library::open(&path).is_err());
    let raw = Connection::open(&path).unwrap();
    assert_eq!(
        raw.query_row("SELECT version FROM schema_version", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert_eq!(
        raw.query_row("SELECT sentinel FROM manual_games", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "preserve"
    );
    assert!(
        !raw.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='manual_sets')",
            [],
            |r| r.get::<_, bool>(0)
        )
        .unwrap()
    );
    raw.execute_batch("DROP TABLE manual_games;").unwrap();
    drop(raw);
    let mut db = Library::open(&path).unwrap();
    let set_id = uuid();
    let game_id = uuid();
    let set = db
        .create_manual_set(&set_id, &SetDetails::default())
        .unwrap();
    let preview = vgc_pokemon_data::parse(b"Pikachu", Some(9), None).unwrap();
    let version = db
        .save_team_version(None, "Atomic", &preview, TeamSource::Pokepaste)
        .unwrap();
    let mut entry = game(1);
    entry.version_id = Some(version.id.clone());
    let set = db
        .save_manual_game(&set_id, set.revision, &game_id, &entry)
        .unwrap();
    db.0.execute_batch("CREATE TRIGGER reject_history BEFORE INSERT ON manual_set_history BEGIN SELECT RAISE(ABORT,'test failure'); END;").unwrap();
    assert!(
        db.reconcile_manual_game(&set_id, set.revision, &game_id, Some(&replay_id), Side::P1)
            .is_err()
    );
    assert!(db.game_team_links(&replay_id).unwrap().is_empty());
    assert_eq!(db.manual_set(&set_id).unwrap(), set);
    assert!(
        db.update_manual_set(
            &set_id,
            set.revision,
            &SetDetails {
                notes: "rollback".into(),
                ..Default::default()
            }
        )
        .is_err()
    );
    assert_eq!(db.manual_set(&set_id).unwrap(), set);
    db.0.execute_batch("DROP TRIGGER reject_history;").unwrap();
    assert!(
        db.0.execute("UPDATE manual_set_history SET action='tamper'", [])
            .is_err()
    );
    assert!(db.0.execute("DELETE FROM manual_set_history", []).is_err());
    let set = db
        .reconcile_manual_game(&set_id, set.revision, &game_id, Some(&replay_id), Side::P1)
        .unwrap();
    assert_eq!(
        db.game_team_links(&replay_id).unwrap()[0].version_id,
        version.id
    );
    assert!(
        db.remove_manual_game(&set_id, set.revision, &game_id)
            .is_err()
    );
}
#[test]
fn canonical_alias_attachment_is_idempotent_exclusive_and_preserves_both_results() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("reconcile.db");
    let mut db = Library::open(&path).unwrap();
    let replay_id = replay(&mut db);
    let alias = uuid();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,summary,metadata_json FROM battles WHERE id=?2",params![alias,replay_id]).unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, replay_id],
    )
    .unwrap();
    let original = db.source(&replay_id).unwrap();
    let set_id = uuid();
    let game_id = uuid();
    let set = db
        .create_manual_set(&set_id, &SetDetails::default())
        .unwrap();
    let mut entry = game(1);
    entry.reported = R::Loss;
    let set = db
        .save_manual_game(&set_id, set.revision, &game_id, &entry)
        .unwrap();
    let linked = db
        .reconcile_manual_game(&set_id, set.revision, &game_id, Some(&alias), Side::P1)
        .unwrap();
    let repeated = db
        .reconcile_manual_game(&set_id, set.revision, &game_id, Some(&replay_id), Side::P1)
        .unwrap();
    assert_eq!(linked, repeated);
    let link = linked.games[0].replay.as_ref().unwrap();
    let tabs = db.manual_replay_tabs(&alias).unwrap().unwrap();
    assert_eq!(tabs.set_id, set_id);
    assert_eq!(tabs.best_of, 3);
    assert_eq!(tabs.games[0].number, 1);
    assert_eq!(tabs.games[0].replay_id.as_deref(), Some(replay_id.as_str()));
    assert_eq!(link.requested_id, alias);
    assert_eq!(link.canonical_id, replay_id);
    assert_eq!(link.observed, Outcome::P1Win);
    assert_eq!(linked.games[0].details.reported, R::Loss);
    assert!(
        db.reconcile_manual_game(
            &set_id,
            linked.revision,
            &game_id,
            Some(&replay_id),
            Side::P2
        )
        .is_err()
    );
    let other_id = uuid();
    let other_game = uuid();
    let other = db
        .create_manual_set(&other_id, &SetDetails::default())
        .unwrap();
    let other = db
        .save_manual_game(&other_id, other.revision, &other_game, &game(1))
        .unwrap();
    assert_eq!(
        db.reconcile_manual_game(
            &other_id,
            other.revision,
            &other_game,
            Some(&alias),
            Side::P1
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    assert_eq!(db.manual_set(&other_id).unwrap(), other);
    assert_eq!(db.list(0).unwrap().len(), 1);
    assert_eq!(db.source(&replay_id).unwrap().log, original.log);
    let detached = db
        .reconcile_manual_game(&set_id, linked.revision, &game_id, None, Side::P1)
        .unwrap();
    assert!(detached.games[0].replay.is_none());
    assert_eq!(detached.games[0].details.reported, R::Loss);
    drop(db);
    let db = Library::open(&path).unwrap();
    assert_eq!(db.manual_set(&set_id).unwrap(), detached);
}
#[test]
fn ordered_bounds_stale_edits_partial_entry_and_context_conflicts() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("order.db")).unwrap();
    let replay_id = replay(&mut db);
    let set_id = uuid();
    let game_id = uuid();
    let set = db
        .create_manual_set(&set_id, &SetDetails::default())
        .unwrap();
    for number in [0, 100, u32::MAX] {
        assert!(
            db.save_manual_game(&set_id, set.revision, &game_id, &game(number))
                .is_err()
        );
    }
    let set = db
        .save_manual_game(&set_id, set.revision, &game_id, &game(3))
        .unwrap();
    assert!(
        db.save_manual_game(&set_id, set.revision, &uuid(), &game(3))
            .is_err()
    );
    assert!(
        db.update_manual_set(&set_id, 1, &SetDetails::default())
            .is_err()
    );
    assert_eq!(db.manual_set(&set_id).unwrap(), set);
    let changed = db
        .update_manual_set(
            &set_id,
            set.revision,
            &SetDetails {
                format: Some("Different format".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        db.reconcile_manual_game(
            &set_id,
            changed.revision,
            &game_id,
            Some(&replay_id),
            Side::P1
        )
        .is_err()
    );
    let removed = db
        .remove_manual_game(&set_id, changed.revision, &game_id)
        .unwrap();
    assert!(removed.games.is_empty());
    assert!(
        db.0.execute(
            "INSERT INTO manual_games(id,set_id,number,details) VALUES(?1,?2,100,'{}')",
            params![uuid(), set_id]
        )
        .is_err()
    );
}
#[test]
fn pages_are_bounded_and_population_is_not_a_page() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("pages.db")).unwrap();
    for _ in 0..21 {
        db.create_manual_set(&uuid(), &SetDetails::default())
            .unwrap();
    }
    let mut ids = std::collections::BTreeSet::new();
    for (offset, count, more) in [(0, 10, true), (10, 10, true), (20, 1, false)] {
        let page = db.manual_set_page(offset).unwrap();
        assert_eq!(page.sets.len(), count);
        assert_eq!(page.has_more, more);
        for set in page.sets {
            assert!(ids.insert(set.id));
        }
    }
    assert_eq!(ids.len(), 21);
    assert_eq!(db.manual_set_population().unwrap().len(), 21);
    assert!(db.manual_set_page(u32::MAX).is_err());
}
#[test]
fn team_tournament_and_played_dates_filter_before_pages_and_report_population() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("filters.db")).unwrap();
    let replay_id = replay(&mut db);
    let preview = vgc_pokemon_data::parse(b"Pikachu", Some(9), None).unwrap();
    let own = db
        .save_team_version(None, "Own team", &preview, TeamSource::Pokepaste)
        .unwrap();
    let opponent = db
        .save_team_version(None, "Opponent team", &preview, TeamSource::Pokepaste)
        .unwrap();
    let mut target = None;
    for i in 0..15 {
        let set_id = uuid();
        let mut set = db
            .create_manual_set(
                &set_id,
                &SetDetails {
                    event: Some(if i < 12 { "Cup A" } else { "Cup B" }.into()),
                    played_date: (i != 14).then(|| format!("2026-11-{:02}", i + 1)),
                    ..Default::default()
                },
            )
            .unwrap();
        let game_id = uuid();
        let mut details = game(1);
        if i < 11 {
            details.version_id = Some(own.id.clone());
        }
        details.notes = "Manual game\nSecond line".into();
        set = db
            .save_manual_game(&set_id, set.revision, &game_id, &details)
            .unwrap();
        if i == 11 {
            db.link_team_version(&replay_id, Side::P1, Some(&own.id), None)
                .unwrap();
            db.link_team_version(&replay_id, Side::P2, Some(&opponent.id), None)
                .unwrap();
            db.reconcile_manual_game(&set_id, set.revision, &game_id, Some(&replay_id), Side::P1)
                .unwrap();
            target = Some(set_id);
        }
    }
    db.archive_team(&own.team_id).unwrap();
    let filter = ManualSetFilter {
        team_id: Some(own.team_id.clone()),
        tournament: Some("Cup A".into()),
        played_from: Some("2026-11-02".into()),
        played_through: Some("2026-11-12".into()),
        format: None,
    };
    let first = db.manual_set_page_filtered(0, 10, &filter).unwrap();
    assert_eq!(first.sets.len(), 10);
    assert!(first.has_more);
    let second = db.manual_set_page_filtered(10, 10, &filter).unwrap();
    assert_eq!(second.sets.len(), 1);
    assert!(!second.has_more);
    let population = db.manual_set_population_filtered(&filter).unwrap();
    assert_eq!(population.len(), 11);
    assert!(population.iter().any(|s| Some(&s.id) == target.as_ref()));
    let opposing = ManualSetFilter {
        team_id: Some(opponent.team_id),
        ..Default::default()
    };
    assert!(
        db.manual_set_population_filtered(&opposing)
            .unwrap()
            .is_empty(),
        "opposing side is not the user's team"
    );
    let options = db.manual_set_options().unwrap();
    assert_eq!(options.teams.len(), 2);
    assert!(options.teams.iter().any(|t| t.id == own.team_id));
    assert_eq!(options.tournaments, vec!["Cup A", "Cup B"]);
    let invalid = ManualSetFilter {
        played_from: Some("2026-11-20".into()),
        played_through: Some("2026-11-01".into()),
        ..Default::default()
    };
    assert!(db.manual_set_population_filtered(&invalid).is_err());
    let dated = ManualSetFilter {
        played_from: Some("2026-01-01".into()),
        ..Default::default()
    };
    assert_eq!(db.manual_set_population_filtered(&dated).unwrap().len(), 14);
}
