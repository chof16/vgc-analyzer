use super::*;
use crate::migrations::SCHEMA_VERSION;

const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
const LOG: &str = "|player|p1|Alice\n|player|p2|Bob\n|tier|Test\n|start\n|tie|";

fn hash(seed: u8) -> String {
    format!("{seed:02x}").repeat(32)
}

fn origin(seed: usize) -> String {
    format!("chrome-extension://extension{seed}")
}

fn open() -> (tempfile::TempDir, std::path::PathBuf, Library) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("extensions.db");
    let db = Library::open(&path).unwrap();
    (dir, path, db)
}

fn schema_version(db: &Library) -> i64 {
    db.0.query_row("SELECT version FROM schema_version", [], |row| row.get(0))
        .unwrap()
}

fn set_schema_version(db: &Library, version: i64) {
    db.0.execute_batch(&format!(
        "DROP TABLE update_settings; DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version={version})); INSERT INTO schema_version VALUES({version});"
    ))
    .unwrap();
}

fn table_count(db: &Library, name: &str) -> i64 {
    db.0.query_row(
        "SELECT count(*) FROM sqlite_master WHERE name=?1",
        [name],
        |row| row.get(0),
    )
    .unwrap()
}

fn downgrade_to_schema_eleven(db: &Library) {
    db.0.execute_batch("DROP TRIGGER paired_extensions_limit; DROP TABLE paired_extensions;")
        .unwrap();
    set_schema_version(db, 11);
}

#[test]
fn a_new_library_starts_at_the_current_schema_with_the_pairing_table() {
    let (_dir, _path, db) = open();
    assert_eq!(schema_version(&db), SCHEMA_VERSION);
    assert_eq!(table_count(&db, "paired_extensions"), 1);
    assert_eq!(table_count(&db, "paired_extensions_limit"), 1);
    assert!(db.paired_extensions().unwrap().is_empty());
}

#[test]
fn schema_eleven_upgrade_restores_pairing_and_keeps_battles_and_pause() {
    let (_dir, path, mut db) = open();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap(),
        || false,
    )
    .unwrap();
    let before = db.list(0).unwrap()[0].clone();
    db.set_capture_paused(true).unwrap();
    downgrade_to_schema_eleven(&db);
    assert_eq!(table_count(&db, "paired_extensions"), 0);
    drop(db);
    let upgraded = Library::open(&path).unwrap();
    assert_eq!(schema_version(&upgraded), SCHEMA_VERSION);
    assert!(upgraded.capture_paused().unwrap());
    assert_eq!(upgraded.source(&before.id).unwrap().log, LOG);
    assert!(upgraded.paired_extensions().unwrap().is_empty());
    for seed in 0..16 {
        upgraded
            .pair_extension(&hash(seed as u8), &origin(seed), "Browser")
            .unwrap();
    }
    assert!(upgraded.0.execute(
        "INSERT INTO paired_extensions(token_hash,origin,name,created_at,last_seen_at) VALUES(?1,?2,'Browser','t','t')",
        params![hash(99), origin(99)],
    ).is_err());
}

#[test]
fn schema_ten_upgrade_keeps_existing_pairings() {
    let (_dir, path, db) = open();
    let id = db.pair_extension(&hash(1), ORIGIN, "Browser").unwrap();
    set_schema_version(&db, 10);
    drop(db);
    let upgraded = Library::open(&path).unwrap();
    assert_eq!(schema_version(&upgraded), SCHEMA_VERSION);
    let paired = upgraded.paired_extensions().unwrap();
    assert_eq!(paired.len(), 1);
    assert_eq!((paired[0].id, paired[0].origin.as_str()), (id, ORIGIN));
    assert_eq!(
        upgraded
            .extension_key_by_origin(ORIGIN)
            .unwrap()
            .unwrap()
            .key_hex,
        hash(1)
    );
}

#[test]
fn pause_defaults_to_running_and_survives_restart() {
    let (_dir, path, db) = open();
    assert!(!db.capture_paused().unwrap());
    db.set_capture_paused(true).unwrap();
    drop(db);
    let db = Library::open(&path).unwrap();
    assert!(db.capture_paused().unwrap());
    db.set_capture_paused(false).unwrap();
    assert!(!db.capture_paused().unwrap());
}

#[test]
fn pairing_stores_only_the_hash_and_lists_the_extension() {
    let (_dir, path, db) = open();
    let id = db.pair_extension(&hash(1), ORIGIN, "Work browser").unwrap();
    let listed = db.paired_extensions().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, id);
    assert_eq!(listed[0].name, "Work browser");
    assert_eq!(listed[0].origin, ORIGIN);
    assert!(listed[0].last_seen_seconds_ago < 5);
    assert_eq!(
        db.extension_key_by_origin(ORIGIN).unwrap(),
        Some(ExtensionKey {
            id,
            key_hex: hash(1)
        })
    );
    assert!(db.extension_key_by_origin(&origin(2)).unwrap().is_none());
    drop(db);
    let reopened = Library::open(&path).unwrap();
    assert_eq!(reopened.paired_extensions().unwrap().len(), 1);
}

#[test]
fn repairing_an_origin_replaces_its_record_and_invalidates_the_old_token() {
    let (_dir, _path, db) = open();
    let first = db.pair_extension(&hash(1), ORIGIN, "Old name").unwrap();
    let second = db.pair_extension(&hash(2), ORIGIN, "New name").unwrap();
    assert_ne!(first, second);
    let listed = db.paired_extensions().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "New name");
    let key = db.extension_key_by_origin(ORIGIN).unwrap().unwrap();
    assert_eq!(key.id, second);
    assert_eq!(key.key_hex, hash(2));
}

#[test]
fn key_lookup_is_exact_by_origin_and_never_printed() {
    let (_dir, _path, db) = open();
    db.pair_extension(&hash(1), ORIGIN, "Browser").unwrap();
    for other in [
        format!("{ORIGIN}/"),
        ORIGIN.to_uppercase(),
        origin(1),
        String::new(),
    ] {
        assert!(
            db.extension_key_by_origin(&other).unwrap().is_none(),
            "{other}"
        );
    }
    let key = db.extension_key_by_origin(ORIGIN).unwrap().unwrap();
    assert!(!format!("{key:?}").contains(&hash(1)));
}

#[test]
fn the_seventeenth_extension_conflicts_but_an_existing_origin_can_still_repair() {
    let (_dir, _path, db) = open();
    for seed in 0..MAX_PAIRED_EXTENSIONS {
        db.pair_extension(&hash(seed as u8), &origin(seed), "Browser")
            .unwrap();
    }
    let rejected = db
        .pair_extension(&hash(200), &origin(99), "Overflow")
        .unwrap_err();
    assert_eq!(rejected.code, ErrorCode::Conflict);
    assert_eq!(db.paired_extensions().unwrap().len(), MAX_PAIRED_EXTENSIONS);
    db.pair_extension(&hash(201), &origin(3), "Replacement")
        .unwrap();
    assert_eq!(db.paired_extensions().unwrap().len(), MAX_PAIRED_EXTENSIONS);
    let direct = db.0.execute(
        "INSERT INTO paired_extensions(token_hash,origin,name,created_at,last_seen_at) VALUES(?1,?2,'Direct','t','t')",
        params![hash(202), origin(98)],
    );
    assert!(direct.is_err());
}

#[test]
fn revoking_removes_the_record_and_reports_whether_anything_changed() {
    let (_dir, _path, db) = open();
    let id = db.pair_extension(&hash(1), ORIGIN, "Browser").unwrap();
    db.pair_extension(&hash(2), &origin(2), "Other").unwrap();
    assert!(db.revoke_extension(id).unwrap());
    assert!(!db.revoke_extension(id).unwrap());
    assert!(db.extension_key_by_origin(ORIGIN).unwrap().is_none());
    assert_eq!(db.paired_extensions().unwrap().len(), 1);
}

#[test]
fn touching_an_extension_refreshes_last_seen_and_reports_a_missing_record() {
    let (_dir, _path, db) = open();
    let id = db.pair_extension(&hash(1), ORIGIN, "Browser").unwrap();
    db.0.execute(
        "UPDATE paired_extensions SET last_seen_at='2020-01-01T00:00:00.000Z' WHERE id=?1",
        [id],
    )
    .unwrap();
    assert!(db.paired_extensions().unwrap()[0].last_seen_seconds_ago > 86_400);
    assert!(db.touch_extension(id).unwrap());
    assert!(db.paired_extensions().unwrap()[0].last_seen_seconds_ago < 5);
    let replacement = db.pair_extension(&hash(2), ORIGIN, "Browser").unwrap();
    assert_ne!(replacement, id);
    assert!(!db.touch_extension(id).unwrap());
    assert!(db.revoke_extension(replacement).unwrap());
    assert!(!db.touch_extension(replacement).unwrap());
}

#[test]
fn table_constraints_reject_malformed_rows() {
    let (_dir, _path, db) = open();
    let long_name = "n".repeat(65);
    let uppercase_hash = "A".repeat(64);
    for (token, origin, name) in [
        ("short", ORIGIN, "Browser"),
        (uppercase_hash.as_str(), ORIGIN, "Browser"),
        (
            hash(1).as_str(),
            "https://play.pokemonshowdown.com",
            "Browser",
        ),
        (hash(1).as_str(), "chrome-extension://abc/", "Browser"),
        (hash(1).as_str(), ORIGIN, ""),
        (hash(1).as_str(), ORIGIN, long_name.as_str()),
    ] {
        assert!(db.pair_extension(token, origin, name).is_err());
    }
    assert!(db.paired_extensions().unwrap().is_empty());
}

#[test]
fn schema_nine_upgrade_keeps_the_library_and_the_pause_preference() {
    let (_dir, path, mut db) = open();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap(),
        || false,
    )
    .unwrap();
    let before = db.list(0).unwrap()[0].clone();
    db.set_capture_paused(true).unwrap();
    downgrade_capture_schema(&db);
    db.0.execute_batch(
        "DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=9)); INSERT INTO schema_version VALUES(9);",
    )
    .unwrap();
    drop(db);
    let upgraded = Library::open(&path).unwrap();
    assert_eq!(schema_version(&upgraded), SCHEMA_VERSION);
    assert!(upgraded.capture_paused().unwrap());
    assert_eq!(upgraded.source(&before.id).unwrap().log, LOG);
    assert!(upgraded.paired_extensions().unwrap().is_empty());
    upgraded
        .pair_extension(&hash(1), ORIGIN, "Browser")
        .unwrap();
    assert!(
        upgraded
            .0
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='companion_preferences'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap()
            == 0
    );
}

#[test]
fn schema_nine_upgrade_of_a_running_install_stays_unpaused() {
    let (_dir, path, db) = open();
    downgrade_capture_schema(&db);
    db.0.execute_batch(
        "DROP TABLE schema_version; CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=9)); INSERT INTO schema_version VALUES(9);",
    )
    .unwrap();
    drop(db);
    assert!(!Library::open(&path).unwrap().capture_paused().unwrap());
}
