use super::*;
#[test]
fn canonical_notes_preserve_replay_survive_restart_and_reject_stale_edits() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("notes.db");
    let mut db = Library::open(&path).unwrap();
    db.save(
        &vgc_replay_parser::prepare(
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tests/fixtures/playback-doubles.log"
            )),
            "synthetic",
        )
        .unwrap(),
        || false,
    )
    .unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let original = db.source(&id).unwrap();
    let alias = uuid::Uuid::new_v4().to_string();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,summary,metadata_json FROM battles WHERE id=?2",params![alias,id]).unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, id],
    )
    .unwrap();
    assert_eq!(db.game_note(&id).unwrap().revision, 0);
    let note = db
        .save_game_note(&alias, 0, "Turn 1\nKeep the lead safe.")
        .unwrap();
    assert_eq!(note.game_id, id);
    assert_eq!(db.save_game_note(&id, 0, &note.text).unwrap(), note);
    assert!(db.save_game_note(&id, 0, "stale").is_err());
    assert!(db.save_game_note(&id, 1, &"x".repeat(4097)).is_err());
    assert!(db.save_game_note(&id, 1, "bad\0text").is_err());
    assert_eq!(db.source(&id).unwrap().log, original.log);
    assert_eq!(db.list(0).unwrap().len(), 1);
    drop(db);
    let mut db = Library::open(&path).unwrap();
    assert_eq!(db.game_note(&alias).unwrap(), note);
    let cleared = db.save_game_note(&id, 1, "").unwrap();
    assert_eq!(cleared.revision, 2);
    assert_eq!(
        db.0.query_row("SELECT count(*) FROM game_note_events", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        2
    );
    assert!(db.0.execute("DELETE FROM game_note_events", []).is_err());
}
#[test]
fn schema_six_upgrade_and_failure_preserve_explicit_sets_and_replays() {
    for fail in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("upgrade.db");
        let mut db = Library::open(&path).unwrap();
        db.save(
            &vgc_replay_parser::prepare(
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/fixtures/playback-doubles.log"
                )),
                "synthetic",
            )
            .unwrap(),
            || false,
        )
        .unwrap();
        let set_id = uuid::Uuid::new_v4().to_string();
        let set = db
            .create_manual_set(
                &set_id,
                &vgc_core::SetDetails {
                    notes: "Set notes\nSecond line".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        crate::extensions::downgrade_capture_schema(&db);
        db.0.execute_batch("DROP TABLE captured_series_seen; DROP TABLE captured_set_issues; DROP TABLE captured_set_sources; DROP TABLE auto_set_settings; DROP TABLE record_note_events; DROP TABLE record_notes; DROP TABLE game_note_events; DROP INDEX manual_set_played_date; DROP INDEX manual_set_tournament; DROP INDEX manual_game_version;
            DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=6)); INSERT INTO schema_version VALUES(6);").unwrap();
        if fail {
            db.0.execute_batch("CREATE TABLE game_note_events(sentinel TEXT); INSERT INTO game_note_events VALUES('preserve');").unwrap();
        }
        drop(db);
        if fail {
            assert!(Library::open(&path).is_err());
            let raw = Connection::open(&path).unwrap();
            assert_eq!(
                raw.query_row("SELECT version FROM schema_version", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                6
            );
            assert_eq!(
                raw.query_row("SELECT sentinel FROM game_note_events", [], |r| r
                    .get::<_, String>(0))
                    .unwrap(),
                "preserve"
            );
            assert_eq!(
                raw.query_row("SELECT count(*) FROM manual_sets", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                1
            );
            assert_eq!(
                raw.query_row("SELECT count(*) FROM battles", [], |r| r.get::<_, u32>(0))
                    .unwrap(),
                1
            );
        } else {
            let db = Library::open(&path).unwrap();
            assert_eq!(db.manual_set(&set_id).unwrap(), set);
            assert_eq!(db.list(0).unwrap().len(), 1);
        }
    }
}
#[test]
fn multiple_notes_edit_remove_alias_targets_pages_and_restart() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("entries.db");
    let mut db = Library::open(&path).unwrap();
    db.save(
        &vgc_replay_parser::prepare(
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tests/fixtures/playback-doubles.log"
            )),
            "synthetic",
        )
        .unwrap(),
        || false,
    )
    .unwrap();
    let game = db.list(0).unwrap()[0].id.clone();
    let alias = uuid::Uuid::new_v4().to_string();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,summary,metadata_json FROM battles WHERE id=?2",params![alias,game]).unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, game],
    )
    .unwrap();
    let set_id = uuid::Uuid::new_v4().to_string();
    db.create_manual_set(&set_id, &vgc_core::SetDetails::default())
        .unwrap();
    let target = NoteTarget::Game(alias);
    let set = NoteTarget::Set(set_id);
    let mut notes = vec![];
    for i in 0..21 {
        notes.push(
            db.write_record_note(
                &target,
                &uuid::Uuid::new_v4().to_string(),
                0,
                &format!("Note {i}\nSecond line"),
                false,
            )
            .unwrap(),
        );
    }
    let page = db.record_notes(&target, 0).unwrap();
    assert_eq!(page.notes.len(), 10);
    assert!(page.has_more);
    assert_eq!(db.record_notes(&target, 10).unwrap().notes.len(), 10);
    assert_eq!(db.record_notes(&target, 20).unwrap().notes.len(), 1);
    let first = &notes[0];
    let edited = db
        .write_record_note(&target, &first.id, 1, "Edited note", false)
        .unwrap();
    assert_eq!(edited.revision, 2);
    assert_eq!(
        db.write_record_note(&target, &first.id, 1, "Edited note", false)
            .unwrap(),
        edited,
        "retry does not duplicate"
    );
    assert!(
        db.write_record_note(&target, &first.id, 1, "Stale edit", false)
            .is_err()
    );
    assert!(
        db.write_record_note(&set, &first.id, 0, "Wrong target", false)
            .is_err()
    );
    db.write_record_note(&target, &first.id, 2, "", true)
        .unwrap();
    assert_eq!(db.record_notes(&target, 20).unwrap().notes.len(), 0);
    assert!(
        db.write_record_note(&target, &first.id, 3, "Cannot restore silently", false)
            .is_err()
    );
    let set_note = db
        .write_record_note(
            &set,
            &uuid::Uuid::new_v4().to_string(),
            0,
            "General set note",
            false,
        )
        .unwrap();
    assert_eq!(db.record_notes(&set, 0).unwrap().notes, vec![set_note]);
    assert!(
        db.write_record_note(&target, &uuid::Uuid::new_v4().to_string(), 0, "   ", false)
            .is_err()
    );
    db.0.execute_batch("CREATE TRIGGER reject_note BEFORE INSERT ON record_note_events BEGIN SELECT RAISE(ABORT,'injected failure'); END;").unwrap();
    let failed = uuid::Uuid::new_v4().to_string();
    assert!(
        db.write_record_note(&target, &failed, 0, "Rollback", false)
            .is_err()
    );
    assert!(
        !db.0
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM record_notes WHERE id=?1)",
                [failed],
                |r| r.get::<_, bool>(0)
            )
            .unwrap()
    );
    drop(db);
    let db = Library::open(&path).unwrap();
    assert_eq!(
        db.record_notes(&NoteTarget::Game(game), 0)
            .unwrap()
            .notes
            .len(),
        10
    );
    assert_eq!(db.record_notes(&set, 0).unwrap().notes.len(), 1);
}
#[test]
fn schema_seven_notes_migrate_to_entries_and_upgrade_failure_rolls_back() {
    for fail in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("legacy.db");
        let mut db = Library::open(&path).unwrap();
        db.save(
            &vgc_replay_parser::prepare(
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/fixtures/playback-doubles.log"
                )),
                "synthetic",
            )
            .unwrap(),
            || false,
        )
        .unwrap();
        let game = db.list(0).unwrap()[0].id.clone();
        let set_id = uuid::Uuid::new_v4().to_string();
        db.create_manual_set(
            &set_id,
            &vgc_core::SetDetails {
                notes: "Existing set note".into(),
                ..Default::default()
            },
        )
        .unwrap();
        db.save_game_note(&game, 0, "Existing replay note").unwrap();
        crate::extensions::downgrade_capture_schema(&db);
        db.0.execute_batch("DROP TABLE captured_series_seen; DROP TABLE captured_set_issues; DROP TABLE captured_set_sources; DROP TABLE auto_set_settings; DROP TABLE record_note_events; DROP TABLE record_notes; DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=7)); INSERT INTO schema_version VALUES(7);").unwrap();
        if fail {
            db.0.execute_batch("CREATE TABLE record_note_events(sentinel TEXT); INSERT INTO record_note_events VALUES('preserve');").unwrap();
        }
        drop(db);
        if fail {
            assert!(Library::open(&path).is_err());
            let raw = Connection::open(&path).unwrap();
            assert_eq!(
                raw.query_row("SELECT version FROM schema_version", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                7
            );
            assert_eq!(
                raw.query_row("SELECT sentinel FROM record_note_events", [], |r| r
                    .get::<_, String>(0))
                    .unwrap(),
                "preserve"
            );
        } else {
            let db = Library::open(&path).unwrap();
            let game_notes = db.record_notes(&NoteTarget::Game(game), 0).unwrap();
            assert_eq!(game_notes.notes[0].text, "Existing replay note");
            let set_notes = db.record_notes(&NoteTarget::Set(set_id), 0).unwrap();
            assert_eq!(set_notes.notes[0].text, "Existing set note");
            assert!(uuid::Uuid::parse_str(&set_notes.notes[0].id).is_ok());
        }
    }
}
