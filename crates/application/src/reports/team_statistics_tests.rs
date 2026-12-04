use super::*;
use vgc_core::{ManualGameDetails, ReportedResult as R, SetDetails, Side, TeamSource};

const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));
fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[test]
fn team_stats_share_counted_canonical_games_sides_versions_and_separate_sets() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("stats.db");
    let mut db = Library::open(&path).unwrap();
    let preview = vgc_pokemon_data::parse(b"Pikachu", Some(9), None).unwrap();
    let version = db
        .save_team_version(None, "Test team", &preview, TeamSource::Manual)
        .unwrap();
    let raw = LOG
        .replace("|player|p1|Aster|1", "|player|p1|Aster|1|1400")
        .replace("|player|p2|Mica|2", "|player|p2|Mica|2|1600");
    let mut ids = vec![];
    for number in 1..=2 {
        let banner = format!(
            "|uhtml|bestof|<h2><strong>Game {number}</strong> of <a href=\"/game-bestof3-gen9stats-123\">a best-of-3</a></h2>\n"
        );
        let raw = if number == 2 {
            raw.replace("|win|Aster", "|win|Mica")
        } else {
            raw.clone()
        };
        for prefix in ["", "|t:|12345\n"] {
            db.save(
                &vgc_replay_parser::prepare(
                    format!("{banner}{prefix}{raw}").as_bytes(),
                    "synthetic",
                )
                .unwrap(),
                || false,
            )
            .unwrap();
        }
        let summary = db
            .list(0)
            .unwrap()
            .into_iter()
            .find(|b| b.series.as_ref().is_some_and(|s| s.game == number))
            .unwrap();
        db.link_team_version(
            &summary.id,
            if number == 1 { Side::P1 } else { Side::P2 },
            Some(&version.id),
            None,
        )
        .unwrap();
        ids.push(summary.id);
    }
    assert_eq!(
        db.list(0).unwrap().len(),
        2,
        "aliases never become extra stats games"
    );
    let set_id = uuid();
    let mut set = db
        .create_manual_set(&set_id, &SetDetails::default())
        .unwrap();
    for (index, id) in ids.iter().enumerate() {
        let game_id = uuid();
        set = db
            .save_manual_game(
                &set_id,
                set.revision,
                &game_id,
                &ManualGameDetails {
                    number: index as u32 + 1,
                    reported: if index == 0 { R::Loss } else { R::Win },
                    played_date: None,
                    notes: String::new(),
                    version_id: Some(version.id.clone()),
                },
            )
            .unwrap();
        set = db
            .reconcile_manual_game(
                &set_id,
                set.revision,
                &game_id,
                Some(id),
                if index == 0 { Side::P1 } else { Side::P2 },
            )
            .unwrap();
    }
    let other = db
        .create_manual_set(
            &uuid(),
            &SetDetails {
                best_of: 1,
                ..Default::default()
            },
        )
        .unwrap();
    db.save_manual_game(
        &other.id,
        other.revision,
        &uuid(),
        &ManualGameDetails {
            number: 1,
            reported: R::Draw,
            played_date: None,
            notes: String::new(),
            version_id: Some(version.id.clone()),
        },
    )
    .unwrap();
    db.save_team_version(
        Some(&version.team_id),
        "Test team",
        &vgc_pokemon_data::parse(b"Eevee", Some(9), None).unwrap(),
        TeamSource::Manual,
    )
    .unwrap();
    // An unrelated saved replay must never enter a selected team's report.
    db.save(
        &vgc_replay_parser::prepare(
            format!("|t:|99999\n{raw}").as_bytes(),
            "synthetic unrelated",
        )
        .unwrap(),
        || false,
    )
    .unwrap();
    let result = read(&mut db, &version.team_id).unwrap();
    assert_eq!(result.team.number, 2);
    assert_eq!(result.games.len(), 3);
    let observed = result.observations.as_ref().unwrap();
    assert_eq!(
        result.unavailable_observations, 1,
        "manual-only games cannot supply selections or moves"
    );
    assert_eq!(observed.len(), 2, "player contexts stay separate");
    for report in observed {
        assert_eq!(report.games.len(), 1, "canonical aliases count once");
        if report.filter.player == "aster" {
            assert_eq!(
                report.record.unknowns, 1,
                "reconciled conflict stays unknown"
            );
            assert!(report.record.win_rate.value.is_none());
            assert!(report.moves.iter().any(|m| m.species == "Gholdengo"));
            assert!(!report.moves.iter().any(|m| m.species == "Flutter Mane"));
        } else {
            assert_eq!(report.filter.player, "mica");
            assert_eq!(report.record.wins, 1);
            assert!(report.moves.iter().any(|m| m.species == "Flutter Mane"));
            assert!(!report.moves.iter().any(|m| m.species == "Gholdengo"));
        }
    }
    let original = processing::observations(&mut db, &ids[0]).unwrap();
    assert_eq!(
        original.battle.outcome,
        vgc_core::Outcome::P1Win,
        "the reconciled presentation never changes persisted observations"
    );
    assert_eq!(
        (
            result.record.record.wins,
            result.record.record.draws,
            result.record.record.unknowns
        ),
        (1, 1, 1)
    );
    assert_eq!(result.record.record.win_rate.value, Some(1.));
    assert_eq!(
        result.ratings.len(),
        2,
        "a different player never shares a rating series"
    );
    for series in &result.ratings {
        assert_eq!(series.samples.len(), 1);
        assert_eq!(
            series.samples[0].rating,
            Some(if series.player == "Aster" { 1400 } else { 1600 })
        );
        assert!(ids.contains(&series.samples[0].game_id));
    }
    assert_eq!(result.sets.len(), 2);
    assert_eq!(result.set_report.record.draws, 1);
    assert_eq!(result.set_report.record.unknowns, 1);
    assert_eq!(result.set_report.record.win_rate.value, None);
    assert!(result.games.iter().all(|g| g.set_id.is_some()));
    assert_eq!(
        result.games.iter().filter(|g| g.replay.is_some()).count(),
        2
    );
    assert!(read(&mut db, "invalid").is_err());
    drop(db);
    let result = read(&mut Library::open(&path).unwrap(), &version.team_id).unwrap();
    assert_eq!(result.games.len(), 3);
    assert_eq!(result.sets.len(), 2);
}

#[test]
fn ambiguous_roster_stats_do_not_invent_games_ratings_or_version_links() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("ambiguous.db")).unwrap();
    let roster =
        "Gholdengo\n\nIncineroar\n\nAmoonguss\n\nUrshifu-Rapid-Strike\n\nRillaboom\n\nDragonite";
    let preview = vgc_pokemon_data::parse(roster.as_bytes(), Some(9), None).unwrap();
    let version = db
        .save_team_version(None, "First", &preview, TeamSource::Manual)
        .unwrap();
    db.save_team_version(None, "Second", &preview, TeamSource::Manual)
        .unwrap();
    db.configure_auto_sets(&vgc_core::AutoSetSettings {
        player: "Aster".into(),
        enabled: false,
        revision: db.auto_set_status().unwrap().settings.revision,
    })
    .unwrap();
    let full = LOG.replace("|teampreview", "|poke|p1|Urshifu-Rapid-Strike, L50|\n|poke|p1|Rillaboom, L50|\n|poke|p1|Dragonite, L50|\n|teampreview");
    db.save(
        &vgc_replay_parser::prepare(full.as_bytes(), "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    let response = read(&mut db, &version.team_id).unwrap();
    assert_eq!(response.record.ambiguous_games, 1);
    assert!(response.games.is_empty());
    assert!(response.ratings.is_empty());
    assert!(response.observations.unwrap().is_empty());
    assert!(response.sets.is_empty());
    assert!(response.record.record.win_rate.value.is_none());
    assert!(
        db.game_team_links(&db.list(0).unwrap()[0].id)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn observations_follow_automatic_roster_attribution_and_explicit_unlink_offline() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("automatic.db");
    let mut db = Library::open(&path).unwrap();
    let roster =
        "Gholdengo\n\nIncineroar\n\nAmoonguss\n\nDragonite\n\nRillaboom\n\nUrshifu-Rapid-Strike";
    let version = db
        .save_team_version(
            None,
            "Automatic team",
            &vgc_pokemon_data::parse(roster.as_bytes(), Some(9), None).unwrap(),
            TeamSource::Manual,
        )
        .unwrap();
    db.configure_auto_sets(&vgc_core::AutoSetSettings {
        player: "Aster".into(),
        enabled: false,
        revision: db.auto_set_status().unwrap().settings.revision,
    })
    .unwrap();
    let raw=LOG.replace("|teampreview","|poke|p1|Dragonite, L50|\n|poke|p1|Rillaboom, L50|\n|poke|p1|Urshifu-Rapid-Strike, L50|\n|teampreview");
    db.save(
        &vgc_replay_parser::prepare(raw.as_bytes(), "synthetic").unwrap(),
        || false,
    )
    .unwrap();
    let response = read(&mut db, &version.team_id).unwrap();
    assert_eq!(response.record.roster_matched_games, 1);
    assert_eq!(response.observations.as_ref().unwrap()[0].games.len(), 1);
    let id = response.games[0].id.clone();
    assert!(
        db.game_team_links(&id).unwrap().is_empty(),
        "a report cannot assign a version"
    );
    drop(db);
    let mut db = Library::open(&path).unwrap();
    assert_eq!(
        read(&mut db, &version.team_id)
            .unwrap()
            .observations
            .unwrap()[0]
            .games
            .as_slice(),
        std::slice::from_ref(&id)
    );
    db.link_team_version(&id, Side::P1, Some(&version.id), None)
        .unwrap();
    db.link_team_version(&id, Side::P1, None, Some(&version.id))
        .unwrap();
    let response = read(&mut db, &version.team_id).unwrap();
    assert!(response.games.is_empty());
    assert!(
        response.observations.unwrap().is_empty(),
        "an explicit unlink blocks automatic reattribution"
    );
}
