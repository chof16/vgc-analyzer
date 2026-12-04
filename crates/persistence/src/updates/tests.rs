use super::*;

const LOG: &str = "|player|p1|Alice\n|player|p2|Bob\n|tier|Test\n|start\n|tie|";
const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";

fn open() -> (tempfile::TempDir, std::path::PathBuf, Library) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("updates.db");
    let db = Library::open(&path).unwrap();
    (dir, path, db)
}

fn schema_version(db: &Library) -> i64 {
    db.0.query_row("SELECT version FROM schema_version", [], |row| row.get(0))
        .unwrap()
}

fn downgrade_to_schema_twelve(db: &Library) {
    db.0.execute_batch(
        "DROP TABLE update_settings; DROP TABLE schema_version;
         CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=12));
         INSERT INTO schema_version VALUES(12);",
    )
    .unwrap();
}

const UNASKED: UpdatePreferences = UpdatePreferences {
    auto_check: None,
    seconds_since_check: None,
    skipped_version: None,
};

#[test]
fn a_new_library_starts_at_schema_thirteen_without_an_update_answer() {
    let (_dir, _path, db) = open();
    assert_eq!(schema_version(&db), 13);
    assert_eq!(db.update_preferences().unwrap(), UNASKED);
}

#[test]
fn schema_twelve_upgrade_adds_unanswered_settings_and_keeps_the_library() {
    let (_dir, path, mut db) = open();
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "local").unwrap(),
        || false,
    )
    .unwrap();
    let battle = db.list(0).unwrap()[0].clone();
    db.set_capture_paused(true).unwrap();
    db.pair_extension(&"ab".repeat(32), ORIGIN, "Browser")
        .unwrap();
    downgrade_to_schema_twelve(&db);
    drop(db);

    let upgraded = Library::open(&path).unwrap();
    assert_eq!(schema_version(&upgraded), 13);
    assert_eq!(upgraded.update_preferences().unwrap(), UNASKED);
    assert_eq!(upgraded.source(&battle.id).unwrap().log, LOG);
    assert!(upgraded.capture_paused().unwrap());
    assert_eq!(upgraded.paired_extensions().unwrap().len(), 1);
}

#[test]
fn schema_eleven_upgrade_reaches_thirteen_in_one_step() {
    let (_dir, path, db) = open();
    downgrade_to_schema_twelve(&db);
    db.0.execute_batch(
        "DROP TRIGGER paired_extensions_limit; DROP TABLE paired_extensions;
         DROP TABLE schema_version;
         CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=11));
         INSERT INTO schema_version VALUES(11);",
    )
    .unwrap();
    drop(db);

    let upgraded = Library::open(&path).unwrap();
    assert_eq!(schema_version(&upgraded), 13);
    assert!(upgraded.paired_extensions().unwrap().is_empty());
    assert_eq!(upgraded.update_preferences().unwrap(), UNASKED);
}

#[test]
fn a_newer_schema_is_refused_without_changes() {
    let (_dir, path, db) = open();
    db.0.execute_batch(
        "DROP TABLE schema_version;
         CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=14));
         INSERT INTO schema_version VALUES(14);",
    )
    .unwrap();
    drop(db);
    assert!(Library::open(&path).is_err());
}

#[test]
fn settings_round_trip_and_survive_reopening() {
    let (_dir, path, db) = open();
    db.set_update_auto_check(true).unwrap();
    db.skip_update_version(Some("1.2.0")).unwrap();
    db.record_update_check().unwrap();
    drop(db);

    let db = Library::open(&path).unwrap();
    let preferences = db.update_preferences().unwrap();
    assert_eq!(preferences.auto_check, Some(true));
    assert_eq!(preferences.skipped_version.as_deref(), Some("1.2.0"));
    assert!(
        preferences
            .seconds_since_check
            .is_some_and(|s| (0..5).contains(&s))
    );

    db.set_update_auto_check(false).unwrap();
    db.skip_update_version(None).unwrap();
    let preferences = db.update_preferences().unwrap();
    assert_eq!(preferences.auto_check, Some(false));
    assert_eq!(preferences.skipped_version, None);
}

#[test]
fn elapsed_time_counts_from_the_stored_check() {
    let (_dir, _path, db) = open();
    db.0.execute(
        "UPDATE update_settings SET last_checked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-2 days')",
        [],
    )
    .unwrap();
    let elapsed = db
        .update_preferences()
        .unwrap()
        .seconds_since_check
        .unwrap();
    assert!((2 * 86_400..2 * 86_400 + 5).contains(&elapsed));
}

#[test]
fn table_constraints_reject_malformed_rows() {
    let (_dir, _path, db) = open();
    for (column, value) in [
        ("auto_check", "2"),
        ("skipped_version", "'1.0'"),
        ("skipped_version", "'1.0.0; DROP'"),
        ("skipped_version", "'../1.0.0'"),
        ("last_checked_at", "'yesterday'"),
    ] {
        assert!(
            db.0.execute(
                &format!("UPDATE update_settings SET {column}={value} WHERE singleton=1"),
                [],
            )
            .is_err(),
            "{column}={value}"
        );
    }
    assert!(
        db.0.execute("INSERT INTO update_settings VALUES(2,NULL,NULL,NULL)", [])
            .is_err()
    );
    assert!(db.skip_update_version(Some("not a version")).is_err());
    assert_eq!(db.update_preferences().unwrap(), UNASKED);
}
