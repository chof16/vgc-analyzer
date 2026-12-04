use super::*;
use vgc_core::{Side, TeamSource};

const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));
fn versions(db: &mut Library) -> (TeamVersion, TeamVersion) {
    let first = db
        .save_team_version(
            None,
            "Practice",
            &vgc_pokemon_data::parse(b"Pikachu", Some(9), None).unwrap(),
            TeamSource::Manual,
        )
        .unwrap();
    let second = db
        .save_team_version(
            Some(&first.team_id),
            "Practice",
            &vgc_pokemon_data::parse(b"Pikachu @ Light Ball", Some(9), None).unwrap(),
            TeamSource::Manual,
        )
        .unwrap();
    (first, second)
}
fn save(db: &mut Library, id: &str, log: &str) -> String {
    let before: BTreeSet<_> = db.list(0).unwrap().into_iter().map(|g| g.id).collect();
    let bytes = serde_json::to_vec(&serde_json::json!({"id": id, "log": log})).unwrap();
    let prepared = vgc_replay_parser::prepare(&bytes, "synthetic-comparison").unwrap();
    db.save(&prepared, || false).unwrap();
    db.list(0)
        .unwrap()
        .into_iter()
        .find(|r| !before.contains(&r.id))
        .map(|r| r.id)
        .unwrap()
}

#[test]
fn comparison_uses_current_explicit_links_and_protocol_results_across_relink_unlink_archive_and_restart()
 {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("comparison.db");
    let mut db = Library::open(&path).unwrap();
    let (a, b) = versions(&mut db);
    let id = save(&mut db, "gen9version-test-1", LOG);
    db.link_team_version(&id, Side::P2, Some(&a.id), None)
        .unwrap();
    let read1 = read(&mut db, &a.id, &b.id).unwrap();
    let stats = read1.records.unwrap();
    assert_eq!(stats[0].record.contexts[0].record.losses, 1);
    assert_eq!(stats[1].record.linked, 0);
    // A display/reported winner cannot become a protocol win.
    let unknown = LOG.replace("|win|Aster", "");
    let json = serde_json::to_vec(
        &serde_json::json!({"id":"gen9version-reported-2", "log":unknown, "winner":"Aster"}),
    )
    .unwrap();
    let prepared = vgc_replay_parser::prepare(&json, "synthetic-comparison").unwrap();
    db.save(&prepared, || false).unwrap();
    let unknown_id = db
        .list(0)
        .unwrap()
        .into_iter()
        .find(|g| g.id != id)
        .unwrap()
        .id;
    db.link_team_version(&unknown_id, Side::P1, Some(&b.id), None)
        .unwrap();
    assert_eq!(
        read(&mut db, &a.id, &b.id).unwrap().records.unwrap()[1]
            .record
            .contexts[0]
            .record
            .unknowns,
        1
    );
    db.link_team_version(&id, Side::P2, Some(&b.id), Some(&a.id))
        .unwrap();
    let stats = read(&mut db, &a.id, &b.id).unwrap().records.unwrap();
    assert_eq!(stats[0].record.linked, 0);
    assert_eq!(stats[1].record.linked, 2);
    db.link_team_version(&id, Side::P2, None, Some(&b.id))
        .unwrap();
    db.archive_team(&a.team_id).unwrap();
    drop(db);
    let mut db = Library::open(&path).unwrap();
    let result = read(&mut db, &a.id, &b.id).unwrap();
    assert_eq!(result.records.unwrap()[1].record.linked, 1);
    assert!(
        result
            .differences
            .iter()
            .any(|m| m.fields.iter().any(|f| f.field == "Item"))
    );
    assert!(read(&mut db, &a.id, &a.id).is_err());
    let other = db
        .save_team_version(
            None,
            "Other",
            &vgc_pokemon_data::parse(b"Eevee", Some(9), None).unwrap(),
            TeamSource::Manual,
        )
        .unwrap();
    assert!(read(&mut db, &a.id, &other.id).is_err());
    assert!(
        read(&mut db, &a.id, &b.id).is_ok(),
        "a rejected snapshot rolls back its read transaction"
    );
}

#[test]
fn record_limit_is_an_explicit_partial_state_and_never_hides_submitted_changes() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("comparison.db")).unwrap();
    let (a, b) = versions(&mut db);
    let prepared = vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic")
        .unwrap()
        .remove(0);
    for start in (0..1001).step_by(100) {
        let batch: Vec<_> = (start..(start + 100).min(1001))
            .map(|i| {
                let mut game = prepared.clone();
                game.identity_hash = Some(vgc_core::fingerprint(
                    format!("bounded-comparison-{i}").as_bytes(),
                ));
                game
            })
            .collect();
        db.save(&batch, || false).unwrap();
    }
    let mut ids = Vec::new();
    for offset in (0..1001).step_by(50) {
        ids.extend(db.list(offset).unwrap().into_iter().map(|g| g.id));
    }
    assert_eq!(ids.len(), 1001);
    for id in ids {
        db.link_team_version(&id, Side::P1, Some(&a.id), None)
            .unwrap();
    }
    let response = read(&mut db, &a.id, &b.id).unwrap();
    assert_eq!(response.records.unwrap_err().code, ErrorCode::LimitExceeded);
    assert!(response.differences.iter().any(|m| !m.fields.is_empty()));
}

#[tokio::test]
async fn version_options_span_multiple_pages_and_keep_archived_submissions_available() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("library.db");
    let mut db = Library::open(&path).unwrap();
    let (a, _) = versions(&mut db);
    for speed in 0..51 {
        let preview = vgc_pokemon_data::parse(
            format!("Pikachu\nEVs: {speed} Spe").as_bytes(),
            Some(9),
            None,
        )
        .unwrap();
        db.save_team_version(Some(&a.team_id), "Practice", &preview, TeamSource::Manual)
            .unwrap();
    }
    db.archive_team(&a.team_id).unwrap();
    drop(db);
    let service = Application::open(root.path().into()).await.unwrap();
    let options = service.team_comparison_options(a.team_id).await.unwrap();
    assert_eq!(options.len(), 53);
    assert_eq!(options.last().unwrap().id, a.id);
    assert!(
        service
            .team_comparison_options("untrusted-id".into())
            .await
            .is_err()
    );
}

#[test]
fn snapshot_canonical_aliases_both_sides_and_new_versions_do_not_infer_membership() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("comparison.db")).unwrap();
    let (a, b) = versions(&mut db);
    // Local source and remote identity converge into one canonical battle.
    db.save(
        &vgc_replay_parser::prepare(LOG.as_bytes(), "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let bytes =
        serde_json::to_vec(&serde_json::json!({"id":"gen9comparison-alias", "log":LOG})).unwrap();
    db.save(
        &vgc_replay_parser::prepare(&bytes, "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    assert_eq!(db.list(0).unwrap().len(), 1);
    db.link_team_version(&id, Side::P1, Some(&a.id), None)
        .unwrap();
    db.link_team_version(&id, Side::P2, Some(&a.id), None)
        .unwrap();
    let stats = read(&mut db, &a.id, &b.id).unwrap().records.unwrap();
    assert_eq!((stats[0].record.linked, stats[0].record.ambiguous), (1, 1));
    assert!(stats[0].record.contexts.is_empty());
    assert_eq!(stats[0].summaries.len(), 1);
    assert_eq!(
        stats[1].record.linked, 0,
        "similar submitted rosters cannot imply version use"
    );
}
