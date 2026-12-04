use super::*;
use crate::migrations::*;
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));
#[test]
fn logical_team_population_uses_current_links_across_versions_and_survives_archive() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("team-record.db");
    let mut db = Library::open(&path).unwrap();
    let first = db
        .save_team_version(None, "Practice", &preview("Pikachu"), TeamSource::Pokepaste)
        .unwrap();
    let second = db
        .save_team_version(
            Some(&first.team_id),
            "Practice",
            &preview("Eevee"),
            TeamSource::Pokepaste,
        )
        .unwrap();
    let other = db
        .save_team_version(None, "Other", &preview("Pikachu"), TeamSource::Pokepaste)
        .unwrap();
    let mut ids = Vec::new();
    for (i, version) in [first.id.clone(), second.id.clone()]
        .into_iter()
        .enumerate()
    {
        let mut records = vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap();
        let identity = vgc_core::fingerprint(format!("game-{i}").as_bytes());
        records[0].identity_hash = Some(identity.clone());
        db.save(&records, || false).unwrap();
        let id: String =
            db.0.query_row(
                "SELECT id FROM battles WHERE identity_hash=?1",
                [identity],
                |r| r.get(0),
            )
            .unwrap();
        db.link_team_version(&id, Side::P1, Some(&version), None)
            .unwrap();
        ids.push(id);
    }
    let games = db.linked_team_games(&first.team_id).unwrap();
    assert_eq!(games.len(), 2);
    assert!(games.iter().all(|g| g.outcome == Outcome::P1Win));
    db.link_team_version(&ids[0], Side::P2, Some(&second.id), None)
        .unwrap();
    assert_eq!(
        db.linked_team_games(&first.team_id).unwrap().len(),
        3,
        "both sides remain explicit for analytics to exclude ambiguity"
    );
    db.link_team_version(&ids[0], Side::P2, None, Some(&second.id))
        .unwrap();
    db.link_team_version(&ids[1], Side::P1, Some(&other.id), Some(&second.id))
        .unwrap();
    assert_eq!(db.linked_team_games(&first.team_id).unwrap().len(), 1);
    db.archive_team(&first.team_id).unwrap();
    drop(db);
    let db = Library::open(&path).unwrap();
    assert_eq!(db.linked_team_games(&first.team_id).unwrap()[0].id, ids[0]);
    assert_eq!(db.linked_team_games(&other.team_id).unwrap().len(), 1);
}
fn preview(text: &str) -> TeamPreview {
    vgc_pokemon_data::parse(text.as_bytes(), Some(9), None).unwrap()
}
fn remove_team_schema(db: &Library) {
    crate::extensions::downgrade_capture_schema(db);
    db.0.execute_batch("DROP TABLE captured_series_seen; DROP TABLE captured_set_issues; DROP TABLE captured_set_sources; DROP TABLE auto_set_settings; DROP TABLE record_note_events; DROP TABLE record_notes; DROP TABLE game_note_events; DROP TABLE manual_set_history; DROP TABLE manual_games; DROP TABLE manual_sets;
        DROP TABLE game_team_link_events; DROP TABLE team_versions; DROP TABLE teams; DROP TABLE team_player_preference;
        DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=2)); INSERT INTO schema_version VALUES(2);").unwrap();
}
#[test]
fn migration_two_preserves_originals_aliases_processing_and_consent() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("upgrade.db");
    let mut db = Library::open(&path).unwrap();
    let records = vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap();
    db.save(&records, || false).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let original = db.source(&id).unwrap();
    let processed = db.processed(&id).unwrap().unwrap();
    db.set_capture_paused(true).unwrap();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,summary,metadata_json FROM battles WHERE id=?2",params![uuid::Uuid::new_v4().to_string(),id]).unwrap();
    let alias: String =
        db.0.query_row("SELECT id FROM battles WHERE id<>?1", [&id], |r| r.get(0))
            .unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, id],
    )
    .unwrap();
    remove_team_schema(&db);
    drop(db);
    let db = Library::open(&path).unwrap();
    assert_eq!(db.source(&alias).unwrap().id, id);
    assert_eq!(db.source(&id).unwrap().log, original.log);
    assert_eq!(db.source(&id).unwrap().content_hash, original.content_hash);
    assert_eq!(
        db.source(&id).unwrap().summary.imported_at,
        original.summary.imported_at
    );
    assert_eq!(db.processed(&id).unwrap().unwrap().battle, processed.battle);
    assert!(db.capture_paused().unwrap());
    assert!(db.teams(0).unwrap().is_empty());
}
#[test]
fn migration_failure_and_version_insert_failure_roll_back_without_reset() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("failure.db");
    let mut db = Library::open(&path).unwrap();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    db.0.execute_batch("CREATE TRIGGER reject_version BEFORE INSERT ON team_versions BEGIN SELECT RAISE(ABORT,'injected failure'); END;").unwrap();
    assert!(
        db.save_team_version(None, "Rollback", &preview("Pikachu"), TeamSource::Manual)
            .is_err()
    );
    assert!(db.teams(0).unwrap().is_empty());
    db.0.execute_batch("DROP TRIGGER reject_version;").unwrap();
    remove_team_schema(&db);
    db.0.execute_batch(
        "CREATE TABLE teams(unexpected TEXT); INSERT INTO teams VALUES('preserve');",
    )
    .unwrap();
    drop(db);
    assert!(Library::open(&path).is_err());
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT version FROM schema_version", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        db.query_row("SELECT raw_log FROM battles", [], |r| r.get::<_, String>(0))
            .unwrap(),
        LOG
    );
    assert_eq!(
        db.query_row("SELECT unexpected FROM teams", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "preserve"
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='team_versions'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}
#[test]
fn immutable_versions_canonical_links_stale_replacement_and_restart() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("versions.db");
    let mut db = Library::open(&path).unwrap();
    let records = vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap();
    db.save(&records, || false).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let alias = uuid::Uuid::new_v4().to_string();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,summary,metadata_json FROM battles WHERE id=?2",params![alias,id]).unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, id],
    )
    .unwrap();
    let first = db
        .save_team_version(
            None,
            "Practice",
            &preview("Pikachu\nIVs: 0 Atk"),
            TeamSource::Manual,
        )
        .unwrap();
    let next = db
        .save_team_version(
            Some(&first.team_id),
            "Practice",
            &preview("Pikachu\nIVs: 31 Atk"),
            TeamSource::Manual,
        )
        .unwrap();
    assert_eq!(
        db.save_team_version(
            Some(&first.team_id),
            "Practice",
            &first.preview,
            TeamSource::Pokepaste
        )
        .unwrap()
        .id,
        first.id
    );
    let links = db
        .link_team_version(&alias, Side::P1, Some(&first.id), None)
        .unwrap();
    assert_eq!(links[0].game_id, id);
    assert_eq!(db.game_team_links(&id).unwrap(), links);
    assert!(
        db.0.execute(
            "UPDATE team_versions SET payload='{}' WHERE id=?1",
            [&first.id]
        )
        .is_err()
    );
    assert!(
        db.0.execute("DELETE FROM team_versions WHERE id=?1", [&next.id])
            .is_err()
    );
    assert_eq!(
        db.link_team_version(&id, Side::P1, Some(&next.id), None)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    db.link_team_version(&id, Side::P1, Some(&next.id), Some(&first.id))
        .unwrap();
    assert_eq!(db.team_version(&first.id).unwrap().preview, first.preview);
    assert_eq!(db.source(&id).unwrap().log, LOG);
    assert_eq!(
        db.processed(&id).unwrap().unwrap().battle,
        records[0].processed.clone().unwrap()
    );
    assert!(
        db.link_team_version(&id, Side::P2, Some(&uuid::Uuid::new_v4().to_string()), None)
            .is_err()
    );
    db.link_team_version(&alias, Side::P1, None, Some(&next.id))
        .unwrap();
    assert!(db.game_team_links(&id).unwrap().is_empty());
    assert_eq!(
        db.0.query_row("SELECT count(*) FROM game_team_link_events", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        3
    );
    assert!(
        db.0.execute("DELETE FROM game_team_link_events", [])
            .is_err()
    );
    db.set_team_player("Aster").unwrap();
    drop(db);
    let db = Library::open(&path).unwrap();
    assert_eq!(db.team_player().unwrap(), "Aster");
    assert_eq!(db.team_version(&first.id).unwrap().preview, first.preview);
    assert!(db.game_team_links(&alias).unwrap().is_empty());
    assert!(db.team_versions(&first.team_id, 1_000_001).is_err());
}
#[test]
fn version_history_pages_do_not_truncate_or_duplicate() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("pages.db")).unwrap();
    let first = db
        .save_team_version(
            None,
            "History",
            &preview("Pikachu\nLevel: 1"),
            TeamSource::Manual,
        )
        .unwrap();
    for n in 2..=51 {
        db.save_team_version(
            Some(&first.team_id),
            "History",
            &preview(&format!("Pikachu\nLevel: {n}")),
            TeamSource::Manual,
        )
        .unwrap();
    }
    let a = db.team_versions(&first.team_id, 0).unwrap();
    let b = db.team_versions(&first.team_id, 50).unwrap();
    assert_eq!((a.len(), b.len()), (50, 1));
    assert_eq!((a[0].number, b[0].number), (51, 1));
    assert!(!a.iter().any(|v| v.id == b[0].id));
    assert_eq!(db.teams(0).unwrap()[0].versions, 51);
}

#[test]
fn archive_retains_versions_sources_current_links_and_history_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("archive.db");
    let mut db = Library::open(&path).unwrap();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    let game = db.list(0).unwrap()[0].id.clone();
    let before = db.source(&game).unwrap();
    let observations = db.processed(&game).unwrap().unwrap();
    let first = db
        .save_team_version(
            None,
            "Archive me",
            &preview("Raichu-Alola\nIVs: 0 Atk\n\nMissingno"),
            TeamSource::Pokepaste,
        )
        .unwrap();
    let next = db
        .save_team_version(
            Some(&first.team_id),
            "Archive me",
            &preview("Pikachu\nIVs: 31 Atk"),
            TeamSource::Pokepaste,
        )
        .unwrap();
    let other = db
        .save_team_version(None, "Keep me", &preview("Eevee"), TeamSource::Pokepaste)
        .unwrap();
    let links = db
        .link_team_version(&game, Side::P1, Some(&first.id), None)
        .unwrap();
    // Merely browsing/cancelling never calls the archive mutation.
    assert_eq!(db.teams(0).unwrap().len(), 2);
    db.archive_team(&first.team_id).unwrap();
    assert_eq!(
        db.archive_team(&first.team_id).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert!(db.archive_team("not-an-id").is_err());
    assert!(db.archive_team(&uuid::Uuid::new_v4().to_string()).is_err());
    assert!(
        db.save_team_version(
            Some(&first.team_id),
            "Archive me",
            &first.preview,
            TeamSource::Pokepaste
        )
        .is_err()
    );
    assert!(
        db.link_team_version(&game, Side::P2, Some(&next.id), None)
            .is_err()
    );
    assert_eq!(db.game_team_links(&game).unwrap(), links);
    drop(db);
    let mut db = Library::open(&path).unwrap();
    assert_eq!(
        db.teams(0)
            .unwrap()
            .iter()
            .map(|t| &t.id)
            .collect::<Vec<_>>(),
        vec![&other.team_id]
    );
    assert_eq!(db.team_versions(&first.team_id, 0).unwrap().len(), 2);
    assert_eq!(db.team_version(&first.id).unwrap().preview, first.preview);
    assert_eq!(
        db.team_version(&next.id).unwrap().created_at,
        next.created_at
    );
    assert_eq!(db.source(&game).unwrap().log, before.log);
    assert_eq!(
        db.processed(&game).unwrap().unwrap().battle,
        observations.battle
    );
    assert_eq!(db.game_team_links(&game).unwrap(), links);
    assert_eq!(
        db.0.query_row("SELECT COUNT(*) FROM game_team_link_events", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        1
    );
    db.link_team_version(&game, Side::P1, None, Some(&first.id))
        .unwrap();
    assert_eq!(
        db.0.query_row("SELECT COUNT(*) FROM game_team_link_events", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        2
    );
    assert_eq!(db.team_version(&first.id).unwrap().preview, first.preview);
}

#[test]
fn active_team_pages_have_exact_lookahead_and_exclude_archives_before_paging() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("team-pages.db")).unwrap();
    let mut ids = Vec::new();
    for n in 0..51 {
        ids.push(
            db.save_team_version(
                None,
                &format!("Team {n}"),
                &preview("Pikachu"),
                TeamSource::Pokepaste,
            )
            .unwrap()
            .team_id,
        );
    }
    ids.reverse();
    for size in [10, 25, 50] {
        let mut actual = Vec::new();
        let mut offset = 0;
        loop {
            let page = db.team_page(offset, size).unwrap();
            assert!(page.teams.len() <= size as usize);
            actual.extend(page.teams.into_iter().map(|t| t.id));
            if !page.has_more {
                break;
            }
            offset += size;
        }
        assert_eq!(actual, ids);
    }
    db.archive_team(&ids[0]).unwrap();
    let page = db.team_page(0, 50).unwrap();
    assert_eq!(page.teams.len(), 50);
    assert!(!page.has_more, "an exactly full final page has no Next");
    assert_eq!(page.teams[0].id, ids[1]);
    assert!(!db.team_page(50, 50).unwrap().has_more);
    assert!(db.team_page(0, 11).is_err());
    assert!(db.team_page(1_000_001, 50).is_err());
}

#[test]
fn archive_and_schema_five_failures_roll_back_without_deleting_data() {
    for migration_failure in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("archive-failure.db");
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .unwrap();
        connection.execute_batch(SCHEMA).unwrap();
        connection.execute_batch(MIGRATION_3).unwrap();
        connection.execute_batch(MIGRATION_4).unwrap();
        let mut old = Library(connection);
        let version = old
            .save_team_version(
                None,
                "Historical",
                &preview("Raichu-Alola\n\nMystery-Form\n- Protect"),
                TeamSource::Pokepaste,
            )
            .unwrap();
        old.save(
            &vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap(),
            || false,
        )
        .unwrap();
        let game = old.list(0).unwrap()[0].id.clone();
        old.0.execute("INSERT INTO game_team_link_events(requested_game_id,game_id,side,version_id,linked_at,provenance) VALUES(?1,?1,'p1',?2,'historical','explicit_user_selection')", params![game,version.id]).unwrap();
        let links = old.game_team_links(&game).unwrap();
        if migration_failure {
            old.0
                .execute_batch("CREATE INDEX active_teams ON teams(name);")
                .unwrap();
        }
        drop(old);
        if migration_failure {
            assert!(Library::open(&path).is_err());
            let db = Connection::open(&path).unwrap();
            assert_eq!(
                db.query_row("SELECT version FROM schema_version", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                4
            );
            assert!(db.prepare("SELECT archived_at FROM teams").is_err());
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM team_versions", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                1
            );
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM game_team_link_events", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                1
            );
        } else {
            let mut db = Library::open(&path).unwrap();
            assert_eq!(
                db.team_version(&version.id).unwrap().preview,
                version.preview
            );
            assert_eq!(db.game_team_links(&game).unwrap(), links);
            db.0.execute_batch("CREATE TRIGGER reject_archive BEFORE UPDATE ON teams BEGIN SELECT RAISE(ABORT,'injected archive failure'); END;").unwrap();
            assert!(db.archive_team(&version.team_id).is_err());
            assert_eq!(db.teams(0).unwrap().len(), 1);
            assert_eq!(db.game_team_links(&game).unwrap(), links);
            db.0.execute_batch("DROP TRIGGER reject_archive;").unwrap();
            db.archive_team(&version.team_id).unwrap();
            assert!(db.teams(0).unwrap().is_empty());
        }
    }
}

#[test]
fn version_three_provider_upgrade_preserves_versions_links_and_rolls_back_failure() {
    for fail in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("v3.db");
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .unwrap();
        connection.execute_batch(SCHEMA).unwrap();
        connection.execute_batch(MIGRATION_3).unwrap();
        let mut old = Library(connection);
        old.save(
            &vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap(),
            || false,
        )
        .unwrap();
        let game = old.list(0).unwrap()[0].id.clone();
        let version = old
            .save_team_version(
                None,
                "Historical",
                &preview("Pikachu\nIVs: 0 Atk"),
                TeamSource::Pokepaste,
            )
            .unwrap();
        old.0.execute("INSERT INTO game_team_link_events(requested_game_id,game_id,side,version_id,linked_at,provenance) VALUES(?1,?1,'p1',?2,'historical','explicit_user_selection')", params![game,version.id]).unwrap();
        let links = old.game_team_links(&game).unwrap();
        if fail {
            old.0.execute_batch("CREATE TABLE team_versions_v3(sentinel TEXT); INSERT INTO team_versions_v3 VALUES('preserve');").unwrap();
        }
        drop(old);
        if fail {
            assert!(Library::open(&path).is_err());
            let db = Connection::open(&path).unwrap();
            assert_eq!(
                db.query_row("SELECT version FROM schema_version", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                3
            );
            assert_eq!(
                db.query_row(
                    "SELECT source_hash FROM team_versions WHERE id=?1",
                    [&version.id],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
                version.source_hash
            );
            assert!(
                db.execute("UPDATE team_versions SET number=99", [])
                    .is_err()
            );
        } else {
            let mut db = Library::open(&path).unwrap();
            assert_eq!(db.game_team_links(&game).unwrap(), links);
            assert_eq!(
                db.team_version(&version.id).unwrap().preview,
                version.preview
            );
            assert_eq!(
                db.team_version(&version.id).unwrap().created_at,
                version.created_at
            );
            let next = db
                .save_team_version(
                    Some(&version.team_id),
                    "Historical",
                    &preview("Pikachu\nIVs: 31 Atk"),
                    TeamSource::VrPastes,
                )
                .unwrap();
            assert_eq!(next.number, 2);
            assert_eq!(next.source, TeamSource::VrPastes);
            assert_eq!(db.game_team_links(&game).unwrap()[0].version_id, version.id);
        }
    }
}
