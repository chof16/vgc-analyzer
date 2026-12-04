use super::*;
const LOG: &str = "|player|p1|Alice\n|player|p2|Bob\n|tier|Synthetic\n|start\n|tie|";
#[test]
fn transaction_duplicates_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let records = vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap();
    let mut db = Library::open(&path).unwrap();
    assert_eq!(db.save(&records, || false).unwrap().saved, 1);
    assert_eq!(db.save(&records, || false).unwrap().duplicates, 1);
    drop(db);
    let mut db = Library::open(&path).unwrap();
    assert_eq!(db.list(0).unwrap().len(), 1);
    let mut second = records[0].clone();
    second.content_hash = "different".into();
    second.identity_hash = Some("identity".into());
    let mut conflict = second.clone();
    conflict.content_hash = "third".into();
    assert_eq!(
        db.save(&[second, conflict], || false).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(db.list(0).unwrap().len(), 1);
    assert!(db.save(&records, || true).is_err());
    assert_eq!(db.list(0).unwrap().len(), 1);
    let foreign_keys: i32 =
        db.0.pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
    assert_eq!(foreign_keys, 1);
}
fn identified_replay(id: &str, log: &str, source: &str) -> Vec<PreparedBattle> {
    let input = serde_json::json!({ "id": id, "log": log }).to_string();
    vgc_replay_parser::prepare(input.as_bytes(), source).unwrap()
}
#[test]
fn official_replay_of_a_captured_battle_is_a_duplicate_not_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("test.db")).unwrap();
    let official_log = format!("|t:|1700000000\n{LOG}");
    let captured = identified_replay("gen9test-1", LOG, vgc_core::CAPTURED_BATTLE_SOURCE);
    let official = identified_replay("gen9test-1", &official_log, "showdown-url");
    assert_eq!(db.save(&captured, || false).unwrap().saved, 1);
    let result = db.save(&official, || false).unwrap();
    assert_eq!((result.saved, result.duplicates), (0, 1));
    let batch = [official[0].clone(), captured[0].clone()];
    assert_eq!(db.save(&batch, || false).unwrap().duplicates, 2);
    assert_eq!(db.list(0).unwrap().len(), 1);
    assert_eq!(db.source(&db.list(0).unwrap()[0].id).unwrap().log, LOG);
}
#[test]
fn captured_battle_arriving_after_the_official_replay_is_a_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("test.db")).unwrap();
    let official_log = format!("|t:|1700000000\n{LOG}");
    let official = identified_replay("gen9test-2", &official_log, "showdown-url");
    let captured = identified_replay("gen9test-2", LOG, vgc_core::CAPTURED_BATTLE_SOURCE);
    assert_eq!(db.save(&official, || false).unwrap().saved, 1);
    assert_eq!(db.save(&captured, || false).unwrap().duplicates, 1);
    assert_eq!(db.list(0).unwrap().len(), 1);
}
#[test]
fn differing_logs_for_one_identity_still_conflict_without_a_captured_copy() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("test.db")).unwrap();
    let first = identified_replay("gen9test-3", LOG, "showdown-url");
    let second = identified_replay("gen9test-3", &format!("|t:|1\n{LOG}"), "local-file");
    db.save(&first, || false).unwrap();
    assert_eq!(
        db.save(&second, || false).unwrap_err().code,
        ErrorCode::Conflict
    );
}
#[test]
fn known_identity_wins_over_matching_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = Library::open(&path).unwrap();
    let base = vgc_replay_parser::prepare(LOG.as_bytes(), "local")
        .unwrap()
        .remove(0);
    let mut a = base.clone();
    a.identity_hash = Some("A".into());
    let mut b = base.clone();
    b.identity_hash = Some("B".into());
    assert_eq!(db.save(&[a.clone(), b], || false).unwrap().saved, 2);
    assert_eq!(db.save(&[base], || false).unwrap().duplicates, 1);
    let mut c = a.clone();
    c.identity_hash = Some("C".into());
    c.content_hash = "other".into();
    db.save(&[c], || false).unwrap();
    a.content_hash = "other".into();
    assert_eq!(
        db.save(&[a], || false).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(db.list(0).unwrap().len(), 3);
    let id = db.list(0).unwrap()[0].id.clone();
    drop(db);
    let reopened = Library::open(&path).unwrap().source(&id).unwrap();
    assert_eq!(reopened.log, LOG);
    assert_eq!(reopened.summary.id, id);
    assert_eq!(reopened.summary.outcome, vgc_core::Outcome::Draw);
}
#[test]
fn capture_pause_survives_restart_beside_saved_battles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = Library::open(&path).unwrap();
    assert!(!db.capture_paused().unwrap());
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap(),
        || false,
    )
    .unwrap();
    db.set_capture_paused(true).unwrap();
    drop(db);
    let db = Library::open(&path).unwrap();
    assert!(db.capture_paused().unwrap());
    assert_eq!(db.list(0).unwrap().len(), 1);
}
#[test]
fn incompatible_schemas_are_rejected_without_modification() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prior.db");
    let prior = Connection::open(&path).unwrap();
    prior
        .execute_batch(
            "CREATE TABLE unsupported(value TEXT); INSERT INTO unsupported VALUES('preserved');",
        )
        .unwrap();
    drop(prior);
    assert!(Library::open(&path).is_err());
    let unchanged = Connection::open(&path).unwrap();
    assert_eq!(
        unchanged
            .query_row("SELECT value FROM unsupported", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "preserved"
    );
}
#[test]
fn grouped_pages_keep_series_intact_and_ambiguous_games_separate() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("grouped.db")).unwrap();
    for (index, group, game) in [
        (0, Some(123), 1),
        (1, Some(456), 1),
        (2, None, 0),
        (3, Some(123), 2),
        (4, Some(456), 1),
        (5, Some(123), 3),
    ] {
        let banner = group.map_or_else(String::new, |id| {
            format!("|uhtml|bestof|<h2><strong>Game {game}</strong> of <a href=\"/game-bestof3-gen9test-{id}\">a best-of-3</a></h2>\n")
        });
        let result = if index == 4 { "|win|Alice" } else { "|tie|" };
        let log = format!(
            "{banner}{}",
            LOG.replace("|tie|", &format!("|turn|{}\n{result}", index + 1))
        );
        let records = vgc_replay_parser::prepare(log.as_bytes(), "local").unwrap();
        assert_eq!(db.save(&records, || false).unwrap().saved, 1);
    }
    let filter = LibraryFilter::default();
    let first_page = db.grouped_battle_page(0, 2, &filter, &[]).unwrap();
    let second_page = db.grouped_battle_page(2, 2, &filter, &[]).unwrap();
    assert!(first_page.has_more);
    assert!(!second_page.has_more);
    let (first, second) = (first_page.groups, second_page.groups);
    let games: Vec<_> = first[0]
        .iter()
        .map(|battle| battle.series.as_ref().unwrap().game)
        .collect();
    assert_eq!(games, [1, 2, 3]);
    assert_eq!(first[1].len(), 1);
    assert_eq!(second.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1]);
    assert_ne!(first[1][0].id, second[1][0].id);
    assert_eq!(first[1][0].series, second[1][0].series);
    assert_eq!(db.list_page(0, 2, &filter).unwrap().battles.len(), 2);

    db.0.execute(
        "UPDATE battles SET summary=json_set(summary,'$.imported_at','2026-01-01T12:00:00Z') WHERE id=?",
        [&first[0][0].id],
    ).unwrap();
    let filtered = LibraryFilter {
        saved_from: Some("2026-01-01".into()),
        saved_through: Some("2026-01-01".into()),
        series_only: true,
        ..filter
    };
    let page = db.grouped_battle_page(0, 1, &filtered, &[]).unwrap();
    assert!(!page.has_more);
    assert_eq!(page.groups[0].len(), 3);
    assert_eq!(db.list_page(0, 2, &filtered).unwrap().battles.len(), 1);
}

#[test]
fn date_and_series_filters_apply_before_pagination() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("filters.db")).unwrap();
    for game in 0..51 {
        let banner = if game == 0 {
            "|uhtml|bestof|<h2><strong>Game 1</strong> of <a href=\"/game-bestof3-gen9test-123\">a best-of-3</a></h2>\n"
        } else {
            ""
        };
        let log = format!(
            "{banner}{}",
            LOG.replace("|tie|", &format!("|turn|{}\n|tie|", game + 1))
        );
        db.save(
            &vgc_replay_parser::prepare(log.as_bytes(), "local").unwrap(),
            || false,
        )
        .unwrap();
        let latest = db.list(0).unwrap()[0].id.clone();
        let date = if game == 0 {
            "2026-01-01T12:00:00.000Z"
        } else {
            "2026-02-01T12:00:00.000Z"
        };
        db.0.execute(
            "UPDATE battles SET summary=json_set(summary,'$.imported_at',?1) WHERE id=?2",
            params![date, latest],
        )
        .unwrap();
    }
    let filter = LibraryFilter {
        saved_from: Some("2026-01-01".into()),
        saved_through: Some("2026-01-01".into()),
        series_only: true,
        ..LibraryFilter::default()
    };
    let page = db.list_filtered(0, &filter).unwrap();
    assert_eq!(page.len(), 1);
    assert!(!db.list_page(0, 10, &filter).unwrap().has_more);
    let expected: Vec<_> = db
        .list(0)
        .unwrap()
        .into_iter()
        .chain(db.list(50).unwrap())
        .map(|battle| battle.id)
        .collect();
    for page_size in [10, 25, 50] {
        let mut seen = Vec::new();
        let mut offset = 0;
        loop {
            let page = db
                .list_page(offset, page_size, &LibraryFilter::default())
                .unwrap();
            assert!(page.battles.len() <= page_size as usize);
            seen.extend(page.battles.into_iter().map(|battle| battle.id));
            if !page.has_more {
                break;
            }
            offset += page_size;
        }
        assert_eq!(
            seen, expected,
            "pagination must neither skip nor repeat games"
        );
    }
    let fifty_games = LibraryFilter {
        saved_from: Some("2026-02-01".into()),
        ..LibraryFilter::default()
    };
    assert!(
        !db.list_page(0, 50, &fifty_games).unwrap().has_more,
        "an exactly full last page has no next page"
    );
    for page_size in [0, 51, u32::MAX] {
        assert!(db.list_page(0, page_size, &filter).is_err());
    }
    assert!(db.list_page(1_000_001, 10, &filter).is_err());
    assert_eq!(page[0].series.as_ref().unwrap().game, 1);
    assert!(db.list_filtered(50, &filter).unwrap().is_empty());
    for date in [
        "2026-02-30",
        "2026-13-01",
        "2026-01-01' OR 1=1",
        "0000-01-01",
    ] {
        assert!(
            db.list_filtered(
                0,
                &LibraryFilter {
                    saved_from: Some(date.into()),
                    ..LibraryFilter::default()
                }
            )
            .is_err()
        );
    }
    assert!(
        db.list_filtered(
            0,
            &LibraryFilter {
                saved_from: Some("2026-02-02".into()),
                saved_through: Some("2026-02-01".into()),
                ..LibraryFilter::default()
            }
        )
        .is_err()
    );
}

#[test]
fn browse_search_format_and_options_use_all_saved_games_before_pagination() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("browse.db");
    let mut db = Library::open(&path).unwrap();
    let older = LOG.replace("Synthetic", "Older format 100%").replace(
        "|start",
        "|poke|p1|Gholdengo, L50|\n|poke|p2|Flutter Mane, L50|\n|start",
    );
    db.save(
        &vgc_replay_parser::prepare(older.as_bytes(), "local-file").unwrap(),
        || false,
    )
    .unwrap();
    for index in 0..51 {
        let text = LOG
            .replace("Alice", "Other player")
            .replace("|tie|", &format!("|turn|{}\n|tie|", index + 1));
        db.save(
            &vgc_replay_parser::prepare(text.as_bytes(), "companion-auto").unwrap(),
            || false,
        )
        .unwrap();
    }
    let filter = LibraryFilter {
        search: Some("aLiCe".into()),
        format: Some("Older format 100%".into()),
        ..LibraryFilter::default()
    };
    let result = db.list_filtered(0, &filter).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].preview.p2, ["Flutter Mane"]);
    assert!(db.list_filtered(50, &filter).unwrap().is_empty());
    assert_eq!(
        db.list_filtered(
            0,
            &LibraryFilter {
                search: Some("100%".into()),
                ..LibraryFilter::default()
            }
        )
        .unwrap()
        .len(),
        1
    );
    assert!(
        db.list_filtered(
            0,
            &LibraryFilter {
                search: Some("%_' OR 1=1".into()),
                ..LibraryFilter::default()
            }
        )
        .unwrap()
        .is_empty()
    );
    let options = db.options().unwrap();
    assert_eq!(options.formats, ["Older format 100%", "Synthetic"]);
    assert_eq!(db.report_ids("Synthetic", None, None).unwrap().len(), 51);
    assert!(options.saved_from.is_some() && options.saved_through.is_some());
    for filter in [
        LibraryFilter {
            search: Some("x".repeat(129)),
            ..LibraryFilter::default()
        },
        LibraryFilter {
            format: Some("x".repeat(257)),
            ..LibraryFilter::default()
        },
        LibraryFilter {
            search: Some("Alice\nBob".into()),
            ..LibraryFilter::default()
        },
    ] {
        assert!(db.list_filtered(0, &filter).is_err());
    }
    let id = result[0].id.clone();
    drop(db);
    let reopened = Library::open(&path).unwrap();
    assert_eq!(
        reopened.list_filtered(0, &filter).unwrap()[0].preview.p1,
        ["Gholdengo"]
    );
    assert_eq!(reopened.source(&id).unwrap().log, older);
}
#[test]
fn series_scores_and_cross_source_duplicates_preserve_both_originals() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("series.db");
    let mut db = Library::open(&path).unwrap();
    let records = |game: u32, source: &str, extra: &str| {
        let banner = format!(
            "|uhtml|bestof|<h2><strong>Game {game}</strong> of <a href=\"/game-bestof3-gen9test-123\">a best-of-3</a></h2>"
        );
        let outcome = if game == 1 { "|win|Bob" } else { "|win|Alice" };
        vgc_replay_parser::prepare(
            format!("{banner}\n{extra}{}", LOG.replace("|tie|", outcome)).as_bytes(),
            source,
        )
        .unwrap()
    };
    db.save(&records(1, "companion-auto", ""), || false)
        .unwrap();
    let first = db.list(0).unwrap()[0].id.clone();
    let original = db.source(&first).unwrap();
    assert_eq!(
        original.series_score_before,
        Some(SeriesScore { p1: 0, p2: 0 })
    );
    let imported = records(1, "showdown-url", "|t:|12345\n");
    let result = db.save(&imported, || false).unwrap();
    assert_eq!((result.saved, result.duplicates), (0, 1));
    assert_eq!(db.list(0).unwrap().len(), 1);
    let alias: String =
        db.0.query_row("SELECT alias_id FROM battle_aliases", [], |row| row.get(0))
            .unwrap();
    assert_eq!(db.source(&alias).unwrap().id, first);
    assert_eq!(db.source(&first).unwrap().log, original.log);
    assert_eq!(
        db.0.query_row("SELECT raw_log FROM battles WHERE id=?1", [&alias], |row| {
            row.get::<_, String>(0)
        })
        .unwrap(),
        imported[0].log
    );
    assert_eq!(db.source(&first).unwrap().summary.acquisitions.len(), 2);
    db.save(&records(3, "companion-auto", ""), || false)
        .unwrap();
    let third = db.list(0).unwrap()[0].id.clone();
    assert!(
        db.source(&third).unwrap().series_score_before.is_none(),
        "missing game 2 is not a zero"
    );
    db.save(&records(2, "companion-auto", ""), || false)
        .unwrap();
    assert_eq!(
        db.source(&third).unwrap().series_score_before,
        Some(SeriesScore { p1: 1, p2: 1 })
    );
    drop(db);
    let reopened = Library::open(&path).unwrap();
    assert_eq!(reopened.list(0).unwrap().len(), 3);
    assert_eq!(
        reopened
            .0
            .query_row("SELECT count(*) FROM battles", [], |row| row
                .get::<_, u32>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        reopened.source(&third).unwrap().series_score_before,
        Some(SeriesScore { p1: 1, p2: 1 })
    );
}

#[test]
fn version_one_upgrade_preserves_sources_preferences_and_import_dates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("upgrade.db");
    let mut db = Library::open(&path).unwrap();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap(),
        || false,
    )
    .unwrap();
    db.set_capture_paused(true).unwrap();
    let before = db.list(0).unwrap()[0].clone();
    crate::extensions::downgrade_capture_schema(&db);
    db.0.execute_batch("DROP TABLE captured_series_seen; DROP TABLE captured_set_issues; DROP TABLE captured_set_sources; DROP TABLE auto_set_settings; DROP TABLE record_note_events; DROP TABLE record_notes; DROP TABLE game_note_events; DROP TABLE manual_set_history; DROP TABLE manual_games; DROP TABLE manual_sets;
        DROP TABLE game_team_link_events; DROP TABLE team_versions; DROP TABLE teams; DROP TABLE team_player_preference;
        DROP TABLE normalized_battles; DROP TABLE schema_version;
        CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=1)); INSERT INTO schema_version VALUES(1);").unwrap();
    drop(db);
    let upgraded = Library::open(&path).unwrap();
    assert_eq!(
        upgraded
            .0
            .query_row("SELECT version FROM schema_version", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        crate::migrations::SCHEMA_VERSION
    );
    assert_eq!(upgraded.source(&before.id).unwrap().log, LOG);
    assert_eq!(upgraded.list(0).unwrap()[0].imported_at, before.imported_at);
    assert!(upgraded.capture_paused().unwrap());
    assert!(upgraded.processed(&before.id).unwrap().is_none());
    drop(upgraded);
    assert!(
        Library::open(&path)
            .unwrap()
            .processed(&before.id)
            .unwrap()
            .is_none()
    );
}

#[test]
fn normalized_import_failure_and_cancellation_roll_back_the_entire_batch() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("atomic.db")).unwrap();
    let records = vgc_replay_parser::prepare(
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/playback-doubles.log"
        )),
        "synthetic",
    )
    .unwrap();
    db.0.execute_batch("CREATE TRIGGER reject_processing BEFORE INSERT ON normalized_battles BEGIN SELECT RAISE(ABORT,'test failure'); END;").unwrap();
    assert!(db.save(&records, || false).is_err());
    assert!(db.list(0).unwrap().is_empty());
    assert_eq!(
        db.0.query_row("SELECT count(*) FROM normalized_battles", [], |row| row
            .get::<_, u32>(0))
            .unwrap(),
        0
    );
    db.0.execute_batch("DROP TRIGGER reject_processing;")
        .unwrap();
    let calls = std::cell::Cell::new(0);
    assert_eq!(
        db.save(&records, || {
            calls.set(calls.get() + 1);
            calls.get() > 1
        })
        .unwrap_err()
        .code,
        ErrorCode::Cancelled
    );
    assert!(db.list(0).unwrap().is_empty());
    db.save(&records, || false).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let before = db.processed(&id).unwrap().unwrap();
    let mut wrong = before.battle.clone();
    wrong.source_hash = "wrong".into();
    assert_eq!(
        db.replace_processed(&id, &wrong).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(db.processed(&id).unwrap().unwrap().battle, before.battle);
    db.0.execute(
        "UPDATE normalized_battles SET processor_version='old' WHERE battle_id=?1",
        [&id],
    )
    .unwrap();
    assert!(db.processed(&id).unwrap().is_none());
    db.replace_processed(&id, &before.battle).unwrap();
    assert_eq!(db.source(&id).unwrap().log, records[0].log);
}

#[test]
fn failed_migration_preserves_the_previous_version_and_sources() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("migration-failure.db");
    let mut db = Library::open(&path).unwrap();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap(),
        || false,
    )
    .unwrap();
    db.0.execute_batch("DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=1)); INSERT INTO schema_version VALUES(1);").unwrap();
    drop(db);
    // An unexpected existing destination table makes the migration fail closed.
    assert!(Library::open(&path).is_err());
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT version FROM schema_version", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT raw_log FROM battles", [], |row| row
            .get::<_, String>(0))
            .unwrap(),
        LOG
    );
}
