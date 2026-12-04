use super::*;
use vgc_core::{NoteTarget, Side};
fn records(game: u32, winner: &str, source: &str, extra: &str) -> Vec<PreparedBattle> {
    let log = format!(
        "|uhtml|bestof|<h2><strong>Game {game}</strong> of <a href=\"/game-bestof3-gen9test-auto\">a best-of-3</a></h2>\n{extra}|player|p1|Aster\n|player|p2|Mica\n|tier|[Gen 9] Doubles Custom Game\n|start\n|win|{winner}"
    );
    vgc_replay_parser::prepare(log.as_bytes(), source).unwrap()
}
fn configure(db: &mut Library, player: &str, enabled: bool) {
    let current = db.auto_set_status().unwrap().settings;
    db.configure_auto_sets(&AutoSetSettings {
        player: player.into(),
        enabled,
        revision: current.revision,
    })
    .unwrap();
}
fn only(db: &mut Library) -> ManualSet {
    db.manual_set_page(0).unwrap().sets.remove(0)
}
fn count(db: &Library, table: &str) -> u32 {
    db.0.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn capture_out_of_order_aliases_p2_perspective_claims_notes_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("auto.db");
    let mut db = Library::open(&path).unwrap();
    configure(&mut db, " MICA ", true);
    let second = records(2, "Aster", "companion-auto", "");
    db.save(&second, || false).unwrap();
    let set = only(&mut db);
    assert_eq!(set.games[0].details.number, 2);
    assert_eq!(set.games[0].replay.as_ref().unwrap().own_side, Side::P2);
    assert_eq!(set.details.opponent.as_deref(), Some("Aster"));
    assert_eq!(set.details.played_date, None);
    assert_eq!(set.details.event, None);
    assert_eq!(set.games[0].details.reported, ReportedResult::Unknown);
    let revision = set.revision;
    let note_id = uuid::Uuid::new_v4().to_string();
    db.write_record_note(
        &NoteTarget::Set(set.id.clone()),
        &note_id,
        0,
        "Keep this note",
        false,
    )
    .unwrap();
    db.save(&records(2, "Aster", "companion-auto", "|t:|42\n"), || false)
        .unwrap();
    assert_eq!(
        only(&mut db).revision,
        revision,
        "aliases do not rewrite set history"
    );
    assert_eq!(count(&db, "manual_games"), 1);
    db.save(&records(1, "Mica", "companion-auto", ""), || false)
        .unwrap();
    let mut details = only(&mut db).details;
    details.event = Some("Venue label".into());
    details.reported = ReportedResult::Loss;
    let current = only(&mut db);
    db.update_manual_set(&current.id, current.revision, &details)
        .unwrap();
    // Account changes never reinterpret an already-created set's player side.
    configure(&mut db, "Other account", true);
    db.save(&records(3, "Mica", "companion-auto", ""), || false)
        .unwrap();
    let current = only(&mut db);
    assert_eq!(
        current
            .games
            .iter()
            .map(|g| g.details.number)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(
        current
            .games
            .iter()
            .all(|g| g.replay.as_ref().unwrap().own_side == Side::P2)
    );
    assert_eq!(current.details.reported, ReportedResult::Loss);
    assert_eq!(current.details.event.as_deref(), Some("Venue label"));
    assert_eq!(db.list(0).unwrap().len(), 3);
    let tabs = db
        .manual_replay_tabs(&current.games[0].replay.as_ref().unwrap().canonical_id)
        .unwrap()
        .unwrap();
    assert_eq!(tabs.games.len(), 3);
    drop(db);
    let reopened = Library::open(&path).unwrap();
    assert_eq!(reopened.manual_set(&set.id).unwrap(), current);
    assert_eq!(
        reopened
            .record_notes(&NoteTarget::Set(set.id), 0)
            .unwrap()
            .notes[0]
            .text,
        "Keep this note"
    );
}

#[test]
fn missing_identity_paused_capture_explicit_sync_and_ordinary_games() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("gates.db")).unwrap();
    let ordinary = vgc_replay_parser::prepare(
        b"|player|p1|Aster\n|player|p2|Mica\n|tier|BO3\n|start\n|tie|",
        "companion-auto",
    )
    .unwrap();
    db.save(&ordinary, || false).unwrap();
    assert_eq!(count(&db, "manual_sets"), 0);
    db.save(&records(1, "Aster", "showdown-url", ""), || false)
        .unwrap();
    assert_eq!(
        count(&db, "captured_series_seen"),
        0,
        "URL-only history must be eligible without pretending it was captured"
    );
    assert_eq!(count(&db, "manual_sets"), 0);
    assert_eq!(db.auto_set_status().unwrap().issue_count, 1);
    configure(&mut db, "Spectator", true);
    assert_eq!(db.sync_captured_sets().unwrap().needs_review, 1);
    configure(&mut db, "Aster", true);
    assert_eq!(
        count(&db, "manual_sets"),
        0,
        "configuration is not a historical migration"
    );
    assert_eq!(db.sync_captured_sets().unwrap().created, 1);
    assert_eq!(db.auto_set_status().unwrap().issue_count, 0);
    configure(&mut db, "Aster", false);
    db.save(&records(2, "Mica", "companion-auto", ""), || false)
        .unwrap();
    assert_eq!(only(&mut db).games.len(), 1);
    assert_eq!(db.list(0).unwrap().len(), 3);
    configure(&mut db, "Aster", true);
    assert_eq!(db.sync_captured_sets().unwrap().updated, 1);
    assert_eq!(only(&mut db).games.len(), 2);
    let settings = db.auto_set_status().unwrap().settings;
    db.configure_auto_sets(&settings).unwrap();
    assert_eq!(
        db.configure_auto_sets(&settings).unwrap_err().code,
        ErrorCode::Conflict
    );
}

#[test]
fn conflicting_capture_stays_saved_and_never_chooses_an_ambiguous_slot_or_manual_set() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("conflicts.db")).unwrap();
    configure(&mut db, "Aster", true);
    db.save(&records(1, "Aster", "companion-auto", ""), || false)
        .unwrap();
    db.save(&records(2, "Aster", "companion-auto", ""), || false)
        .unwrap();
    let before = only(&mut db);
    db.save(&records(2, "Mica", "companion-auto", ""), || false)
        .unwrap();
    let current = only(&mut db);
    assert_eq!(current.games, before.games);
    assert!(
        current
            .capture
            .unwrap()
            .issue
            .unwrap()
            .contains("same series game number")
    );
    assert_eq!(db.list(0).unwrap().len(), 3);
    assert_eq!(db.auto_set_status().unwrap().issue_count, 1);
    // Even another valid game is not partially appended while a series is ambiguous.
    db.save(&records(3, "Mica", "companion-auto", ""), || false)
        .unwrap();
    assert_eq!(only(&mut db).games.len(), 2);

    let other = vgc_replay_parser::prepare(
        records(1, "Aster", "showdown-url", "")[0]
            .log
            .replace("gen9test-auto", "gen9test-manual")
            .as_bytes(),
        "showdown-url",
    )
    .unwrap();
    configure(&mut db, "Aster", false);
    db.save(&other, || false).unwrap();
    let replay = db
        .list(0)
        .unwrap()
        .into_iter()
        .find(|b| b.source == "showdown-url")
        .unwrap();
    let manual = db
        .create_manual_set(&uuid::Uuid::new_v4().to_string(), &SetDetails::default())
        .unwrap();
    let game_id = uuid::Uuid::new_v4().to_string();
    let manual = db
        .save_manual_game(
            &manual.id,
            manual.revision,
            &game_id,
            &ManualGameDetails {
                number: 1,
                reported: ReportedResult::Unknown,
                played_date: None,
                notes: String::new(),
                version_id: None,
            },
        )
        .unwrap();
    db.reconcile_manual_game(
        &manual.id,
        manual.revision,
        &game_id,
        Some(&replay.id),
        Side::P1,
    )
    .unwrap();
    let mut captured = other;
    configure(&mut db, "Aster", true);
    captured[0].source = "companion-auto".into();
    db.save(&captured, || false).unwrap();
    assert_eq!(
        count(&db, "manual_sets"),
        2,
        "a manually attached canonical game never creates another set"
    );
    assert_eq!(db.auto_set_status().unwrap().issue_count, 2);
}

#[test]
fn explicit_manual_detach_remove_and_order_changes_pause_until_resume() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("manual.db")).unwrap();
    configure(&mut db, "Aster", true);
    db.save(&records(1, "Aster", "companion-auto", ""), || false)
        .unwrap();
    let set = only(&mut db);
    let game = set.games[0].clone();
    let detached = db
        .reconcile_manual_game(&set.id, set.revision, &game.id, None, Side::P1)
        .unwrap();
    assert!(!detached.capture.as_ref().unwrap().automatic);
    db.save(&records(1, "Aster", "companion-auto", ""), || false)
        .unwrap();
    assert!(only(&mut db).games[0].replay.is_none());
    let removed = db
        .remove_manual_game(&set.id, detached.revision, &game.id)
        .unwrap();
    db.save(&records(2, "Mica", "companion-auto", ""), || false)
        .unwrap();
    assert!(only(&mut db).games.is_empty());
    let resumed = db
        .set_capture_updates(&set.id, removed.revision, true)
        .unwrap();
    assert_eq!(resumed.games.len(), 2);
    let mut detail = resumed.games[0].details.clone();
    detail.number = 3;
    let moved = db
        .save_manual_game(&set.id, resumed.revision, &resumed.games[0].id, &detail)
        .unwrap();
    assert!(!moved.capture.as_ref().unwrap().automatic);
    let reviewed = db
        .set_capture_updates(&set.id, moved.revision, true)
        .unwrap();
    assert!(reviewed.capture.unwrap().issue.unwrap().contains("order"));
    assert_eq!(reviewed.games[0].details.number, 2);
}

#[test]
fn imported_duplicate_capture_is_remembered_and_cancelled_sync_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("duplicates.db")).unwrap();
    let mut imported = records(1, "Aster", "showdown-url", "");
    db.save(&imported, || false).unwrap();
    let replay = db.list(0).unwrap().remove(0);
    let preview = vgc_pokemon_data::parse(b"Pikachu", Some(9), None).unwrap();
    let version = db
        .save_team_version(
            None,
            "Existing submitted team",
            &preview,
            vgc_core::TeamSource::Pokepaste,
        )
        .unwrap();
    let links = db
        .link_team_version(&replay.id, Side::P1, Some(&version.id), None)
        .unwrap();
    let original = db.source(&replay.id).unwrap();
    db.archive_team(&version.team_id).unwrap();
    imported[0].source = "companion-auto".into();
    assert_eq!(db.save(&imported, || false).unwrap().duplicates, 1);
    assert_eq!(count(&db, "captured_series_seen"), 1);
    assert_eq!(count(&db, "manual_sets"), 0);
    configure(&mut db, "Aster", true);
    let calls = std::cell::Cell::new(0);
    assert_eq!(
        db.sync_captured_sets_cancelled(|| {
            calls.set(calls.get() + 1);
            calls.get() > 2
        })
        .unwrap_err()
        .code,
        ErrorCode::Cancelled
    );
    assert_eq!(count(&db, "manual_sets"), 0);
    assert_eq!(count(&db, "captured_set_sources"), 0);
    assert_eq!(db.auto_set_status().unwrap().issue_count, 1);
    assert_eq!(db.sync_captured_sets().unwrap().created, 1);
    assert_eq!(count(&db, "battles"), 1);
    assert_eq!(db.game_team_links(&replay.id).unwrap(), links);
    assert_eq!(
        serde_json::to_value(db.team_version(&version.id).unwrap()).unwrap(),
        serde_json::to_value(version).unwrap()
    );
    assert_eq!(db.source(&replay.id).unwrap().log, original.log);
    let set = only(&mut db);
    db.0.execute_batch("CREATE TRIGGER fail_auto_slot BEFORE INSERT ON manual_games BEGIN SELECT RAISE(ABORT,'failure'); END;").unwrap();
    assert!(
        db.save(&records(2, "Mica", "companion-auto", ""), || false)
            .is_err()
    );
    assert_eq!(count(&db, "battles"), 1);
    assert_eq!(only(&mut db), set);
}

#[test]
fn capture_cancellation_and_bulk_sync_bounds_leave_no_partial_sets() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(&dir.path().join("bounds.db")).unwrap();
    configure(&mut db, "Aster", true);
    let calls = std::cell::Cell::new(0);
    assert_eq!(
        db.save(&records(1, "Aster", "companion-auto", ""), || {
            calls.set(calls.get() + 1);
            calls.get() > 3
        })
        .unwrap_err()
        .code,
        ErrorCode::Cancelled
    );
    assert_eq!(count(&db, "battles"), 0);
    assert_eq!(count(&db, "manual_sets"), 0);
    assert_eq!(count(&db, "captured_series_seen"), 0);
    configure(&mut db, "Aster", false);
    db.save(&records(1, "Aster", "showdown-url", ""), || false)
        .unwrap();
    configure(&mut db, "Aster", true);
    let anchor = db.list(0).unwrap()[0].id.clone();
    let tx = db.0.transaction().unwrap();
    for index in 1..=1001 {
        tx.execute(
            "INSERT INTO captured_series_seen VALUES(?1,?2)",
            params![format!("{index:064x}"), anchor],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    assert_eq!(
        db.sync_captured_sets().unwrap_err().code,
        ErrorCode::LimitExceeded
    );
    assert_eq!(count(&db, "manual_sets"), 0);
    assert_eq!(count(&db, "captured_set_issues"), 0);
}

#[test]
fn capture_and_auto_set_failures_roll_back_and_schema_eight_upgrade_preserves_records() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("upgrade.db");
    let mut db = Library::open(&path).unwrap();
    configure(&mut db, "Aster", true);
    db.0.execute_batch("CREATE TRIGGER fail_auto BEFORE INSERT ON manual_set_history BEGIN SELECT RAISE(ABORT,'test failure'); END;").unwrap();
    assert_eq!(
        db.save(&records(1, "Aster", "companion-auto", ""), || false)
            .unwrap_err()
            .code,
        ErrorCode::Persistence
    );
    assert_eq!(count(&db, "battles"), 0);
    assert_eq!(count(&db, "manual_sets"), 0);
    assert_eq!(count(&db, "captured_set_sources"), 0);
    db.0.execute_batch("DROP TRIGGER fail_auto;").unwrap();
    configure(&mut db, "Aster", false);
    db.save(&records(1, "Aster", "showdown-url", ""), || false)
        .unwrap();
    let before = db.list(0).unwrap()[0].clone();
    let manual = db
        .create_manual_set(&uuid::Uuid::new_v4().to_string(), &SetDetails::default())
        .unwrap();
    db.write_record_note(
        &NoteTarget::Set(manual.id.clone()),
        &uuid::Uuid::new_v4().to_string(),
        0,
        "Preserved",
        false,
    )
    .unwrap();
    crate::extensions::downgrade_capture_schema(&db);
    db.0.execute_batch("DROP TABLE captured_series_seen; DROP TABLE captured_set_issues; DROP TABLE captured_set_sources; DROP TABLE auto_set_settings;
        DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=8)); INSERT INTO schema_version VALUES(8);
        CREATE TABLE captured_set_sources(sentinel TEXT); INSERT INTO captured_set_sources VALUES('keep');").unwrap();
    drop(db);
    assert!(Library::open(&path).is_err());
    let raw = Connection::open(&path).unwrap();
    assert_eq!(
        raw.query_row("SELECT version FROM schema_version", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        8
    );
    assert_eq!(
        raw.query_row("SELECT sentinel FROM captured_set_sources", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "keep"
    );
    assert_eq!(
        raw.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name='auto_set_settings'",
            [],
            |r| r.get::<_, u32>(0)
        )
        .unwrap(),
        0
    );
    raw.execute_batch("DROP TABLE captured_set_sources;")
        .unwrap();
    drop(raw);
    let mut reopened = Library::open(&path).unwrap();
    assert_eq!(
        serde_json::to_value(&reopened.list(0).unwrap()[0]).unwrap(),
        serde_json::to_value(&before).unwrap()
    );
    assert_eq!(reopened.manual_set(&manual.id).unwrap(), manual);
    assert_eq!(
        reopened
            .record_notes(&NoteTarget::Set(manual.id), 0)
            .unwrap()
            .notes[0]
            .text,
        "Preserved"
    );
    assert_eq!(
        reopened.manual_set_page(0).unwrap().sets.len(),
        1,
        "upgrade does not create historical sets"
    );
    assert_eq!(reopened.auto_set_status().unwrap().settings.player, "");
}
