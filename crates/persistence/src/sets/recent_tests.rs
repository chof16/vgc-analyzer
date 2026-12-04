use super::*;
use vgc_core::{ManualGameDetails, ReportedResult, SetDetails, Side};

const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));

#[test]
fn recent_activity_selects_before_limit_and_never_repeats_attached_games_or_aliases() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("home.db");
    let mut db = Library::open(&path).unwrap();
    assert!(db.recent_activity().unwrap().is_empty());
    let mut ids = vec![];
    for i in 1..=12 {
        let records =
            vgc_replay_parser::prepare(format!("|t:|{i}\n{LOG}").as_bytes(), "synthetic").unwrap();
        db.save(&records, || false).unwrap();
        let id: String =
            db.0.query_row(
                "SELECT id FROM battles WHERE content_hash=?1",
                [&records[0].content_hash],
                |r| r.get(0),
            )
            .unwrap();
        db.0.execute(
            "UPDATE battles SET summary=json_set(summary,'$.imported_at',?2) WHERE id=?1",
            params![id, format!("2026-11-{i:02}T00:00:00.000Z")],
        )
        .unwrap();
        ids.push(id);
    }
    let set_id = uuid::Uuid::new_v4().to_string();
    let mut set = db
        .create_manual_set(&set_id, &SetDetails::default())
        .unwrap();
    for (i, replay) in ids.iter().enumerate().skip(7) {
        let game = uuid::Uuid::new_v4().to_string();
        set = db
            .save_manual_game(
                &set_id,
                set.revision,
                &game,
                &ManualGameDetails {
                    number: i as u32,
                    reported: ReportedResult::Unknown,
                    played_date: None,
                    notes: String::new(),
                    version_id: None,
                },
            )
            .unwrap();
        set = db
            .reconcile_manual_game(&set_id, set.revision, &game, Some(replay), Side::P2)
            .unwrap();
    }
    db.0.execute(
        "UPDATE manual_sets SET updated_at='2026-11-01T00:00:00.000Z' WHERE id=?1",
        [&set_id],
    )
    .unwrap();
    let alias = uuid::Uuid::new_v4().to_string();
    db.0.execute("INSERT INTO battles SELECT ?1,NULL,content_hash||'alternate',raw_log,json_set(summary,'$.id',?1,'$.imported_at','2026-11-30T00:00:00Z'),metadata_json FROM battles WHERE id=?2",params![alias,ids[0]]).unwrap();
    db.0.execute(
        "INSERT INTO battle_aliases VALUES(?1,?2)",
        params![alias, ids[0]],
    )
    .unwrap();
    let activity = db.recent_activity().unwrap();
    assert_eq!(
        activity.len(),
        8,
        "five attached games produce one explicit set, not five feed rows"
    );
    let RecentActivity::Set(saved) = &activity[0] else {
        panic!("newest attached replay promotes its explicit set")
    };
    assert_eq!(saved.id, set_id);
    assert_eq!(saved.games.len(), 5);
    assert!(
        saved
            .games
            .iter()
            .all(|g| g.replay.as_ref().unwrap().own_side == Side::P2)
    );
    let games: Vec<_> = activity
        .iter()
        .filter_map(|a| match a {
            RecentActivity::Game(g) => Some(g.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(games, ids[..7].iter().rev().cloned().collect::<Vec<_>>());
    // A manually edited empty/partial set is activity too; byes never invent games.
    let bye = uuid::Uuid::new_v4().to_string();
    db.create_manual_set(
        &bye,
        &SetDetails {
            reported: ReportedResult::Bye,
            ..Default::default()
        },
    )
    .unwrap();
    db.0.execute(
        "UPDATE manual_sets SET updated_at='2026-11-30T00:00:00.000Z' WHERE id=?1",
        [&bye],
    )
    .unwrap();
    let activity = db.recent_activity().unwrap();
    assert!(matches!(&activity[0],RecentActivity::Set(s) if s.id==bye && s.games.is_empty()));
    drop(db);
    assert_eq!(
        Library::open(&path)
            .unwrap()
            .recent_activity()
            .unwrap()
            .len(),
        9
    );
}

#[test]
fn recent_activity_caps_and_orders_tied_audit_instants_deterministically() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("cap.db")).unwrap();
    let mut ids = vec![];
    for _ in 0..12 {
        let id = uuid::Uuid::new_v4().to_string();
        db.create_manual_set(&id, &SetDetails::default()).unwrap();
        ids.push(id);
    }
    db.0.execute(
        "UPDATE manual_sets SET updated_at='2026-11-10T00:00:00.000Z'",
        [],
    )
    .unwrap();
    ids.sort();
    let result: Vec<_> = db
        .recent_activity()
        .unwrap()
        .into_iter()
        .map(|a| match a {
            RecentActivity::Set(s) => s.id,
            _ => panic!("sets only"),
        })
        .collect();
    assert_eq!(result, ids[..10]);
}
